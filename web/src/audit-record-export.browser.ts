// Browser tests: the export of the audit record.
import type { Download, Page } from '@playwright/test';
import {
	GIVEN,
	PATH,
	TAKEN,
	action,
	alert,
	asked,
	changedBy,
	entriesTitle,
	entryRows,
	expectSeen,
	exportButton,
	from,
	oneTurn,
	openPanel,
	panel,
	ready,
	show,
	to
} from './audit-record-panel';
import { auditEntries, fileOf, parties } from './built-audit-record';
import { answers, expect, held, test } from './built-interface';

const FILE_NAME = 'fixes-audit-record.csv';
const NO_FILE = 'Fixes did not make the file. Try again.';
const TOO_MANY = 'More than 50,000 entries match. Choose a shorter time.';
const { ada } = parties;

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

test.describe('in a time zone that is not UTC', () => {
	test.use({ timezoneId: 'Europe/Berlin' });

	test('Export first shows the filter of the fields, then saves the file with the same filter', async ({
		page,
		server
	}) => {
		const file = held(server.audit.sendFile);
		server.audit.exportAnswer = file.answer;
		await openPanel(page);
		// A screen reader says a text only when its status was on the page before.
		const status = panel(page).locator('form').getByRole('status');
		await expect(status).toHaveText('');
		// The fields change without Show.
		await changedBy(page).selectOption(ada.id);
		await action(page, GIVEN).check();
		await action(page, TAKEN).check();
		await from(page).fill('2026-12-01');
		await to(page).fill('2026-12-23');
		await exportButton(page).click();
		await expect(exportButton(page)).toHaveText(/Exporting…/);
		await expect(exportButton(page)).toHaveAttribute('aria-disabled', 'true');
		// The grey of a button below the mouse. Lime is for the one main action of a page.
		await expect(exportButton(page)).toHaveCSS('background-color', 'rgb(227, 230, 225)');
		await expect(exportButton(page)).toBeFocused();
		// The person sees the entries that the file gets.
		await expect(entryRows(page)).toHaveCount(1);
		const filter = {
			person_id: ada.id,
			action: ['role_given', 'role_taken'],
			from: '2026-11-30T23:00:00.000Z',
			until: '2026-12-23T23:00:00.000Z'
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
		await expectSeen(ready(page));
		// It is beside the button, and no toast.
		await expect(ready(page)).not.toHaveCSS('position', 'fixed');
		await expect(exportButton(page)).not.toHaveText(/Exporting/);
		await expect(exportButton(page)).toBeFocused();
		await expect(alert(page)).toHaveCount(0);
		await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
		expect(server.audit.listAsked).toHaveLength(2);
	});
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
	await expectSeen(alert(page));
	// It is beside the button, and no toast.
	await expect(alert(page)).not.toHaveCSS('position', 'fixed');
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
	{ name: 'a refusal that is not of Fixes', answer: answers.badGateway }
]) {
	test(`${name} to an export saves no file`, async ({ page, server }) => {
		const files = savedFiles(page);
		server.audit.exportAnswer = answer;
		await openPanel(page);
		await exportButton(page).click();
		await expect(alert(page)).toHaveText(NO_FILE);
		await expect(exportButton(page)).toBeFocused();
		await expect(ready(page)).toHaveCount(0);
		await oneTurn(page);
		expect(files).toEqual([]);
		expect(server.audit.exportAsked).toEqual([{}]);
	});
}

test('no answer in 15 s to an export saves no file', async ({ page, server }) => {
	await page.clock.install({ time: new Date('2026-12-24T10:00:00Z') });
	const files = savedFiles(page);
	server.audit.exportAnswer = answers.silence;
	await openPanel(page);
	await exportButton(page).click();
	await expect.poll(() => server.audit.exportAsked).toEqual([{}]);
	// The clock goes on by itself too. So these checks at 11 s have 4 s, as the tests of the model limits have.
	await page.clock.fastForward(11_000);
	await expect(exportButton(page)).toHaveText(/Exporting…/);
	await expect(alert(page)).toHaveCount(0);
	await page.clock.fastForward(4000);
	await expect(alert(page)).toHaveText(NO_FILE, { timeout: 2000 });
	await expect(exportButton(page)).toBeFocused();
	await expect(ready(page)).toHaveCount(0);
	expect(files).toEqual([]);
});

test('The file is ready. goes away with the next step: Show, a second export, a link and Back', async ({
	page,
	server
}) => {
	await openPanel(page);
	const exportAFile = async () => {
		const saved = page.waitForEvent('download');
		await exportButton(page).click();
		await saved;
		await expect(ready(page)).toBeVisible();
	};
	await exportAFile();
	// The same filter, so the address stays.
	await show(page).click();
	await expect(entriesTitle(page)).toBeFocused();
	await expect(ready(page)).toHaveCount(0);

	await exportAFile();
	const file = held(server.audit.sendFile);
	server.audit.exportAnswer = file.answer;
	await exportButton(page).click();
	await expect(exportButton(page)).toHaveText(/Exporting…/);
	await expect(ready(page)).toHaveCount(0);
	const saved = page.waitForEvent('download');
	file.release();
	await saved;
	await expect(ready(page)).toBeVisible();
	server.audit.exportAnswer = undefined;

	// A link and Back stay in this panel, so the page does not make the sentence new.
	await page.goto(`${PATH}?from=2027-01-01`);
	await exportAFile();
	await panel(page).getByRole('link', { name: 'Clear filter' }).click();
	await expect(entryRows(page)).toHaveCount(3);
	await expect(ready(page)).toHaveCount(0);
	await exportAFile();
	await page.goBack();
	await expect(entryRows(page)).toHaveCount(0);
	await expect(ready(page)).toHaveCount(0);
});

test('a file that needs more time than the 5 s of each other answer is saved', async ({
	page,
	server
}) => {
	test.slow();
	// A slow server, not a wait of the test: the real one can need 12 s, and the page waits 15 s.
	server.audit.exportAnswer = async (route) => {
		await new Promise((resolve) => setTimeout(resolve, 13_000));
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

for (const { name, matching, words } of [
	{ name: 'that failed', matching: 50_001, words: TOO_MANY },
	{ name: 'that is ready', matching: undefined, words: 'The file is ready.' }
]) {
	test(`an export ${name} after the filter changed says nothing beside the new filter`, async ({
		page,
		server
	}) => {
		const files = savedFiles(page);
		const file = held(server.audit.sendFile);
		server.audit.exportAnswer = file.answer;
		server.audit.matchingForExport = matching;
		await openPanel(page);
		await exportButton(page).click();
		await expect.poll(() => server.audit.exportAsked).toEqual([{}]);
		await action(page, TAKEN).check();
		await show(page).click();
		await expect(entryRows(page)).toHaveCount(1);
		file.release();
		await expect(exportButton(page)).toHaveText('Export');
		await oneTurn(page);
		await expect(alert(page)).toHaveCount(0);
		await expect(ready(page)).toHaveCount(0);
		// The person asked for the file, so the browser saves it all the same.
		await expect.poll(() => files.length).toBe(matching ? 0 : 1);

		// The same export without a change of the filter says the words, so the change was the cause.
		await exportButton(page).click();
		await expect(panel(page).getByText(words)).toBeVisible();
	});
}
