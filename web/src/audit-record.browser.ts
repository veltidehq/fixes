import type { Page } from '@playwright/test';
import { type Question, auditEntries, parties } from './built-audit-record';
import { type Answer, answers, expect, held, people, test } from './built-interface';
import type { AuditEntry } from './lib/api/client';

const PATH = '/settings/audit-record';
const NOT_FOUND = 'This page does not exist.';
const NO_ENTRIES = 'There are no entries yet.';
const NO_MATCH = 'No entry matches this filter.';
const NOT_READABLE = 'Fixes cannot read this filter.';
const NO_ANSWER = 'Fixes did not get the entries.';
/** The option of a person whose name the page does not know, because no entry in the answer has it. */
const UNKNOWN_PERSON = 'The person in this address';
const GIVEN = 'Role Admin given';
const TAKEN = 'Role Admin taken';
const FIRST_ADMIN = 'First Admin named';
const LIME = 'rgb(200, 241, 105)';
const { ada, grace, hedy } = parties;

const shell = (page: Page) => page.getByRole('navigation', { name: 'Main' });
const panels = (page: Page) =>
	page.locator('section[aria-labelledby=list-title]').getByRole('link');
const auditLink = (page: Page) => page.getByRole('link', { name: /^Audit record/ });
const panel = (page: Page) => page.locator('section[aria-labelledby=detail-title]');
/** The entries with this name, which are list items or table rows. */
const rows = (page: Page, name: string | RegExp) =>
	panel(page).getByRole('listitem').or(panel(page).getByRole('row')).filter({ hasText: name });
const entryRows = (page: Page) => rows(page, /Lovelace|Hopper|Lamarr|Person \d\d/);
const changedBy = (page: Page) => panel(page).getByRole('combobox', { name: 'Changed by' });
const chosenPerson = (page: Page) => changedBy(page).locator('option:checked');
const action = (page: Page, name: string) =>
	panel(page).getByRole('group', { name: 'Action' }).getByRole('checkbox', { name });
const from = (page: Page) => panel(page).getByLabel('From', { exact: true });
const to = (page: Page) => panel(page).getByLabel('To', { exact: true });
const show = (page: Page) => panel(page).getByRole('button', { name: 'Show', exact: true });
const entriesTitle = (page: Page) => panel(page).getByRole('heading', { name: 'Entries' });
const clearFilter = (page: Page) => panel(page).getByRole('link', { name: 'Clear filter' });
const alert = (page: Page) => panel(page).getByRole('alert');
const loading = (page: Page) => panel(page).getByRole('status').filter({ hasText: 'Loading' });
const tryAgain = (page: Page) => panel(page).getByRole('button', { name: /^Try again/ });

/** A question as a test compares it: the actions in any order, and the times as moments. */
const asked = ({ action, from, until, ...others }: Question) => ({
	...others,
	...(action === undefined ? {} : { action: action.split(',').sort() }),
	...(from === undefined ? {} : { from: new Date(from).toISOString() }),
	...(until === undefined ? {} : { until: new Date(until).toISOString() })
});

const oneTurn = (page: Page) =>
	page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 50)));

/** Does the step, then waits for the answer about the session and for one turn of the page. */
async function afterTheAnswer(page: Page, step: () => Promise<unknown>) {
	const answer = page.waitForResponse('**/api/v1/people/me');
	await step();
	await (await answer).finished();
	await oneTurn(page);
}

/** Opens the panel as an Admin and waits for the three entries of each test. */
async function openPanel(page: Page) {
	await page.goto(PATH);
	await expect(entryRows(page)).toHaveCount(3);
}

/** 30 entries of November 2026, one each day at 12:00, so that a filter for them has a second page with 5. */
const manyEntries: AuditEntry[] = Array.from({ length: 30 }, (_, index) => ({
	id: `019b5000-0000-7000-9000-0000000000${String(index + 10)}`,
	created_at: new Date(Date.UTC(2026, 10, index + 1, 12)).toISOString(),
	action: 'role_given',
	person: ada,
	subject: {
		id: `019b4f2c-0000-7000-8000-0000000000${String(index + 10)}`,
		name: `Person ${String(index + 10)}`,
		email: null
	}
}));

