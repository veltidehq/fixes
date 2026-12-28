// Browser tests: Save in the panel Model, and a key that belongs to another address.
import type { Page } from '@playwright/test';
import { answers, expect, held, people, test } from './built-interface';
import {
	ADDRESS,
	KEY,
	KEY_NEEDED,
	MODEL,
	NOT_PERMITTED,
	NOT_READABLE,
	NOT_SAVED,
	OTHER_ADDRESS,
	SAVED,
	address,
	alert,
	expectNowhere,
	expectSeen,
	expectValues,
	fill,
	key,
	keyOfOtherAddress,
	keySavedOn,
	modelName,
	news,
	oneTurn,
	openPanel,
	panel,
	read,
	save,
	saveOf,
	savedByMarta,
	savedOn,
	status,
	testButton,
	testOf
} from './model-panel';

const values = { address: ADDRESS, model: MODEL, key: KEY };
const BY_MARTA = savedOn('23 Dec 2026, 09:12', 'Marta');
/** The time of a save in the fake server, and the Admin of each test. */
const BY_ADA = savedOn('24 Dec 2026, 10:30', people.admin.name);
const notice = (page: Page) => panel(page).getByText(keyOfOtherAddress(ADDRESS), { exact: true });

test('the first Save sends the three values, says Saved., empties the Key field and keeps the focus', async ({
	page,
	server
}) => {
	await openPanel(page);
	// Fixes has no key yet, so the browser asks for one before it sends anything.
	await expect(key(page)).toHaveAttribute('required');
	await fill(page, values);
	await expect(key(page)).toHaveValue(KEY);
	// The key is in the field and in no other place, also before Save.
	expect(await page.content()).not.toContain(KEY);
	await save(page).click();
	await expectSeen(news(page, SAVED));
	await expect(status(page, SAVED)).toHaveText(SAVED);
	await expect(save(page)).toBeFocused();
	await expect(save(page)).toHaveText('Save');
	await expect(key(page)).toHaveValue('');
	await expect(address(page)).toHaveValue(ADDRESS);
	await expect(modelName(page)).toHaveValue(MODEL);
	// Who saved the key and when comes from the answer to the save.
	await expectSeen(panel(page).getByText(BY_ADA, { exact: true }));
	await expect(key(page)).not.toHaveAttribute('required');
	await expectNowhere(page, KEY);
	await expect(alert(page)).toHaveCount(0);
	// It is beside the buttons: no toast and no dialog.
	await expect(status(page, SAVED)).not.toHaveCSS('position', 'fixed');
	await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
	await oneTurn(page);
	expect(server.model.asked).toEqual([read, saveOf(values)]);
});

test('Save with an empty Key field sends no key, and the saved key keeps its person and time', async ({
	page,
	server
}) => {
	server.model.connection = savedByMarta;
	await openPanel(page);
	await expectSeen(panel(page).getByText(BY_MARTA, { exact: true }));
	await modelName(page).fill('team-model-low');
	await save(page).click();
	await expectSeen(news(page, SAVED));
	await expect(save(page)).toBeFocused();
	await expect(modelName(page)).toHaveValue('team-model-low');
	await expect(key(page)).toHaveValue('');
	await expectSeen(panel(page).getByText(BY_MARTA, { exact: true }));
	await expect(keySavedOn(page)).toHaveCount(1);
	// Not an empty text for the key: the real server refuses that.
	expect(server.model.asked).toEqual([read, saveOf({ address: ADDRESS, model: 'team-model-low' })]);
});

test('a new key for the same address changes who saved it and when', async ({ page, server }) => {
	server.model.connection = savedByMarta;
	await openPanel(page);
	await key(page).fill(KEY);
	await save(page).click();
	await expectSeen(news(page, SAVED));
	await expectSeen(panel(page).getByText(BY_ADA, { exact: true }));
	await expect(keySavedOn(page)).toHaveCount(1);
	await expect(key(page)).toHaveValue('');
	await expectNowhere(page, KEY);
	expect(server.model.asked).toEqual([read, saveOf(values)]);
});

