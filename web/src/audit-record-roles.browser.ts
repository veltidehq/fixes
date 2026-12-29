// Browser tests: the entries of the roles in a Project and of its Approvers in the audit record.
import {
	PATH,
	action,
	alert,
	asked,
	entryRows,
	expectSeen,
	panel,
	rows,
	show
} from './audit-record-panel';
import {
	type SentEntry,
	asSubject,
	auditEntries,
	auditProjects,
	parties
} from './built-audit-record';
import { expect, test } from './built-interface';

const BY_ADA = 'Changed by Ada Lovelace (ada@example.com)';
/** The words of each action, which the spec does not fix. The order is the one of the times. */
const ROLE_ACTIONS = [
	['maintainer_role_given', 'Role Maintainer given'],
	['viewer_role_given', 'Role Viewer given'],
	['project_role_taken', 'Role in a Project taken'],
	['approver_named', 'Approver named'],
	['approver_removed', 'Approver removed']
] as const;
const entries: SentEntry[] = ROLE_ACTIONS.map(([action], index) => ({
	id: `019b5000-0000-7000-8000-00000000002${String(index)}`,
	created_at: `2026-12-28T1${String(index)}:00:00.000000Z`,
	action,
	person: parties.ada,
	run: null,
	subject: asSubject(parties.grace),
	project: auditProjects.billing
}));

test('a change of a role in a Project names the action, the person and the Project', async ({
	page,
	server
}) => {
	server.audit.entries = [auditEntries.taken, ...entries];
	await page.goto(PATH);
	await expect(entryRows(page)).toHaveCount(6);
	await expect(alert(page)).toHaveCount(0);
	for (const [index, [, words]] of ROLE_ACTIONS.entries()) {
		// The newest entry is first.
		const lines = entryRows(page)
			.nth(4 - index)
			.getByRole('paragraph');
		await expect(lines).toHaveText([
			words,
			'Grace Hopper (grace@example.com)',
			'Project Billing',
			BY_ADA
		]);
		await expectSeen(lines.first());
	}
});

test('the filter has the five actions of the roles, and Show asks for them', async ({
	page,
	server
}) => {
	server.audit.entries = [...Object.values(auditEntries), ...entries];
	await page.goto(PATH);
	await expect(entryRows(page)).toHaveCount(8);
	const actions = panel(page).getByRole('group', { name: 'Action' }).getByRole('checkbox');
	await expect(actions).toHaveCount(15);
	const chosen: string[] = [];
	for (const [value, words] of ROLE_ACTIONS) {
		await expect(action(page, words)).not.toBeChecked();
		await action(page, words).check();
		await show(page).click();
		chosen.push(value);
		await expect(entryRows(page)).toHaveCount(chosen.length);
		await expect(rows(page, words)).toHaveCount(1);
		expect(server.audit.listAsked.map(asked).at(-1)).toEqual({ action: chosen.toSorted() });
	}
	// The address keeps the filter, so a reload shows the same entries.
	await page.reload();
	await expect(entryRows(page)).toHaveCount(5);
	await expect(action(page, 'Approver removed')).toBeChecked();
});
