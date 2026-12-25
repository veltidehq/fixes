// Each check must name a planted mistake and accept the correct form.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const ci = readFileSync(join(here, '../../.github/workflows/ci.yml'), 'utf8');

function check(step, files) {
	const root = mkdtempSync(join(tmpdir(), 'fixes-check-'));
	try {
		for (const [path, text] of Object.entries(files)) {
			mkdirSync(dirname(join(root, path)), { recursive: true });
			writeFileSync(join(root, path), text);
		}
		if (step === 'secrets') cpSync(join(here, '../../.gitleaks.toml'), join(root, '.gitleaks.toml'));
		const { status, stdout, stderr } = spawnSync(join(here, step), [root], { encoding: 'utf8' });
		return { status, output: stdout + stderr };
	} finally {
		rmSync(root, { recursive: true, force: true });
	}
}

const refuses = (step, files, message) => {
	const { status, output } = check(step, files);
	assert.equal(status, 1, output);
	assert.match(output, message);
};
const accepts = (step, files) => {
	const { status, output } = check(step, files);
	assert.equal(status, 0, output);
};
const rust = (path, text) => ({ [`server/src/${path}`]: text });
const PURPOSE = '//! What this file is for.\n';

test('structure refuses a call that the architecture does not allow', () => {
	refuses('structure', rust('publish/mod.rs', 'use crate::secrets::Store;'), /R3 server\/src\/publish\/mod.rs:1: publish may not call secrets/);
	refuses('structure', rust('publish/mod.rs', 'fn a() { super::super::problems::close() }'), /publish may not call problems/);
	refuses('structure', rust('runs/mod.rs', 'use crate::{agent, secrets};'), /one `use crate::<module>` line/);
	refuses('structure', rust('runs/mod.rs', 'use crate::access::Role;'), /runs may not call access/);
	refuses('structure', rust('billing.rs', 'fn a() {}'), /module billing is not in/);
	refuses('structure', rust('runs/mod.rs', 'use octocrab::Octocrab;'), /only github may use octocrab/);
});
test('structure accepts allowed calls and wiring in main.rs', () => {
	accepts('structure', {
		...rust('main.rs', PURPOSE + 'use crate::secrets::Store;\nuse anyhow::Result;'),
		...rust('runs/mod.rs', PURPOSE + 'use crate::agent::Session;\nuse crate::access::audit;\nuse crate::blobs::Store;\nuse crate::runs::state;'),
	});
});
test('structure refuses switched-off lints, global state and skipped tests', () => {
	refuses('structure', rust('runs/mod.rs', '#[allow(clippy::unwrap_used)]'), /R5/);
	refuses('structure', rust('runs/mod.rs', 'static CACHE: LazyLock<u8> = x;'), /R2/);
	refuses('structure', rust('runs/mod.rs', '#[ignore = "slow"]'), /R9/);
	refuses('structure', { 'web/src/a.test.ts': "test.skip('a', () => {});" }, /R9/);
	refuses('structure', { 'web/src/utils/a.ts': '' }, /R1/);
	refuses('structure', { 'web/src/a.ts': 'x\n'.repeat(501) }, /R1 .*501 lines/);
});
test('structure refuses a file without a purpose line, a log file, and warns above 300 lines', () => {
	refuses('structure', { 'web/src/a.ts': 'export const a = 1;\n' }, /R1 web\/src\/a.ts:1: open the file with one comment line/);
	refuses('structure', { 'web/src/A.svelte': '<p>a</p>\n' }, /R1 web\/src\/A.svelte:1/);
	refuses('structure', rust('runs/mod.rs', '#[derive(Debug)]\nstruct A;\n'), /R1 server\/src\/runs\/mod.rs:1/);
	refuses('structure', { 'docs/runs/gate.log': '' }, /R1 docs\/runs\/gate.log: no log file/);
	accepts('structure', { 'web/src/a.ts': '// Purpose.\n', 'web/src/A.svelte': '<!-- Purpose. -->\n<p>a</p>\n', ...rust('runs/mod.rs', PURPOSE) });
	const long = (lines) => check('structure', { 'web/src/a.ts': '// a\n'.repeat(lines) });
	assert.match(long(301).output, /warning R1 web\/src\/a.ts: 301 lines/);
	assert.equal(long(301).status, 0);
	assert.doesNotMatch(long(300).output, /warning/);
});
test('workflows accepts this repository and refuses unsafe settings', () => {
	const runners = readFileSync(join(here, '../../.github/actionlint.yaml'), 'utf8');
	const workflow = (text) => ({ '.github/workflows/ci.yml': text, '.github/actionlint.yaml': runners });
	accepts('workflows', { ...workflow(ci), 'Cargo.toml': '' });
	const change = (from, to) => {
		assert.ok(ci.includes(from), from);
		return workflow(ci.replace(from, to));
	};
	refuses('workflows', change('  pull_request:\n', '  pull_request_target:\n'), /pull_request_target gives secrets/);
	refuses('workflows', change('contents: read', 'contents: write'), /read-only/);
	refuses('workflows', change('runs-on: ubuntu-24.04', 'runs-on: self-hosted'), /must run on ubuntu-24.04/);
	refuses('workflows', change('needs: [check, containers, codeql, e2e]', 'needs: [check, codeql]'), /ci-gate must need: containers/);
	refuses('workflows', change('    if: always()\n', ''), /always\(\)/);
	const guard = "    if: github.event_name == 'push' && github.ref == 'refs/heads/develop'\n    runs-on: veltide-arc\n";
	refuses('workflows', change(guard, '    runs-on: veltide-arc\n'), /job e2e on veltide-arc needs/);
	refuses('workflows', change(guard, "    if: github.event_name == 'push'\n    runs-on: veltide-arc\n"), /job e2e on veltide-arc needs/);
	refuses('workflows', change(guard, guard.replace('veltide-arc', '[self-hosted, veltide-arc]')), /must run on ubuntu-24.04/);
	refuses('workflows', change('    timeout-minutes: 30\n', '    continue-on-error: true\n'), /hides a failure/);
	refuses('workflows', change('    timeout-minutes: 30\n', '    if: false\n'), /may not have an `if:`/);
	refuses('workflows', { ...change('  codeql:\n', '  analysis:\n'), 'Cargo.toml': '' }, /add the job codeql/);
});
test('pins refuses a floating version', () => {
	const lock = { 'mise.lock': '' };
	accepts('pins', { ...lock, 'mise.toml': '[tools]\nnode = "26.13.1"\n' });
	refuses('pins', { ...lock, 'mise.toml': '[tools]\nnode = "26"\n' }, /node is not pinned/);
	refuses('pins', { ...lock, 'Cargo.lock': '', 'Cargo.toml': '[dependencies]\nserde = "1"\n' }, /serde requirement "1" is not exact/);
	refuses('pins', { ...lock, 'deploy/compose.yaml': 'services:\n  db:\n    image: postgres:18\n' }, /postgres:18 is not pinned/);
	refuses('pins', { ...lock, '.github/workflows/a.yml': 'x:\n  - uses: actions/checkout@v7\n' }, /not pinned to a 40-character/);
	refuses('pins', {}, /mise.lock: missing/);
	accepts('pins', { ...lock, 'okteto.yaml': 'dev:\n  image: ${OKTETO_BUILD_SERVER_DEV_IMAGE}\n' });
	refuses('pins', { ...lock, 'okteto.yaml': 'dev:\n  image: ${SOME_IMAGE}\n' }, /is not pinned/);
});
test('secrets refuses a private key and hides it', () => {
	const body = 'MIIEowIBAAKCAQEA'.repeat(8);
	const key = `-----BEGIN RSA PRIVATE KEY-----\n${body}\n-----END RSA PRIVATE KEY-----\n`;
	const { status, output } = check('secrets', { 'server/key.pem': key });
	assert.equal(status, 1, output);
	assert.match(output, /server\/key.pem/);
	assert.ok(!output.includes(body));
});
