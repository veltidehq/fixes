// Browser tests: the fields of the panel Model while an answer is on its way, and values that the browser refuses.
import { answers, expect, held, test } from './built-interface';
import {
	ADDRESS,
	KEY,
	MODEL,
	NOT_SAVED,
	NO_SETTINGS,
	PASSED,
	PATH,
	RUNNING,
	SAVED,
	address,
	alert,
	expectSeen,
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
	testButton,
	testOf
} from './model-panel';

const values = { address: ADDRESS, model: MODEL, key: KEY };

test('a change of a field while the test runs ends the band, and the late result is not shown', async ({
	page,
	server
}) => {
	const old = held((route) => route.fulfill({ json: { reason: 'not_found', status: 404 } }));
	server.model.testAnswer = old.answer;
	await openPanel(page);
	await fill(page, values);
	await testButton(page).click();
	await expectSeen(news(page, RUNNING));
	await modelName(page).fill('team-model-low');
	await expect(news(page, RUNNING)).toHaveCount(0);
	await expect(testButton(page)).toHaveText('Test');
	const answered = page.waitForResponse('**/api/v1/model-tests');
	old.release();
	await (await answered).finished();
	await oneTurn(page);
	// The answer is about the earlier values, also when nobody starts a new test.
	await expect(alert(page)).toHaveCount(0);
	await expect(news(page, PASSED)).toHaveCount(0);

	server.model.testAnswer = undefined;
	await testButton(page).click();
	await expectSeen(news(page, PASSED));
	await expect(alert(page)).toHaveCount(0);
	const second = testOf({ ...values, model: 'team-model-low' });
	expect(server.model.asked).toEqual([read, testOf(values), second]);
});

test('a save while the test runs keeps the band, and each of the two has its result', async ({
	page,
	server
}) => {
	const result = held((route) => route.fulfill({ json: { reason: 'not_found', status: 404 } }));
	server.model.testAnswer = result.answer;
	await openPanel(page);
	await fill(page, values);
	await testButton(page).click();
	await expectSeen(news(page, RUNNING));
	await save(page).click();
	await expectSeen(news(page, SAVED));
	await expectSeen(news(page, RUNNING));
	// The first test still runs, so there is no second one.
	await testButton(page).click({ force: true });
	await oneTurn(page);
	expect(server.model.asked).toEqual([read, testOf(values), saveOf(values)]);
	result.release();
	await expect(alert(page)).toContainText('HTTP status 404.');
	await expectSeen(news(page, SAVED));
	await expect(news(page, RUNNING)).toHaveCount(0);
});

test('a save takes the result of an earlier test away', async ({ page }) => {
	await openPanel(page);
	await fill(page, values);
	await testButton(page).click();
	await expectSeen(news(page, PASSED));
	await save(page).click();
	await expectSeen(news(page, SAVED));
	await expect(news(page, PASSED)).toHaveCount(0);
});

test('a save that ends after a test failed keeps the alert of the test', async ({
	page,
	server
}) => {
	const saved = held((route) => server.model.sendSettings(route));
	server.model.saveAnswer = saved.answer;
	server.model.testResult = { reason: 'not_found', status: 404 };
	await openPanel(page);
	await fill(page, values);
	await save(page).click();
	await expect.poll(() => server.model.asked).toHaveLength(2);
	await testButton(page).click();
	await expect(alert(page)).toContainText('HTTP status 404.');
	server.model.connection = savedByMarta;
	saved.release();
	await expectSeen(news(page, SAVED));
	await expect(alert(page)).toContainText('HTTP status 404.');
});

test('a test that passes does not hide that the save failed', async ({ page, server }) => {
	const result = held(server.model.sendTest);
	server.model.testAnswer = result.answer;
	server.model.saveAnswer = answers.databaseDown;
	await openPanel(page);
	await fill(page, values);
	await testButton(page).click();
	await expectSeen(news(page, RUNNING));
	await save(page).click();
	await expect(alert(page)).toHaveText(NOT_SAVED);
	result.release();
	await expectSeen(news(page, PASSED));
	await expect(alert(page)).toHaveText(NOT_SAVED);
});