test('the Admin opens the audit record: the filter, and each entry with who did what and when', async ({
	page,
	server
}) => {
	// One more person who did something, without an address.
	const byHedy: AuditEntry = {
		id: '019b5000-0000-7000-8000-000000000004',
		created_at: '2026-12-21T07:00:00Z',
		action: 'role_given',
		person: hedy,
		subject: ada
	};
	server.audit.entries = [...Object.values(auditEntries), byHedy];
	await page.goto('/settings');
	await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
	// Settings opens Personal, so that it asks for no entries.
	expect(server.audit.listAsked).toEqual([]);
	await expect(auditLink(page)).toBeVisible();
	await auditLink(page).click();
	await expect(page).toHaveURL(PATH);
	await expect(page).toHaveTitle('Audit record · Fixes');
	await expect(page.getByRole('heading', { level: 2, name: 'Audit record' })).toBeVisible();
	await expect(panels(page)).toHaveText([/^Access/, /^Audit record/, /^Personal/]);
	await expect(auditLink(page)).toContainText('Who changed what');
	await expect(auditLink(page)).toHaveAttribute('aria-current', 'true');

	// The newest first, each with the action in words, whom it changed, and who did it with the address.
	await expect(entriesTitle(page)).toBeVisible();
	await expect(entryRows(page)).toHaveCount(4);
	for (const [row, words] of [
		[
			0,
			[TAKEN, 'Hedy Lamarr', 'Grace Hopper', 'grace@example.com', /24 Dec(ember)? 2026/, '09:12']
		],
		[1, [GIVEN, 'Grace Hopper', 'Ada Lovelace', 'ada@example.com', /23 Dec(ember)? 2026/, '14:30']],
		[2, [FIRST_ADMIN, 'Ada Lovelace', 'ada@example.com', /22 Dec(ember)? 2026/, '08:05']],
		[3, [GIVEN, 'Ada Lovelace', 'Hedy Lamarr', 'No email address', /21 Dec(ember)? 2026/, '07:00']]
	] as const) {
		for (const word of words) await expect(entryRows(page).nth(row)).toContainText(word);
	}
	await expect(entryRows(page).nth(0)).not.toContainText('Ada Lovelace');

	// Native fields. The people are the ones who did something, in the order of the names.
	await expect(changedBy(page)).toHaveValue('');
	const options = changedBy(page).locator('option');
	await expect(options).toHaveText([
		'Everybody',
		/Ada Lovelace.*ada@example\.com/,
		/Grace Hopper.*grace@example\.com/,
		/Hedy Lamarr.*No email address/
	]);
	const values = await options.evaluateAll((all) => all.map((one) => one.getAttribute('value')));
	expect(values).toEqual(['', ada.id, grace.id, hedy.id]);
	const actions = panel(page).getByRole('group', { name: 'Action' }).getByRole('checkbox');
	await expect(actions).toHaveCount(3);
	for (const name of [FIRST_ADMIN, GIVEN, TAKEN]) {
		await expect(action(page, name)).not.toBeChecked();
	}
	for (const field of [from(page), to(page)]) {
		await expect(field).toHaveAttribute('type', 'date');
		await expect(field).toHaveValue('');
	}
	// Lime is for the one main action of a page, and this panel has none. It has no dialog either.
	await expect(panel(page).getByRole('button')).toHaveText(['Show', 'Export']);
	for (const button of await panel(page).getByRole('button').all()) {
		await expect(button).not.toHaveCSS('background-color', LIME);
	}
	await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
	expect(server.audit.listAsked).toEqual([{}]);
	expect(server.audit.exportAsked).toEqual([]);
});

test('a person without the role sees no Audit record on any page, and the page asks for no entries', async ({
	page,
	server
}) => {
	// With the role, the row is there: so the search below can find one. The Admin also makes a filter.
	await openPanel(page);
	await expect(auditLink(page)).toBeVisible();
	await action(page, GIVEN).check();
	await show(page).click();
	await expect(entryRows(page)).toHaveCount(1);
	const { pathname, search } = new URL(page.url());
	expect(search).not.toBe('');
	expect(server.audit.listAsked).toHaveLength(2);

	server.person = people.withoutRole;
	const addresses = ['/', '/problems', '/settings', '/settings/personal'];
	const ofThePanel = [PATH, pathname + search];
	for (const path of [...addresses, ...ofThePanel]) {
		await afterTheAnswer(page, () => page.goto(path));
		await expect(shell(page)).toBeVisible();
		await expect(auditLink(page), path).toHaveCount(0);
		await expect(page.getByRole('main'), path).not.toContainText('Audit record');
		const notFound = page.getByRole('heading', { name: NOT_FOUND });
		await expect(notFound, path).toHaveCount(ofThePanel.includes(path) ? 1 : 0);
	}
	await afterTheAnswer(page, () => page.goto('/settings'));
	await expect(panels(page)).toHaveText([/^Personal/]);
	expect(server.refused).toBe(0);
	expect(server.audit.listAsked).toHaveLength(2);
	expect(server.audit.exportAsked).toEqual([]);
});

