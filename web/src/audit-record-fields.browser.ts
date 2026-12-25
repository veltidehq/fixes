import type { Page } from '@playwright/test';
import { auditEntries } from './built-audit-record';
import { answers, expect, held, people, test } from './built-interface';
import type { AuditEntry } from './lib/api/client';

const PATH = '/settings/audit-record';
const NOT_READABLE = 'Fixes cannot read this filter.';

const panel = (page: Page) => page.locator('section[aria-labelledby=detail-title]');
const entryRows = (page: Page) => panel(page).getByRole('listitem');
const from = (page: Page) => panel(page).getByLabel('From', { exact: true });
const to = (page: Page) => panel(page).getByLabel('To', { exact: true });
const taken = (page: Page) => panel(page).getByRole('checkbox', { name: 'Role Admin taken' });
const show = (page: Page) => panel(page).getByRole('button', { name: 'Show', exact: true });
const exportButton = (page: Page) => panel(page).getByRole('button', { name: /^Export/ });
const nextPage = (page: Page) => panel(page).getByRole('link', { name: 'Next page' });
const oneTurn = (page: Page) =>
	page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 50)));

async function openPanel(page: Page) {
	await page.goto(PATH);
	await expect(entryRows(page)).toHaveCount(3);
}

/** 30 entries, so that the list has a second page with 5 rows. */
const manyEntries: AuditEntry[] = Array.from({ length: 30 }, (_, index) => ({
	...auditEntries.given,
	id: `019b5000-0000-7000-9000-0000000000${String(index + 10)}`
}));

test('a day that is only half typed is no filter: Show and Export wait for the rest', async ({
	page,
	server
}) => {
	await openPanel(page);
	await from(page).focus();
	await page.keyboard.type('24');
	for (const button of [show(page), exportButton(page)]) {
		await button.click();
		await oneTurn(page);
		await expect(from(page)).toBeFocused();
	}
	await expect(page).toHaveURL(PATH);
	expect(server.audit.listAsked).toEqual([{}]);
	expect(server.audit.exportAsked).toEqual([]);
});

test('the date fields refuse a day that is too late for the server', async ({ page, server }) => {
	await openPanel(page);
	for (const field of [from(page), to(page)]) {
		await field.fill('9999-12-30');
		await show(page).click();
		await oneTurn(page);
		await expect(field).toBeFocused();
		await field.fill('9998-12-31');
	}
	expect(server.audit.listAsked).toEqual([{}]);
	await show(page).click();
	await expect.poll(() => server.audit.listAsked).toHaveLength(2);
});

for (const query of ['from=yesterday', 'to=2026-02-30', 'person=ada', 'action=role_lost']) {
	test(`Fixes gets a value of the address that nobody can read, and refuses it: ${query}`, async ({
		page,
		server
	}) => {
		await page.goto(`${PATH}?${query}`);
		await expect(panel(page).getByRole('alert')).toHaveText(NOT_READABLE);
		await expect(entryRows(page)).toHaveCount(0);
		// Show does not lose the value, because the list would then have too many entries.
		await show(page).click();
		await expect.poll(() => server.audit.listAsked).toHaveLength(2);
		await expect(panel(page).getByRole('alert')).toHaveText(NOT_READABLE);
		const [first, second] = server.audit.listAsked;
		expect(Object.values(first ?? {})).toEqual([query.split('=')[1]]);
		expect(second).toEqual(first);
		// Another try cannot help, so Export does not ask for one.
		await exportButton(page).click();
		await expect(panel(page).getByRole('alert')).toHaveText([NOT_READABLE, NOT_READABLE]);
		await panel(page).getByRole('link', { name: 'Clear filter' }).click();
		await expect(entryRows(page)).toHaveCount(3);
		await expect(panel(page).getByRole('heading', { name: 'Entries' })).toBeFocused();
	});
}

test.describe('in a time zone where the clocks change at midnight', () => {
	test.use({ timezoneId: 'Africa/Cairo' });

	test('a day without a midnight starts at its first moment and ends at the next midnight', async ({
		page,
		server
	}) => {
		await openPanel(page);
		// On this day in Cairo, 01:00 follows 23:59.
		await from(page).fill('2026-04-24');
		await to(page).fill('2026-04-24');
		await show(page).click();
		await expect.poll(() => server.audit.listAsked).toHaveLength(2);
		const day = { from: '2026-04-23T22:00:00.000Z', until: '2026-04-24T21:00:00.000Z' };
		expect(server.audit.listAsked[1]).toEqual(day);
	});
});

