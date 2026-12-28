// Browser tests: the filter fields of the audit record.
import {
	NOT_READABLE,
	PATH,
	TAKEN,
	action,
	alert,
	changedBy,
	entriesTitle,
	entryRows,
	exportButton,
	from,
	nextPage,
	oneTurn,
	openPanel,
	panel,
	ready,
	show,
	to
} from './audit-record-panel';
import { auditEntries, manyEntries } from './built-audit-record';
import { answers, expect, held, people, test } from './built-interface';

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

test('a link to a part of this page keeps the fields that are not shown yet', async ({
	page,
	server
}) => {
	await openPanel(page);
	await from(page).fill('2026-12-01');
	await action(page, TAKEN).check();
	await page.getByRole('link', { name: 'Skip to the content' }).focus();
	await page.keyboard.press('Enter');
	await expect(page).toHaveURL(`${PATH}#main`);
	await expect(from(page)).toHaveValue('2026-12-01');
	await expect(action(page, TAKEN)).toBeChecked();
	expect(server.audit.listAsked).toEqual([{}]);
});

test.describe('on a screen with two device pixels for each pixel', () => {
	// A border of 1.5px is 1px on other screens, so only here a wider border moves the next field.
	test.use({ deviceScaleFactor: 2 });

	// The colours of DESIGN.md, because a field needs a contrast of 3 to 1 in each theme.
	for (const { theme, usual, focused } of [
		{ theme: 'light', usual: 'rgb(115, 125, 119)', focused: 'rgb(31, 59, 51)' },
		{ theme: 'dark', usual: 'rgb(116, 128, 121)', focused: 'rgb(200, 241, 105)' }
	])
		test(`a field with the focus has a border of 1.5px in the colour of the focus ring, and keeps its size: ${theme}`, async ({
			page
		}) => {
			await page.addInitScript((value) => localStorage.setItem('fixes-theme', value), theme);
			await openPanel(page);
			for (const field of [changedBy(page), from(page), to(page)]) {
				const look = () =>
					field.evaluate((element) => {
						const { borderTopColor, borderTopWidth, boxShadow, outlineColor } =
							getComputedStyle(element);
						const { x, width, height } = element.getBoundingClientRect();
						return {
							border: `${borderTopWidth} ${borderTopColor}`,
							boxShadow,
							outlineColor,
							x,
							width,
							height
						};
					});
				const before = await look();
				expect(before.border).toBe(`1px ${usual}`);
				await field.focus();
				const border = async () => (await look()).border;
				await expect.poll(border).toBe(`1px ${focused}`);
				const { boxShadow, outlineColor, x, width, height } = await look();
				expect(outlineColor).toBe(focused);
				expect(boxShadow.endsWith(`${focused} 0px 0px 0px 0.5px inset`), boxShadow).toBe(true);
				expect({ x, width, height }).toEqual({
					x: before.x,
					width: before.width,
					height: before.height
				});
			}
		});
});

for (const query of ['from=yesterday', 'to=2026-02-30', 'person=ada', 'action=role_lost']) {
	test(`Fixes gets a value of the address that nobody can read, and refuses it: ${query}`, async ({
		page,
		server
	}) => {
		await page.goto(`${PATH}?${query}`);
		await expect(alert(page)).toHaveText(NOT_READABLE);
		await expect(entryRows(page)).toHaveCount(0);
		// Show does not lose the value, because the list would then have too many entries.
		await show(page).click();
		await expect.poll(() => server.audit.listAsked).toHaveLength(2);
		await expect(alert(page)).toHaveText(NOT_READABLE);
		const [first, second] = server.audit.listAsked;
		expect(Object.values(first ?? {})).toEqual([query.split('=')[1]]);
		expect(second).toEqual(first);
		// Another try cannot help, so Export does not ask for one.
		await exportButton(page).click();
		await expect(alert(page)).toHaveText([NOT_READABLE, NOT_READABLE]);
		// The alert of the export goes away with Show, also when the address stays, and with a link.
		const ofExport = panel(page).locator('form').getByRole('alert');
		await expect(ofExport).toHaveCount(1);
		await show(page).click();
		await expect(ofExport).toHaveCount(0);
		await exportButton(page).click();
		await expect(alert(page)).toHaveText([NOT_READABLE, NOT_READABLE]);
		await panel(page).getByRole('link', { name: 'Clear filter' }).click();
		await expect(entryRows(page)).toHaveCount(3);
		await expect(alert(page)).toHaveCount(0);
		await expect(entriesTitle(page)).toBeFocused();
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
	await action(page, TAKEN).check();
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
	await expect(ready(page)).toBeVisible();
	await show(page).click();
	await expect(entryRows(page)).toHaveCount(25);
	// The sentence was about the export before this Show.
	await expect(ready(page)).toHaveCount(0);
	await expect(page).toHaveURL(PATH);
});

test('a person who leaves the panel gets no file and starts no question for entries', async ({
	page,
	server
}) => {
	const downloads: unknown[] = [];
	page.on('download', (file) => downloads.push(file));
	await openPanel(page);
	await action(page, TAKEN).check();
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
	{
		name: 'role',
		person: people.withoutRole,
		expected: 'This page does not exist, or you have no access to its Project. Ask a Maintainer.'
	},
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
	await expect(alert(page)).toBeVisible();
	const announced = await alert(page).elementHandle();
	await page.keyboard.press('Enter');
	// A screen reader says an alert again only when it is a new element.
	await expect.poll(() => announced?.evaluate((element) => element.isConnected)).toBe(false);
	await expect(alert(page)).toBeVisible();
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
		{ ...whole, audit_entries: [{ ...entry, person, action: 7 }] },
		{ ...whole, audit_entries: [{ ...entry, person, created_at: 'yesterday' }] }
	];
	for (const json of pages) {
		server.audit.listAnswer = (route) => route.fulfill({ json });
		await page.goto(PATH);
		await expect(alert(page), JSON.stringify(json)).toBeVisible();
		await expect(entryRows(page)).toHaveCount(0);
	}
});