test('Show asks one time with all fields, and the filter is in the address for a reload and for Back', async ({
	page,
	server
}) => {
	await openPanel(page);
	await changedBy(page).selectOption(ada.id);
	await action(page, GIVEN).check();
	await action(page, FIRST_ADMIN).check();
	await from(page).fill('2026-12-01');
	await to(page).fill('2026-12-23');
	// A field asks nothing, because a date field changes four times while a person types a year.
	await oneTurn(page);
	expect(server.audit.listAsked).toEqual([{}]);
	await show(page).click();
	await expect(entriesTitle(page)).toBeFocused();
	// To is the whole day, so the entry of 23 December at 14:30 matches.
	await expect(entryRows(page)).toHaveCount(2);
	const filter = {
		person_id: ada.id,
		action: ['first_admin_named', 'role_given'],
		from: '2026-12-01T00:00:00.000Z',
		until: '2026-12-24T00:00:00.000Z'
	};
	expect(server.audit.listAsked.map(asked)).toEqual([{}, filter]);
	expect(new URL(page.url()).search).not.toBe('');

	await page.reload();
	await expect(entryRows(page)).toHaveCount(2);
	await expect(changedBy(page)).toHaveValue(ada.id);
	await expect(action(page, GIVEN)).toBeChecked();
	await expect(action(page, FIRST_ADMIN)).toBeChecked();
	await expect(action(page, TAKEN)).not.toBeChecked();
	await expect(from(page)).toHaveValue('2026-12-01');
	await expect(to(page)).toHaveValue('2026-12-23');
	expect(server.audit.listAsked.map(asked)).toEqual([{}, filter, filter]);

	await page.goBack();
	await expect(entryRows(page)).toHaveCount(3);
	await expect(changedBy(page)).toHaveValue('');
	await expect(action(page, GIVEN)).not.toBeChecked();
	await expect(from(page)).toHaveValue('');
	await expect(to(page)).toHaveValue('');
	await page.goForward();
	await expect(entryRows(page)).toHaveCount(2);
	await expect(to(page)).toHaveValue('2026-12-23');
	expect(server.audit.listAsked.map(asked)).toEqual([{}, filter, filter, {}, filter]);
	// Show without a change loads the entries again.
	await show(page).click();
	const all = [{}, filter, filter, {}, filter, filter];
	await expect.poll(() => server.audit.listAsked.map(asked)).toEqual(all);
	await expect(entriesTitle(page)).toBeFocused();
	await expect(entryRows(page)).toHaveCount(2);
});

test.describe('in a time zone that is not UTC', () => {
	test.use({ timezoneId: 'Europe/Berlin' });

	for (const [name, day, start, end] of [
		['a day in summer', '2026-07-01', '2026-06-30T22:00:00.000Z', '2026-07-01T22:00:00.000Z'],
		['the day of 23 hours', '2026-03-29', '2026-03-28T23:00:00.000Z', '2026-03-29T22:00:00.000Z'],
		['the day of 25 hours', '2026-10-25', '2026-10-24T22:00:00.000Z', '2026-10-25T23:00:00.000Z']
	] as const) {
		test(`From and To are whole days in the time zone of the browser: ${name}`, async ({
			page,
			server
		}) => {
			await openPanel(page);
			await from(page).fill(day);
			await to(page).fill(day);
			await show(page).click();
			await expect(panel(page).getByText(NO_MATCH)).toBeVisible();
			const filter = { from: start, until: end };
			expect(server.audit.listAsked.map(asked)).toEqual([{}, filter]);
			// The address keeps the day of the person, also when it is opened again.
			await page.reload();
			await expect(panel(page).getByText(NO_MATCH)).toBeVisible();
			await expect(from(page)).toHaveValue(day);
			await expect(to(page)).toHaveValue(day);
			expect(server.audit.listAsked.map(asked)).toEqual([{}, filter, filter]);
		});
	}

	test('an entry shows its time in the time zone of the browser, as the filter counts it', async ({
		page
	}) => {
		await openPanel(page);
		await expect(rows(page, 'Hedy Lamarr')).toContainText(/24 Dec(ember)? 2026/);
		await expect(rows(page, 'Hedy Lamarr')).toContainText('10:12');
	});
});

