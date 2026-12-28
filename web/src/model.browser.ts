// Browser tests: the panel Model for an Admin, its first load, and who can see it.
import type { Page } from '@playwright/test';
import { type Answer, answers, expect, held, people, test } from './built-interface';
import {
	ADDRESS,
	KEY,
	KEY_NOT_USABLE,
	LIME,
	MODEL,
	NO_SETTINGS,
	PATH,
	address,
	alert,
	expectSeen,
	fill,
	key,
	keySavedOn,
	loading,
	modelLink,
	modelName,
	oneTurn,
	openPanel,
	panel,
	read,
	save,
	savedByMarta,
	savedOn,
	testButton
} from './model-panel';

const NOT_FOUND =
	'This page does not exist, or you have no access to its Project. Ask a Maintainer.';

const shell = (page: Page) => page.getByRole('navigation', { name: 'Main' });
const panels = (page: Page) =>
	page.locator('section[aria-labelledby=list-title]').getByRole('link');
const tryAgain = (page: Page) => panel(page).getByRole('button', { name: /^Try again/ });

/** Does the step, then waits for the answer about the session and for one turn of the page. */
async function afterTheAnswer(page: Page, step: () => Promise<unknown>) {
	const answer = page.waitForResponse('**/api/v1/people/me');
	await step();
	await (await answer).finished();
	await oneTurn(page);
}

test('the Admin opens the panel Model: the row above Access, three fields with a label, Save and Test', async ({
	page,
	server
}) => {
	await page.goto('/settings');
	await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
	await expect(modelLink(page)).toBeVisible();
	// Settings opens Personal, so that it asks for no model settings.
	expect(server.model.asked).toEqual([]);
	await modelLink(page).click();
	await expect(page).toHaveURL(PATH);
	await expect(page).toHaveTitle('Model · Fixes');
	await expect(page.getByRole('heading', { level: 2, name: 'Model', exact: true })).toBeVisible();
	await expect(panels(page)).toHaveText([
		/^GitHub/,
		/^Model/,
		/^Access/,
		/^Audit record/,
		/^Personal/
	]);
	await expect(modelLink(page)).toHaveAttribute('aria-current', 'true');

	// Fixes has no connection yet: each field is empty, and nothing says that a key is saved.
	for (const [field, name] of [
		[address(page), 'Address'],
		[modelName(page), 'Model name'],
		[key(page), 'Key']
	] as const) {
		await expect(field).toBeVisible();
		await expect(field).toHaveAccessibleName(name);
		await expect(field).toHaveValue('');
	}
	await expect(key(page)).toHaveAttribute('type', 'password');
	await expect(address(page)).not.toHaveAttribute('type', 'password');
	await expect(modelName(page)).not.toHaveAttribute('type', 'password');
	await expect(keySavedOn(page)).toHaveCount(0);

	// Save is the one main action of this page. The panel has no dialog.
	await expect(panel(page).getByRole('button')).toHaveText(['Save', 'Test']);
	await expect(save(page)).toHaveCSS('background-color', LIME);
	await expect(testButton(page)).not.toHaveCSS('background-color', LIME);
	await expect(panel(page).getByRole('alert')).toHaveCount(0);
	await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
	expect(server.model.asked).toEqual([read]);
});

test.describe('in a time zone that is not UTC', () => {
	test.use({ timezoneId: 'Europe/Berlin' });

	test('with a saved key, the panel says who saved it and when, and the Key field is empty', async ({
		page,
		server
	}) => {
		server.model.connection = { ...savedByMarta, key_saved_at: '2026-12-23T08:12:00.000000Z' };
		await openPanel(page);
		await expect(address(page)).toHaveValue(ADDRESS);
		await expect(modelName(page)).toHaveValue(MODEL);
		// The time is in the time zone of the browser, and the name is the one that Fixes sent.
		const words = savedOn('23 Dec 2026, 09:12', 'Marta');
		await expectSeen(panel(page).getByText(words, { exact: true }));
		await expect(keySavedOn(page)).toHaveCount(1);
		await expect(key(page)).toHaveAttribute('type', 'password');
		await expect(key(page)).toHaveValue('');
		// An empty Key field keeps the saved key, so the browser does not ask for one.
		await expect(key(page)).not.toHaveAttribute('required');
		await expect(panel(page).getByRole('button')).toHaveText(['Save', 'Test']);
		expect(server.model.asked).toEqual([read]);
	});
});

test('with a saved key that Fixes cannot open, the panel asks for the key again', async ({
	page,
	server
}) => {
	server.model.connection = { ...savedByMarta, is_key_usable: false };
	await openPanel(page);
	await expect(address(page)).toHaveValue(ADDRESS);
	await expectSeen(panel(page).getByText(KEY_NOT_USABLE, { exact: true }));
	await expect(key(page)).toHaveAccessibleDescription(KEY_NOT_USABLE);
	await expect(keySavedOn(page)).toHaveCount(0);
	await expect(key(page)).toHaveAttribute('required');

	await key(page).fill(KEY);
	await save(page).click();
	await expect(keySavedOn(page)).toHaveCount(1);
	await expect(panel(page).getByText(KEY_NOT_USABLE)).toHaveCount(0);
	await expect(key(page)).not.toHaveAttribute('required');
});