test('a test that starts after the save failed does not hide that either', async ({
	page,
	server
}) => {
	server.model.saveAnswer = answers.databaseDown;
	await openPanel(page);
	await fill(page, values);
	await save(page).click();
	await expect(alert(page)).toHaveText(NOT_SAVED);
	await testButton(page).click();
	await expectSeen(news(page, PASSED));
	await expect(alert(page)).toHaveText(NOT_SAVED);
});

test('an address with only other spaces or / at its end than the saved one keeps the saved key', async ({
	page,
	server
}) => {
	server.model.connection = savedByMarta;
	await openPanel(page);
	const entered = ` ${ADDRESS}// `;
	await address(page).fill(entered);
	await expect(keySavedOn(page)).toHaveCount(1);
	await expect(panel(page).getByText(keyOfOtherAddress(ADDRESS))).toHaveCount(0);
	await expect(key(page)).not.toHaveAttribute('required');
	await save(page).click();
	await expectSeen(news(page, SAVED));
	expect(server.model.asked).toEqual([read, saveOf({ address: entered, model: MODEL })]);
	// An empty address is no other address, so the page names no other one.
	await address(page).fill('');
	await expect(panel(page).getByText(keyOfOtherAddress(ADDRESS))).toHaveCount(0);
});

test('a field that changes while the save is on its way keeps its new value', async ({
	page,
	server
}) => {
	const answer = held((route) => server.model.sendSettings(route));
	server.model.saveAnswer = answer.answer;
	await openPanel(page);
	await fill(page, { ...values, address: ` ${ADDRESS}/ ` });
	await save(page).click();
	await expect.poll(() => server.model.asked).toHaveLength(2);
	await key(page).fill('sk-a-newer-key');
	server.model.connection = savedByMarta;
	answer.release();
	await expectSeen(news(page, SAVED));
	await expect(key(page)).toHaveValue('sk-a-newer-key');
	// The field that did not change shows the address as Fixes keeps it.
	await expect(address(page)).toHaveValue(ADDRESS);
	expect(server.model.asked[1]).toEqual(saveOf({ ...values, address: ` ${ADDRESS}/ ` }));
	// The sentence is about the values of that save.
	await modelName(page).fill('team-model-low');
	await expect(news(page, SAVED)).toHaveCount(0);
});

test('an address that changes while the save is on its way keeps its new value', async ({
	page,
	server
}) => {
	const answer = held((route) => server.model.sendSettings(route));
	server.model.saveAnswer = answer.answer;
	await openPanel(page);
	await fill(page, values);
	await save(page).click();
	await expect.poll(() => server.model.asked).toHaveLength(2);
	await address(page).fill('https://models.example/v2');
	server.model.connection = savedByMarta;
	answer.release();
	await expectSeen(news(page, SAVED));
	await expect(address(page)).toHaveValue('https://models.example/v2');
	await expect(modelName(page)).toHaveValue(MODEL);
});

test('without an address or a model name, the browser asks for it and the page sends nothing', async ({
	page,
	server
}) => {
	server.model.connection = savedByMarta;
	await openPanel(page);
	for (const field of [address(page), modelName(page)]) {
		const value = await field.inputValue();
		await field.fill('');
		// So that only this field is empty: an empty address has no saved key.
		await key(page).fill(KEY);
		for (const button of [save(page), testButton(page)]) {
			await button.click();
			await oneTurn(page);
			await expect(field).toBeFocused();
		}
		await field.fill(value);
	}
	await expect(alert(page)).toHaveCount(0);
	expect(server.model.asked).toEqual([read]);
});

test('model settings without one field, or with a time that nobody can read, are not from Fixes', async ({
	page,
	server
}) => {
	const without = (field: string) =>
		Object.fromEntries(Object.entries(savedByMarta).filter(([name]) => name !== field));
	const answers = [
		{},
		{ connection: 'x' },
		...Object.keys(savedByMarta).map((field) => ({ connection: without(field) })),
		{ connection: { ...savedByMarta, key_saved_at: 'yesterday' } }
	];
	expect(answers).toHaveLength(8);
	for (const json of answers) {
		server.model.settingsAnswer = (route) => route.fulfill({ json });
		await page.goto(PATH);
		await expect(alert(page), JSON.stringify(json)).toHaveText(NO_SETTINGS);
		await expect(panel(page).locator('input')).toHaveCount(0);
	}
});
