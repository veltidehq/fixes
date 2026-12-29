// Browser tests: the entries of the model settings in the audit record.
import {
	GIVEN,
	action,
	alert,
	asked,
	entryRows,
	expectSeen,
	panel,
	rows,
	show
} from './audit-record-panel';
import { auditEntries, modelEntries } from './built-audit-record';
import { expect, test } from './built-interface';

const PATH = '/settings/audit-record';
const CHANGED = 'Model settings changed';
const KEY_SAVED = 'Model key saved';
const BY_ADA = 'Changed by Ada Lovelace (ada@example.com)';

test('an entry of the model settings shows its action and who did it, without a changed person', async ({
	page,
	server
}) => {
	server.audit.entries = [auditEntries.given, modelEntries.changed, modelEntries.keySaved];
	await page.goto(PATH);
	await expect(entryRows(page)).toHaveCount(3);
	await expect(alert(page)).toHaveCount(0);
	// The two entries have the same time, so the one with the later ID is first.
	for (const [number, name] of [
		[0, KEY_SAVED],
		[1, CHANGED]
	] as const) {
		const row = entryRows(page).nth(number);
		// By the role, so a text that is hidden from a screen reader does not count.
		const lines = row.getByRole('paragraph');
		await expect(lines).toHaveText([name, BY_ADA]);
		await expect(row.getByRole('time')).toHaveText(/^25 Dec(ember)? 2026.*10:30$/);
		for (const text of [...(await lines.all()), row.getByRole('time')]) await expectSeen(text);
		await expect(row).not.toContainText(/null|undefined|No email address/);
	}
	// An entry with a changed person still has its line.
	const given = entryRows(page).nth(2).getByRole('paragraph');
	await expect(given).toHaveText([GIVEN, 'Grace Hopper (grace@example.com)', BY_ADA]);
});

test('the filter has the two actions of the model settings, and Show asks for them', async ({
	page,
	server
}) => {
	server.audit.entries = [...Object.values(auditEntries), ...Object.values(modelEntries)];
	await page.goto(PATH);
	await expect(entryRows(page)).toHaveCount(5);
	const actions = panel(page).getByRole('group', { name: 'Action' }).getByRole('checkbox');
	await expect(actions).toHaveCount(15);
	await expect(action(page, CHANGED)).not.toBeChecked();
	await expect(action(page, KEY_SAVED)).not.toBeChecked();

	await action(page, KEY_SAVED).check();
	await show(page).click();
	await expect(entryRows(page)).toHaveCount(1);
	await expect(rows(page, KEY_SAVED)).toHaveCount(1);
	await action(page, CHANGED).check();
	await show(page).click();
	await expect(entryRows(page)).toHaveCount(2);
	await expect(rows(page, CHANGED)).toHaveCount(1);
	const both = { action: ['model_changed', 'model_key_saved'] };
	expect(server.audit.listAsked.map(asked)).toEqual([{}, { action: ['model_key_saved'] }, both]);
	// The address keeps the filter, so a reload shows the same entries.
	await page.reload();
	await expect(entryRows(page)).toHaveCount(2);
	await expect(action(page, KEY_SAVED)).toBeChecked();
	await expect(action(page, CHANGED)).toBeChecked();
});