test('an answer to an earlier filter does not replace the entries of the open one', async ({
	page,
	server
}) => {
	await openPanel(page);
	const old = held(server.audit.sendPage);
	server.audit.listAnswer = old.answer;
	await show(page).click();
	await expect.poll(() => server.audit.listAsked).toHaveLength(2);
	server.audit.listAnswer = undefined;
	await taken(page).check();
	await show(page).click();
	await expect(entryRows(page)).toHaveCount(1);
	const answered = page.waitForResponse('**/api/v1/audit-entries');
	old.release();
	await (await answered).finished();
	await oneTurn(page);
	await expect(entryRows(page)).toHaveCount(1);
});

test('Export on a later page keeps the page, and Show opens the first one', async ({
	page,
	server
}) => {
	server.audit.entries = manyEntries;
	await page.goto(PATH);
	await nextPage(page).click();
	await expect(entryRows(page)).toHaveCount(5);
	const address = page.url();
	const saved = page.waitForEvent('download');
	await exportButton(page).click();
	await saved;
	await expect(entryRows(page)).toHaveCount(5);
	await expect(page).toHaveURL(address);
	expect(server.audit.listAsked).toHaveLength(2);
	// The file has all pages.
	expect(server.audit.exportAsked).toEqual([{}]);
	await show(page).click();
	await expect(entryRows(page)).toHaveCount(25);
	await expect(page).toHaveURL(PATH);
});

test('a person who leaves the panel gets no file and starts no question for entries', async ({
	page,
	server
}) => {
	const downloads: unknown[] = [];
	page.on('download', (file) => downloads.push(file));
	await openPanel(page);
	await taken(page).check();
	await show(page).click();
	await expect(entryRows(page)).toHaveCount(1);
	const file = held(server.audit.sendFile);
	server.audit.exportAnswer = file.answer;
	await exportButton(page).click();
	await expect.poll(() => server.audit.exportAsked).toHaveLength(1);
	await page.getByRole('link', { name: 'Problems' }).click();
	await expect(page.getByRole('heading', { level: 1, name: 'Problems' })).toBeVisible();
	const answered = page.waitForResponse('**/api/v1/audit-entries/export?*');
	file.release();
	await (await answered).finished();
	await oneTurn(page);
	expect(downloads).toEqual([]);
	expect(server.audit.listAsked).toHaveLength(2);
});

for (const { name, person, expected } of [
	{ name: 'role', person: people.withoutRole, expected: 'This page does not exist.' },
	{ name: 'session', person: undefined, expected: 'Your session ended.' }
]) {
	test(`Export without the ${name} closes the panel`, async ({ page, server }) => {
		await openPanel(page);
		server.person = person;
		await exportButton(page).click();
		await expect(page.getByText(expected)).toBeVisible();
		await expect(panel(page)).toHaveCount(0);
	});
}

test('Export says a second equal failure again', async ({ page, server }) => {
	server.audit.exportAnswer = answers.networkError;
	await openPanel(page);
	await exportButton(page).click();
	const alert = panel(page).getByRole('alert');
	await expect(alert).toBeVisible();
	const announced = await alert.elementHandle();
	await page.keyboard.press('Enter');
	// A screen reader says an alert again only when it is a new element.
	await expect.poll(() => announced?.evaluate((element) => element.isConnected)).toBe(false);
	await expect(alert).toBeVisible();
	expect(server.audit.exportAsked).toHaveLength(2);
});

test('entries without one field are not from Fixes', async ({ page, server }) => {
	const without = (whole: Record<string, unknown>, field: string) =>
		Object.fromEntries(Object.entries(whole).filter(([name]) => name !== field));
	const { person, ...entry } = auditEntries.given;
	const whole = { audit_entries: [auditEntries.given], people: [person], next_cursor: null };
	const pages = [
		...Object.keys(whole).map((field) => without(whole, field)),
		...Object.keys(auditEntries.given).map((field) => ({
			...whole,
			audit_entries: [without(auditEntries.given, field)]
		})),
		...Object.keys(person).map((field) => ({ ...whole, people: [without(person, field)] })),
		{ ...whole, audit_entries: [{ ...entry, person, action: 'role_lost' }] },
		{ ...whole, audit_entries: [{ ...entry, person, created_at: 'yesterday' }] }
	];
	for (const json of pages) {
		server.audit.listAnswer = (route) => route.fulfill({ json });
		await page.goto(PATH);
		await expect(panel(page).getByRole('alert'), JSON.stringify(json)).toBeVisible();
		await expect(entryRows(page)).toHaveCount(0);
	}
});