test('while the model settings are on their way, a status says Loading and no field shows', async ({
	page,
	server
}) => {
	server.model.connection = savedByMarta;
	const settings = held(server.model.sendSettings);
	server.model.settingsAnswer = settings.answer;
	await page.goto(PATH);
	await expect(loading(page)).toBeVisible();
	await expect(page.getByRole('heading', { level: 2, name: 'Model', exact: true })).toBeVisible();
	// A field that shows too early would lose what the Admin types when the answer comes.
	await expect(panel(page).locator('input')).toHaveCount(0);
	await expect(panel(page).getByRole('button')).toHaveCount(0);
	await expect(alert(page)).toHaveCount(0);
	settings.release();
	await expect(address(page)).toHaveValue(ADDRESS);
	await expect(loading(page)).toHaveCount(0);
	expect(server.model.asked).toEqual([read]);
});

const { address: savedAddress, model, key_saved_at } = savedByMarta;
const connectionWithoutPerson: Answer = (route) =>
	route.fulfill({ json: { connection: { address: savedAddress, model, key_saved_at } } });

for (const { name, answer } of [
	{ name: 'a database that does not answer', answer: answers.databaseDown },
	{ name: 'a page of a proxy', answer: answers.proxyPage },
	{ name: 'an answer of another program', answer: answers.otherProgram },
	{ name: 'a connection without the person who saved the key', answer: connectionWithoutPerson },
	{ name: 'no answer in 5 s', answer: answers.silence }
]) {
	test(`${name} for the model settings shows an alert, and Try again asks again`, async ({
		page,
		server
	}) => {
		server.model.connection = savedByMarta;
		server.model.settingsAnswer = answer;
		await page.goto(PATH);
		await expect(alert(page)).toHaveText(NO_SETTINGS, { timeout: 15_000 });
		// Without the settings, a Save could put other values in the place of the saved ones.
		await expect(panel(page).locator('input')).toHaveCount(0);
		await expect(save(page)).toHaveCount(0);
		server.model.settingsAnswer = undefined;
		await tryAgain(page).click();
		await expect(address(page)).toHaveValue(ADDRESS);
		await expect(alert(page)).toHaveCount(0);
		expect(server.model.asked).toEqual([read, read]);
	});
}

test('a person without the role sees no Model on any page, and the page asks for nothing that is refused', async ({
	page,
	server
}) => {
	// With the role, the row and the panel are there: so the search below can find them.
	await openPanel(page);
	await expect(modelLink(page)).toBeVisible();
	expect(server.model.asked).toEqual([read]);

	server.person = people.withoutRole;
	const addresses = ['/', '/problems', '/projects', '/outcomes', '/settings', '/settings/personal'];
	for (const path of [...addresses, PATH]) {
		await afterTheAnswer(page, () => page.goto(path));
		await expect(shell(page)).toBeVisible();
		await expect(modelLink(page), path).toHaveCount(0);
		for (const name of ['Address', 'Model name', 'Key']) {
			await expect(page.getByLabel(name, { exact: true }), path).toHaveCount(0);
		}
		await expect(page.getByRole('button', { name: /^(Sav|Test)/ }), path).toHaveCount(0);
		const notFound = page.getByRole('heading', { name: NOT_FOUND });
		await expect(notFound, path).toHaveCount(path === PATH ? 1 : 0);
	}
	await afterTheAnswer(page, () => page.goto('/settings'));
	await expect(panels(page)).toHaveText([/^Personal/]);
	await expect(page.getByRole('main')).not.toContainText('Model');
	// NOTE: the proof is `refused`, because the fake server refuses a person without the role before it counts.
	expect(server.refused).toBe(0);
	expect(server.model.asked).toEqual([read]);
});

const causes = [
	{ name: 'role', person: { ...people.admin, is_admin: false }, expected: NOT_FOUND, refused: 1 },
	{ name: 'session', person: undefined, expected: 'Your session ended.', refused: 0 }
];
const steps = [
	{ step: 'Save', button: save },
	{ step: 'Test', button: testButton }
];

for (const { step, button } of steps) {
	for (const { name, person, expected, refused } of causes) {
		test(`${step} without the ${name} closes the panel, as in Access`, async ({ page, server }) => {
			await openPanel(page);
			await fill(page, { address: ADDRESS, model: MODEL, key: KEY });
			const asked = server.sessionAsked;
			server.person = person;
			await button(page).click();
			await expect(page.getByText(expected)).toBeVisible();
			await expect(panel(page)).toHaveCount(0);
			await expect(modelLink(page)).toHaveCount(0);
			await expect(page).toHaveURL(PATH);
			// Fixes asked again who the person is, and asked for no model data after that.
			await oneTurn(page);
			expect(server.sessionAsked).toBe(asked + 1);
			expect(server.refused).toBe(refused);
		});
	}
}

test('a role that is lost at Save moves the focus to the title that takes the place of the panel', async ({
	page,
	server
}) => {
	await openPanel(page);
	await fill(page, { address: ADDRESS, model: MODEL, key: KEY });
	server.person = { ...people.admin, is_admin: false };
	await save(page).click();
	await expect(page.getByRole('heading', { name: NOT_FOUND })).toBeFocused();
});

test('a session that ends at Save leads to the sign-in page and back to the panel', async ({
	page,
	server
}) => {
	server.model.connection = savedByMarta;
	await openPanel(page);
	await key(page).fill(KEY);
	server.person = undefined;
	await save(page).click();
	await expect(page.getByText('Your session ended.')).toBeVisible();
	await expect(shell(page)).toHaveCount(0);
	await page.getByRole('link', { name: 'Sign in' }).click();
	await expect(address(page)).toHaveValue(ADDRESS);
	// The key was not saved, and the page does not keep it for the time after the sign-in.
	await expect(key(page)).toHaveValue('');
	expect(server.signIns).toEqual([PATH]);
	expect(server.model.asked).toEqual([read, read]);
});
