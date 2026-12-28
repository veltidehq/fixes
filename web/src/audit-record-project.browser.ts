// Browser tests: a Project and a Run in the audit record, and the filter by Project.
import type { Page } from '@playwright/test';
import {
	NOT_READABLE,
	PATH,
	TAKEN,
	action,
	alert,
	asked,
	changedBy,
	expectSeen,
	exportButton,
	panel,
	ready,
	show
} from './audit-record-panel';
import { RUN, auditEntries, auditProjects, fileOf, projectEntries } from './built-audit-record';
import { type Answer, answers, expect, test } from './built-interface';

const { billing, accounts } = auditProjects;
const entries = (page: Page) => panel(page).getByRole('listitem');
const project = (page: Page) => panel(page).getByRole('combobox', { name: 'Project' });
const all = [auditEntries.taken, ...Object.values(projectEntries)];

test('an entry of a Project names it one time, and an entry of a Run names the Run', async ({
	page,
	server
}) => {
	// A Run that changed something about a person has a line for each.
	const aboutPerson = {
		...projectEntries.byRun,
		id: '019b5000-0000-7000-8000-000000000013',
		created_at: '2026-12-27T11:00:00.000000Z',
		subject: auditEntries.taken.subject
	};
	server.audit.entries = [...all, aboutPerson];
	await page.goto(PATH);
	await expect(entries(page)).toHaveCount(5);
	for (const [number, lines] of [
		[
			0,
			[
				'Project limits changed',
				'Hedy Lamarr (No email address)',
				'Project Billing',
				`Changed by Run ${RUN}`
			]
		],
		[1, ['Project limits changed', 'Project Billing', `Changed by Run ${RUN}`]],
		[2, ['Project added', 'Project accounts', 'Changed by Grace Hopper (grace@example.com)']],
		[3, ['Project added', 'Project Billing', 'Changed by Ada Lovelace (ada@example.com)']],
		[4, [TAKEN, 'Hedy Lamarr (No email address)', 'Changed by Grace Hopper (grace@example.com)']]
	] as const) {
		const texts = entries(page).nth(number).getByRole('paragraph');
		await expect(texts).toHaveText([...lines]);
		for (const text of await texts.all()) await expectSeen(text);
	}
	await expect(panel(page)).not.toContainText(/null|undefined/);
	// A Run is nobody in the list of the people.
	await expect(changedBy(page).locator('option')).toHaveCount(3);
});

test('the filter by Project holds for the list, the address and the file', async ({
	page,
	server
}) => {
	server.audit.entries = all;
	await page.goto(PATH);
	await expect(project(page)).toHaveValue('');
	await expect(project(page).locator('option')).toHaveText(['All Projects', 'accounts', 'Billing']);
	await project(page).selectOption('Billing');
	await show(page).click();
	await expect(entries(page)).toHaveCount(2);
	await expect(page).toHaveURL(`${PATH}?project=${billing.id}`);
	expect(server.audit.listAsked).toEqual([{}, { project_id: billing.id }]);
	await page.reload();
	await expect(entries(page)).toHaveCount(2);
	await expect(project(page)).toHaveValue(billing.id);
	await expect(project(page).locator('option:checked')).toHaveText('Billing');

	await action(page, 'Project added').check();
	const saved = page.waitForEvent('download');
	await exportButton(page).click();
	await saved;
	await expect(ready(page)).toBeVisible();
	const filter = { project_id: billing.id, action: ['project_added'] };
	expect(server.audit.exportAsked.map(asked)).toEqual([filter]);
	expect(server.audit.filesSent).toEqual([fileOf([projectEntries.added])]);
	await expect(entries(page)).toHaveCount(1);
});

test('two Projects with the same name are different in the filter', async ({ page, server }) => {
	const same = { ...accounts, name: billing.name };
	server.audit.entries = [
		projectEntries.added,
		{
			...projectEntries.otherAdded,
			subject: { kind: 'project', ...same, email: null },
			project: same
		}
	];
	await page.goto(PATH);
	const names = [billing, accounts].map(({ id }) => `Billing (${id})`);
	await expect(project(page).locator('option')).toHaveCount(3);
	const options = await project(page).locator('option').allTextContents();
	expect(options.slice(1).toSorted()).toEqual(names.toSorted());
});

test('a Project that the record does not have keeps its place in the filter', async ({
	page,
	server
}) => {
	server.audit.entries = [auditEntries.taken, projectEntries.added];
	await page.goto(`${PATH}?project=${accounts.id}`);
	await expect(panel(page).getByText('No entry matches this filter.')).toBeVisible();
	await expect(project(page).locator('option:checked')).toHaveText('The Project in this address');
	await page.goto(`${PATH}?project=billing`);
	await expect(alert(page)).toHaveText(NOT_READABLE);
	expect(server.audit.listAsked.at(-1)).toEqual({ project_id: 'billing' });
});

const oneEntry = (part: object): Answer => {
	const entry = { ...projectEntries.byRun, ...part };
	const page = { audit_entries: [entry], people: [], projects: [], next_cursor: null };
	return (route) => route.fulfill({ json: page });
};
for (const { name, part } of [
	{ name: 'nobody', part: { run: null } },
	{ name: 'a person and a Run', part: { person: auditEntries.taken.person } },
	{ name: 'an object without a kind', part: { subject: auditEntries.taken.person } },
	{ name: 'a Project without a name', part: { project: { id: billing.id } } }
]) {
	test(`an entry with ${name} is not from Fixes`, async ({ page, server }) => {
		server.audit.listAnswer = oneEntry(part);
		await page.goto(PATH);
		await expect(alert(page)).toHaveText('Fixes did not get the entries.');
		server.audit.listAnswer = answers.silence;
	});
}

test('a kind of object that the page does not know still has its name', async ({
	page,
	server
}) => {
	const subject = { kind: 'fix_pr', id: billing.id, name: 'Fix PR #412', email: null };
	server.audit.listAnswer = oneEntry({ subject });
	await page.goto(PATH);
	const lines = entries(page).getByRole('paragraph');
	await expect(lines).toHaveText([
		'Project limits changed',
		'Fix PR #412',
		'Project Billing',
		`Changed by Run ${RUN}`
	]);
});