for (const { name, answer, words } of [
	{ name: 'values that Fixes cannot read', answer: answers.invalidRequest, words: NOT_READABLE },
	{ name: 'a refused address', answer: answers.addressNotPermitted, words: NOT_PERMITTED },
	{ name: 'a missing key', answer: answers.keyNeeded, words: KEY_NEEDED },
	{ name: 'a database that does not answer', answer: answers.databaseDown, words: NOT_SAVED },
	{ name: 'no connection to Fixes', answer: answers.networkError, words: NOT_SAVED },
	{ name: 'a page of a proxy', answer: answers.proxyPage, words: NOT_SAVED }
]) {
	test(`${name} at Save shows an alert beside the buttons, and each value stays`, async ({
		page,
		server
	}) => {
		await openPanel(page);
		await fill(page, values);
		server.model.saveAnswer = answer;
		await save(page).click();
		await expect(alert(page)).toHaveText(words);
		await expectSeen(alert(page));
		await expect(alert(page)).not.toHaveCSS('position', 'fixed');
		await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
		await expect(save(page)).toBeFocused();
		await expect(save(page)).toHaveText('Save');
		await expectValues(page, values);
		await expect(news(page, SAVED)).toHaveCount(0);
		await expect(keySavedOn(page)).toHaveCount(0);

		// Save tries again with the same values.
		server.model.saveAnswer = undefined;
		await save(page).click();
		await expectSeen(news(page, SAVED));
		await expect(alert(page)).toHaveCount(0);
		await expect(key(page)).toHaveValue('');
		expect(server.model.asked).toEqual([read, saveOf(values), saveOf(values)]);
	});
}

test('the address that the fake server refuses by its own rule gets the alert about the address', async ({
	page,
	server
}) => {
	await openPanel(page);
	// `http` is only for this machine.
	const refused = { ...values, address: 'http://models.example/v1' };
	await fill(page, refused);
	await save(page).click();
	await expect(alert(page)).toHaveText(NOT_PERMITTED);
	await expectValues(page, refused);
	expect(server.model.asked).toEqual([read, saveOf(refused)]);
	expect(server.model.connection).toBeNull();
});

test('a save that fails after a good one takes Saved. away', async ({ page, server }) => {
	server.model.connection = savedByMarta;
	await openPanel(page);
	await save(page).click();
	await expectSeen(news(page, SAVED));
	server.model.saveAnswer = answers.databaseDown;
	await save(page).click();
	await expect(alert(page)).toHaveText(NOT_SAVED);
	await expect(news(page, SAVED)).toHaveCount(0);
});

test('a save that is on its way is sent one time', async ({ page, server }) => {
	const answer = held((route) => server.model.sendSettings(route));
	await openPanel(page);
	await fill(page, values);
	server.model.saveAnswer = answer.answer;
	await save(page).click();
	await expect.poll(() => server.model.asked).toHaveLength(2);
	await expect(save(page)).toHaveText('Saving…');
	await expect(save(page)).toHaveAttribute('aria-disabled', 'true');
	await expect(save(page)).toBeFocused();
	await page.keyboard.press('Enter');
	await oneTurn(page);
	await expect(news(page, SAVED)).toHaveCount(0);
	// The values stay until Fixes confirms them.
	await expect(key(page)).toHaveValue(KEY);
	server.model.connection = { ...savedByMarta, key_saved_by: people.admin.name };
	answer.release();
	await expectSeen(news(page, SAVED));
	await expect(save(page)).toHaveText('Save');
	await expect(save(page)).not.toHaveAttribute('aria-disabled', 'true');
	await expect(save(page)).toBeFocused();
	await expect(key(page)).toHaveValue('');
	expect(server.model.asked).toEqual([read, saveOf(values)]);
});

