import type { Download, Page } from '@playwright/test';
import { type Question, auditEntries, fileOf, parties } from './built-audit-record';
import { answers, expect, held, test } from './built-interface';

const PATH = '/settings/audit-record';
const FILE_NAME = 'fixes-audit-record.csv';
const FILE_READY = 'The file is ready.';
const NO_FILE = 'Fixes did not make the file. Try again.';
const TOO_MANY = 'More than 50,000 entries match. Choose a shorter time.';
const GIVEN = 'Role Admin given';
const TAKEN = 'Role Admin taken';
const { ada } = parties;

const panel = (page: Page) => page.locator('section[aria-labelledby=detail-title]');
/** The entries, which are list items or table rows. */
const entryRows = (page: Page) =>
	panel(page)
		.getByRole('listitem')
		.or(panel(page).getByRole('row'))
		.filter({ hasText: /Lovelace|Hopper|Lamarr/ });
const changedBy = (page: Page) => panel(page).getByRole('combobox', { name: 'Changed by' });
const action = (page: Page, name: string) =>
	panel(page).getByRole('group', { name: 'Action' }).getByRole('checkbox', { name });
const to = (page: Page) => panel(page).getByLabel('To', { exact: true });
/** Also while the export runs, when the button says so. */
const exportButton = (page: Page) => panel(page).getByRole('button', { name: /^Export/ });
const alert = (page: Page) => panel(page).getByRole('alert');
const ready = (page: Page) => panel(page).getByRole('status').filter({ hasText: FILE_READY });

/** A question as a test compares it: the actions in any order, and the times as moments. */
const asked = ({ action, from, until, ...others }: Question) => ({
	...others,
	...(action === undefined ? {} : { action: action.split(',').sort() }),
	...(from === undefined ? {} : { from: new Date(from).toISOString() }),
	...(until === undefined ? {} : { until: new Date(until).toISOString() })
});

const oneTurn = (page: Page) =>
	page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 50)));

async function openPanel(page: Page) {
	await page.goto(PATH);
	await expect(entryRows(page)).toHaveCount(3);
}

/** Each file that the browser saved for the page. */
function savedFiles(page: Page): Download[] {
	const files: Download[] = [];
	page.on('download', (file) => files.push(file));
	return files;
}

/** The bytes of a saved file as text, with the byte order mark, which `ignoreBOM` keeps. */
async function textOf(file: Download): Promise<string> {
	const decoder = new TextDecoder('utf-8', { ignoreBOM: true, fatal: true });
	const chunks: AsyncIterable<Uint8Array> = await file.createReadStream();
	let text = '';
	for await (const chunk of chunks) text += decoder.decode(chunk, { stream: true });
	return text + decoder.decode();
}

test('Export first shows the filter of the fields, then saves the file with the same filter', async ({
	page,
	server
}) => {
	const file = held(server.audit.sendFile);
	server.audit.exportAnswer = file.answer;
	await openPanel(page);
	// The fields change without Show.
	await changedBy(page).selectOption(ada.id);
	await action(page, GIVEN).check();
	await to(page).fill('2026-12-23');
	await exportButton(page).click();
	await expect(exportButton(page)).toHaveText(/Exporting…/);
	await expect(exportButton(page)).toBeFocused();
	// The person sees the entries that the file gets.
	await expect(entryRows(page)).toHaveCount(1);
	const filter = {
		person_id: ada.id,
		action: ['role_given'],
		until: '2026-12-24T00:00:00.000Z'
	};
	expect(server.audit.listAsked.map(asked)).toEqual([{}, filter]);
	expect(new URL(page.url()).search).not.toBe('');
	await expect.poll(() => server.audit.exportAsked.map(asked)).toEqual([filter]);
	// A second try while the first one runs does nothing.
	await page.keyboard.press('Enter');
	await oneTurn(page);
	expect(server.audit.exportAsked).toHaveLength(1);
	await expect(ready(page)).toHaveCount(0);

	const saved = page.waitForEvent('download');
	file.release();
	const download = await saved;
	expect(download.suggestedFilename()).toBe(FILE_NAME);
	const sent = fileOf([auditEntries.given]);
	expect(server.audit.filesSent).toEqual([sent]);
	// Each byte, also the byte order mark, which a read of the answer as text removes.
	expect(await textOf(download)).toBe(sent);
	await expect(ready(page)).toBeVisible();
	await expect(exportButton(page)).not.toHaveText(/Exporting/);
	await expect(exportButton(page)).toBeFocused();
	await expect(alert(page)).toHaveCount(0);
	await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
	expect(server.audit.listAsked).toHaveLength(2);
});