test('a filter that Fixes refuses shows an alert, and Clear filter shows all entries again', async ({
	page,
	server
}) => {
	await openPanel(page);
	await to(page).fill('2026-12-22');
	server.audit.listAnswer = answers.invalidRequest;
	await show(page).click();
	await expect(alert(page)).toContainText(NOT_READABLE);
	await expect(entryRows(page)).toHaveCount(0);
	await expect(tryAgain(page)).toHaveCount(0);
	await expect(to(page)).toHaveValue('2026-12-22');
	await page.reload();
	await expect(alert(page)).toContainText(NOT_READABLE);
	await expect(to(page)).toHaveValue('2026-12-22');

	server.audit.listAnswer = undefined;
	await clearFilter(page).click();
	await expect(entryRows(page)).toHaveCount(3);
	await expect(alert(page)).toHaveCount(0);
	await expect(to(page)).toHaveValue('');
	const refused = { until: '2026-12-23T00:00:00.000Z' };
	expect(server.audit.listAsked.map(asked)).toEqual([{}, refused, refused, {}]);
});

test('without entries the panel says so, and a filter that matches nothing has the link Clear filter', async ({
	page,
	server
}) => {
	server.audit.entries = [];
	await page.goto(PATH);
	await expect(panel(page).getByText(NO_ENTRIES)).toBeVisible();
	await expect(clearFilter(page)).toHaveCount(0);
	await expect(changedBy(page).locator('option')).toHaveText(['Everybody']);

	server.audit.entries = Object.values(auditEntries);
	await page.reload();
	await expect(entryRows(page)).toHaveCount(3);
	await from(page).fill('2027-01-01');
	await show(page).click();
	await expect(panel(page).getByText(NO_MATCH)).toBeVisible();
	await expect(panel(page).getByText(NO_ENTRIES)).toHaveCount(0);
	await expect(entryRows(page)).toHaveCount(0);
	// The people do not depend on the filter, so another choice is still possible.
	await expect(changedBy(page).locator('option')).toHaveCount(3);
	await clearFilter(page).click();
	await expect(entryRows(page)).toHaveCount(3);
	await expect(from(page)).toHaveValue('');
	const none = { from: '2027-01-01T00:00:00.000Z' };
	expect(server.audit.listAsked.map(asked)).toEqual([{}, {}, none, {}]);
});

test('a person of the address who is not in the options stays in the filter', async ({
	page,
	server
}) => {
	await openPanel(page);
	await changedBy(page).selectOption(grace.id);
	await show(page).click();
	await expect(entryRows(page)).toHaveCount(1);
	const address = page.url();

	// The data is on its way: the page does not know the name yet.
	const list = held(server.audit.sendPage);
	server.audit.listAnswer = list.answer;
	await page.goto(address);
	await expect(loading(page)).toBeVisible();
	await expect(changedBy(page)).toHaveValue(grace.id);
	await expect(chosenPerson(page)).toHaveText(UNKNOWN_PERSON);
	list.release();
	await expect(entryRows(page)).toHaveCount(1);
	await expect(chosenPerson(page)).toHaveText(/Grace Hopper.*grace@example\.com/);

	// The person did nothing that has an entry, so no answer has the name.
	server.audit.listAnswer = undefined;
	server.audit.entries = [auditEntries.firstAdmin, auditEntries.given];
	await page.reload();
	await expect(panel(page).getByText(NO_MATCH)).toBeVisible();
	await expect(changedBy(page)).toHaveValue(grace.id);
	await expect(chosenPerson(page)).toHaveText(UNKNOWN_PERSON);
	await show(page).click();
	const ofGrace = { person_id: grace.id };
	const all = [{}, ofGrace, ofGrace, ofGrace, ofGrace];
	await expect.poll(() => server.audit.listAsked.map(asked)).toEqual(all);
	await expect(changedBy(page)).toHaveValue(grace.id);
});