test('Save says a second equal failure again', async ({ page, server }) => {
	server.model.saveAnswer = answers.networkError;
	await openPanel(page);
	await fill(page, values);
	await save(page).click();
	await expect(alert(page)).toBeVisible();
	const announced = await alert(page).elementHandle();
	await expect(save(page)).toBeFocused();
	await page.keyboard.press('Enter');
	// A screen reader says an alert again only when it is a new element.
	await expect.poll(() => announced?.evaluate((element) => element.isConnected)).toBe(false);
	await expect(alert(page)).toHaveText(NOT_SAVED);
	expect(server.model.asked).toHaveLength(3);
});

test('a new address in the field: the saved key belongs to the other address, and Key is required', async ({
	page,
	server
}) => {
	server.model.connection = savedByMarta;
	await openPanel(page);
	await expect(notice(page)).toHaveCount(0);
	await expect(key(page)).not.toHaveAttribute('required');

	// Only the path is different: the saved key is not for this address.
	await address(page).fill(OTHER_ADDRESS);
	await expectSeen(notice(page));
	await expect(key(page)).toHaveAttribute('required');
	// The browser asks for the key, and the page sends nothing.
	for (const button of [save(page), testButton(page)]) {
		await button.click();
		await oneTurn(page);
		await expect(key(page)).toBeFocused();
	}
	await expect(alert(page)).toHaveCount(0);
	expect(server.model.asked).toEqual([read]);

	// The saved address again: the saved key is good.
	await address(page).fill(ADDRESS);
	await expect(notice(page)).toHaveCount(0);
	await expect(key(page)).not.toHaveAttribute('required');

	await address(page).fill(OTHER_ADDRESS);
	await key(page).fill(KEY);
	await expectSeen(notice(page));
	await save(page).click();
	await expectSeen(news(page, SAVED));
	await expect(notice(page)).toHaveCount(0);
	await expect(address(page)).toHaveValue(OTHER_ADDRESS);
	await expect(key(page)).toHaveValue('');
	await expect(key(page)).not.toHaveAttribute('required');
	const changed = { address: OTHER_ADDRESS, model: MODEL, key: KEY };
	expect(server.model.asked).toEqual([read, saveOf(changed)]);
});

for (const { step, button, question } of [
	{ step: 'Save', button: save, question: saveOf },
	{ step: 'Test', button: testButton, question: testOf }
]) {
	test(`the server decides again: ${step} without a key for an address that changed in Fixes gets an alert`, async ({
		page,
		server
	}) => {
		server.model.connection = savedByMarta;
		await openPanel(page);
		// Another Admin saved a new address after this page got the settings.
		server.model.connection = { ...savedByMarta, address: OTHER_ADDRESS };
		await button(page).click();
		await expect(alert(page)).toHaveText(KEY_NEEDED);
		await expectSeen(alert(page));
		await expect(button(page)).toBeFocused();
		await expect(address(page)).toHaveValue(ADDRESS);
		await expect(news(page, SAVED)).toHaveCount(0);
		expect(server.model.asked).toEqual([read, question({ address: ADDRESS, model: MODEL })]);
		// The page no longer says that an empty field keeps the key.
		await expect(keySavedOn(page)).toHaveCount(0);
		await expect(key(page)).toHaveAttribute('required');
	});
}

test('an address that Fixes saved without the / at its end is not a new address', async ({
	page,
	server
}) => {
	await openPanel(page);
	await fill(page, { ...values, address: `${ADDRESS}/` });
	await save(page).click();
	await expectSeen(news(page, SAVED));
	expect(server.model.connection?.address).toBe(ADDRESS);
	// The key is saved for this address, so the page does not ask for it again.
	await expect(notice(page)).toHaveCount(0);
	await expect(key(page)).not.toHaveAttribute('required');
	await save(page).click();
	await expect.poll(() => server.model.asked).toHaveLength(3);
	await expect(alert(page)).toHaveCount(0);
	expect(server.model.asked[2]?.body).not.toHaveProperty('key');
});
