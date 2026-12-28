// Browser tests: the entries of the GitHub connection in the audit record, and an action that the page does not know.
import {
	PATH,
	TAKEN,
	action,
	alert,
	asked,
	entryRows,
	expectSeen,
	panel,
	rows,
	show
} from './audit-record-panel';
import { auditEntries, githubEntries } from './built-audit-record';
import { expect, test } from './built-interface';
import { AUDIT_ACTIONS } from './github-panel';

/** The spec fixes this text. */
const UNKNOWN = 'A change that this page does not know. Reload the page.';
const BY_ADA = 'Changed by Ada Lovelace (ada@example.com)';
const { connected, keySaved, secretSaved } = AUDIT_ACTIONS;

test('a connection of GitHub shows its three entries, each with its action and who did it', async ({
	page,
	server
}) => {
	server.audit.entries = [auditEntries.taken, ...Object.values(githubEntries)];
	await page.goto(PATH);
	await expect(entryRows(page)).toHaveCount(4);
	await expect(alert(page)).toHaveCount(0);
	// The three entries have the same time, so the one with the last ID is first.
	for (const [number, name] of [
		[0, secretSaved],
		[1, keySaved],
		[2, connected]
	] as const) {
		const row = entryRows(page).nth(number);
		// By the role, so a text that is hidden from a screen reader does not count.
		const lines = row.getByRole('paragraph');
		await expect(lines).toHaveText([name, BY_ADA]);
		await expect(row.getByRole('time')).toHaveText(/^26 Dec(ember)? 2026.*11:45$/);
		for (const text of [...(await lines.all()), row.getByRole('time')]) await expectSeen(text);
	}
});

test('the filter has the three actions of the GitHub connection, and Show asks for them', async ({
	page,
	server
}) => {
	server.audit.entries = [...Object.values(auditEntries), ...Object.values(githubEntries)];
	await page.goto(PATH);
	await expect(entryRows(page)).toHaveCount(6);
	const actions = panel(page).getByRole('group', { name: 'Action' }).getByRole('checkbox');
	await expect(actions).toHaveCount(10);
	const chosen: string[] = [];
	for (const [name, value] of [
		[connected, 'github_app_connected'],
		[keySaved, 'github_private_key_saved'],
		[secretSaved, 'github_webhook_secret_saved']
	] as const) {
		await expect(action(page, name)).not.toBeChecked();
		await action(page, name).check();
		await show(page).click();
		chosen.push(value);
		await expect(entryRows(page)).toHaveCount(chosen.length);
		await expect(rows(page, name)).toHaveCount(1);
		expect(server.audit.listAsked.map(asked).at(-1)).toEqual({ action: chosen });
	}
	// The address keeps the filter, so a reload shows the same entries.
	await page.reload();
	await expect(entryRows(page)).toHaveCount(3);
	await expect(action(page, secretSaved)).toBeChecked();
});

test('an entry with an action that the page does not know says so, and the list stays', async ({
	page,
	server
}) => {
	const newer = { ...githubEntries.connected, action: 'fix_pr_opened' };
	server.audit.entries = [auditEntries.taken, newer];
	await page.goto(PATH);
	await expect(entryRows(page)).toHaveCount(2);
	const lines = entryRows(page).first().getByRole('paragraph');
	await expect(lines).toHaveText([UNKNOWN, BY_ADA]);
	await expectSeen(lines.first());
	await expect(rows(page, TAKEN)).toHaveCount(1);
	await expect(alert(page)).toHaveCount(0);
	await expect(panel(page)).not.toContainText(/fix_pr_opened|undefined/);
});

test('an unknown action with the name of a built-in field of JavaScript is unknown too', async ({
	page,
	server
}) => {
	server.audit.entries = [{ ...githubEntries.connected, action: 'constructor' }];
	await page.goto(PATH);
	await expect(entryRows(page).getByRole('paragraph')).toHaveText([UNKNOWN, BY_ADA]);
});