test('more than 25 entries are on pages that keep the filter, so Back works', async ({
	page,
	server
}) => {
	server.audit.entries = [...Object.values(auditEntries), ...manyEntries];
	const next = panel(page).getByRole('link', { name: 'Next page' });
	const first = panel(page).getByRole('link', { name: 'First page' });
	await page.goto(PATH);
	// The three entries of December are newer.
	await expect(rows(page, /Person \d\d/)).toHaveCount(22);
	await action(page, GIVEN).check();
	await from(page).fill('2026-11-01');
	await to(page).fill('2026-11-30');
	await show(page).click();
	await expect(rows(page, /Person \d\d/)).toHaveCount(25);
	await expect(first).toHaveCount(0);

	await next.click();
	await expect(rows(page, /Person \d\d/)).toHaveCount(5);
	// The reader stays at the entries, and does not start again at the top of Fixes.
	await expect(entriesTitle(page)).toBeFocused();
	await expect(rows(page, 'Person 10')).toBeVisible();
	await expect(next).toHaveCount(0);
	await expect(from(page)).toHaveValue('2026-11-01');
	await expect(action(page, GIVEN)).toBeChecked();
	const filter = {
		action: ['role_given'],
		from: '2026-11-01T00:00:00.000Z',
		until: '2026-12-01T00:00:00.000Z'
	};
	// The cursor has the signs `+`, `/` and `=`, which the address and the request must keep.
	const second = { ...filter, cursor: '25+/=' };
	expect(server.audit.listAsked.map(asked)).toEqual([{}, filter, second]);

	await page.goBack();
	await expect(rows(page, /Person \d\d/)).toHaveCount(25);
	await page.goForward();
	await expect(rows(page, 'Person 10')).toBeVisible();
	await first.click();
	await expect(rows(page, /Person \d\d/)).toHaveCount(25);
	await expect(entriesTitle(page)).toBeFocused();
	await expect(to(page)).toHaveValue('2026-11-30');
	const all = [{}, filter, second, filter, second, filter];
	expect(server.audit.listAsked.map(asked)).toEqual(all);
});

test('while the entries are on their way, a status says Loading and the filter stays on the page', async ({
	page,
	server
}) => {
	const list = held(server.audit.sendPage);
	server.audit.listAnswer = list.answer;
	await page.goto(PATH);
	await expect(loading(page)).toBeVisible();
	await expect(changedBy(page)).toBeVisible();
	await expect(show(page)).toBeVisible();
	await expect(entryRows(page)).toHaveCount(0);
	await expect(alert(page)).toHaveCount(0);
	list.release();
	await expect(entryRows(page)).toHaveCount(3);
	await expect(loading(page)).toHaveCount(0);
});

const { id, created_at, subject } = auditEntries.taken;
const entryWithoutPerson: Answer = (route) => {
	const entry = { id, created_at, action: 'role_taken', subject };
	return route.fulfill({ json: { audit_entries: [entry], people: [], next_cursor: null } });
};

for (const { name, answer } of [
	{ name: 'a page of a proxy', answer: answers.proxyPage },
	{ name: 'an answer of another program', answer: answers.otherProgram },
	{ name: 'an entry without the person who did it', answer: entryWithoutPerson },
	{ name: 'no answer in 5 s', answer: answers.silence }
]) {
	test(`${name} for the entries shows an alert with Try again`, async ({ page, server }) => {
		server.audit.listAnswer = answer;
		await page.goto(PATH);
		await expect(alert(page)).toHaveText(NO_ANSWER, { timeout: 15_000 });
		await expect(entryRows(page)).toHaveCount(0);
		await expect(clearFilter(page)).toHaveCount(0);
		server.audit.listAnswer = undefined;
		await tryAgain(page).click();
		await expect(entryRows(page)).toHaveCount(3);
		await expect(alert(page)).toHaveCount(0);
		expect(server.audit.listAsked).toEqual([{}, {}]);
	});
}

test('a role that is lost while the panel is open closes the panel at the next answer', async ({
	page,
	server
}) => {
	await openPanel(page);
	const sessionAsked = server.sessionAsked;
	server.person = { ...people.admin, is_admin: false };
	await show(page).click();
	await expect(page.getByRole('heading', { name: NOT_FOUND })).toBeVisible();
	await expect(page).toHaveURL(PATH);
	await expect(auditLink(page)).toHaveCount(0);
	await expect(entryRows(page)).toHaveCount(0);
	// Fixes asked again who the person is, and asked for no data after that.
	await oneTurn(page);
	expect(server.sessionAsked).toBe(sessionAsked + 1);
	expect(server.refused).toBe(1);
});

test('a session that ends while the panel is open leads to the sign-in page and back to the filter', async ({
	page,
	server
}) => {
	await openPanel(page);
	await action(page, TAKEN).check();
	await show(page).click();
	await expect(entryRows(page)).toHaveCount(1);
	server.person = undefined;
	await show(page).click();
	await expect(page.getByText('Your session ended.')).toBeVisible();
	await expect(shell(page)).toHaveCount(0);
	await page.getByRole('link', { name: 'Sign in' }).click();
	await expect(entryRows(page)).toHaveCount(1);
	await expect(rows(page, 'Hedy Lamarr')).toContainText(TAKEN);
	await expect(action(page, TAKEN)).toBeChecked();
	expect(server.signIns).toHaveLength(1);
	expect(server.signIns[0]).toMatch(/^\/settings\/audit-record\?/);
	const filter = { action: ['role_taken'] };
	expect(server.audit.listAsked.map(asked)).toEqual([{}, filter, filter]);
});