test('an export that fails shows an alert beside the button, keeps the fields, and Export tries again', async ({
	page,
	server
}) => {
	const files = savedFiles(page);
	await openPanel(page);
	await action(page, TAKEN).check();
	server.audit.exportAnswer = answers.networkError;
	await exportButton(page).click();
	await expect(alert(page)).toHaveText(NO_FILE);
	await expect(exportButton(page)).toBeFocused();
	await expect(exportButton(page)).not.toHaveText(/Exporting/);
	await expect(action(page, TAKEN)).toBeChecked();
	await expect(entryRows(page)).toHaveCount(1);
	await expect(ready(page)).toHaveCount(0);

	// More than 50,000 entries match: Fixes makes no file, and never a part of one.
	server.audit.exportAnswer = undefined;
	server.audit.matchingForExport = 50_001;
	await exportButton(page).click();
	await expect(alert(page)).toHaveText(TOO_MANY);
	await expect(action(page, TAKEN)).toBeChecked();
	await oneTurn(page);
	expect(files).toEqual([]);

	server.audit.matchingForExport = 50_000;
	const saved = page.waitForEvent('download');
	await exportButton(page).click();
	expect(await textOf(await saved)).toBe(fileOf([auditEntries.taken]));
	await expect(ready(page)).toBeVisible();
	await expect(alert(page)).toHaveCount(0);
	const filter = { action: ['role_taken'] };
	expect(server.audit.exportAsked.map(asked)).toEqual([filter, filter, filter]);
	expect(files).toHaveLength(1);
});

for (const { name, answer } of [
	{ name: 'a page of a proxy', answer: answers.proxyPage },
	{ name: 'an answer of another program', answer: answers.otherProgram },
	{ name: 'a refusal that is not of Fixes', answer: answers.badGateway },
	{ name: 'no answer in 15 s', answer: answers.silence }
]) {
	test(`${name} to an export saves no file`, async ({ page, server }) => {
		// The page waits 15 s for a file, which is half of the usual time of a test.
		test.slow();
		const files = savedFiles(page);
		server.audit.exportAnswer = answer;
		await openPanel(page);
		await exportButton(page).click();
		await expect(alert(page)).toHaveText(NO_FILE, { timeout: 25_000 });
		await expect(exportButton(page)).toBeFocused();
		await expect(ready(page)).toHaveCount(0);
		await oneTurn(page);
		expect(files).toEqual([]);
		expect(server.audit.exportAsked).toEqual([{}]);
	});
}

test('a file that needs more time than the 5 s of each other answer is saved', async ({
	page,
	server
}) => {
	test.slow();
	// A slow server, not a wait of the test: the file comes after 7 s.
	server.audit.exportAnswer = async (route) => {
		await new Promise((resolve) => setTimeout(resolve, 7000));
		await server.audit.sendFile(route);
	};
	await openPanel(page);
	const saved = page.waitForEvent('download');
	await exportButton(page).click();
	expect(await textOf(await saved)).toBe(fileOf(Object.values(auditEntries).reverse()));
	await expect(ready(page)).toBeVisible();
	await expect(alert(page)).toHaveCount(0);
});

test('a file of an earlier filter is not announced when the filter changed and the export failed', async ({
	page,
	server
}) => {
	await openPanel(page);
	const saved = page.waitForEvent('download');
	await exportButton(page).click();
	expect(await textOf(await saved)).toBe(fileOf(Object.values(auditEntries).reverse()));
	await expect(ready(page)).toBeVisible();
	server.audit.exportAnswer = answers.databaseDown;
	await action(page, GIVEN).check();
	await exportButton(page).click();
	await expect(alert(page)).toHaveText(NO_FILE);
	await expect(ready(page)).toHaveCount(0);
});
