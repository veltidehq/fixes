// Browser tests: the panel GitHub without an App, its first load, and the line about the address of this machine.
import type { Page } from '@playwright/test';
import { expectNoFailure } from './accessibility-checks';
import { type Answer, answers, expect, held, people, test } from './built-interface';
import {
	ADDRESS,
	LIME,
	NO_SETTINGS,
	ORGANISATION_HINT,
	PATH,
	RIGHTS,
	THIS_MACHINE,
	address,
	alert,
	connectedByMarta,
	continueButton,
	expectSeen,
	githubLink,
	limeActions,
	loading,
	oneTurn,
	organisation,
	panel,
	read,
	testButton,
	title,
	tryAgain
} from './github-panel';

const panels = (page: Page) =>
	page.locator('section[aria-labelledby=list-title]').getByRole('link');

test('the Admin opens the panel GitHub: the row above Model, the four rights with a reason, two fields and Continue', async ({
	page,
	server
}) => {
	await page.goto('/settings');
	await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
	await expect(githubLink(page)).toBeVisible();
	// Settings opens Personal, so that it asks for no GitHub settings.
	expect(server.github.asked).toEqual([]);
	await githubLink(page).click();
	await expect(page).toHaveURL(PATH);
	await expect(page).toHaveTitle('GitHub · Fixes');
	await expect(title(page)).toBeVisible();
	await expect(panels(page)).toHaveText([
		/^GitHub/,
		/^Model/,
		/^Access/,
		/^Audit record/,
		/^Personal/
	]);
	await expect(githubLink(page)).toHaveAttribute('aria-current', 'true');

	expect(RIGHTS).toHaveLength(4);
	// Each reason belongs to its right.
	const rights = panel(page).getByRole('term');
	const reasons = panel(page).getByRole('definition');
	await expect(rights).toHaveText(RIGHTS.map(({ name }) => name));
	await expect(reasons).toHaveText(RIGHTS.map(({ reason }) => reason));
	for (const text of [...(await rights.all()), ...(await reasons.all())]) await expectSeen(text);
	await expect(address(page)).toHaveAccessibleName('Address');
	await expect(address(page)).toHaveValue(ADDRESS);
	await expect(organisation(page)).toHaveAccessibleName('Organisation');
	await expect(organisation(page)).toHaveValue('');
	await expect(organisation(page)).toHaveAccessibleDescription(ORGANISATION_HINT);
	// A person can also own the App, so the browser does not ask for an organisation.
	await expect(organisation(page)).not.toHaveAttribute('required');

	// Continue is the one main action. The panel has no dialog.
	await expect(panel(page).getByRole('button')).toHaveText(['Continue']);
	await expect(continueButton(page)).toHaveCSS('background-color', LIME);
	expect(await limeActions(page)).toEqual(['Continue']);
	await expect(testButton(page)).toHaveCount(0);
	await expect(alert(page)).toHaveCount(0);
	await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
	// This page is at `fixes.test`, which is not this machine.
	await expect(panel(page).getByText(THIS_MACHINE)).toHaveCount(0);
	await oneTurn(page);
	expect(server.github.asked).toEqual([read]);
});

for (const { home, isThisMachine } of [
	{ home: 'https://localhost', isThisMachine: true },
	{ home: 'https://127.0.0.1:8443', isThisMachine: true },
	{ home: 'https://[::1]:8443', isThisMachine: true },
	// Another machine, whose name only starts in the same way.
	{ home: 'https://localhost.example', isThisMachine: false }
]) {
	test.describe(`with Fixes at ${home}`, () => {
		test.use({ baseURL: home });

		test(`the panel ${isThisMachine ? 'says' : 'does not say'} that GitHub must reach the address of Fixes`, async ({
			page
		}) => {
			await page.goto(PATH);
			await expect(address(page)).toHaveValue(ADDRESS);
			const line = panel(page).getByText(THIS_MACHINE, { exact: true });
			if (isThisMachine) {
				await expectSeen(line);
				await expectNoFailure(page, 'the line about this machine');
			} else await expect(line).toHaveCount(0);
			// It is only a warning: the Admin can still continue.
			await expect(continueButton(page)).toBeEnabled();
			await expect(continueButton(page)).not.toHaveAttribute('aria-disabled', 'true');
			await expect(alert(page)).toHaveCount(0);
		});
	});
}

test('while the GitHub settings are on their way, a status says Loading and no field shows', async ({
	page,
	server
}) => {
	const settings = held(server.github.sendSettings);
	server.github.settingsAnswer = settings.answer;
	await page.goto(PATH);
	await expect(loading(page)).toBeVisible();
	await expect(title(page)).toBeVisible();
	// A field that shows too early would lose what the Admin types when the answer comes.
	await expect(panel(page).locator('input')).toHaveCount(0);
	await expect(panel(page).getByRole('button')).toHaveCount(0);
	await expect(alert(page)).toHaveCount(0);
	settings.release();
	await expect(address(page)).toHaveValue(ADDRESS);
	await expect(loading(page)).toHaveCount(0);
	expect(server.github.asked).toEqual([read]);
});

/** An answer with an App that has another value in one field. */
const withField = (field: string, value: unknown): Answer => {
	return (route) =>
		route.fulfill({ json: { connection: { ...connectedByMarta, [field]: value } } });
};

for (const { name, answer } of [
	{ name: 'a database that does not answer', answer: answers.databaseDown },
	{ name: 'no connection to Fixes', answer: answers.networkError },
	{ name: 'a page of a proxy', answer: answers.proxyPage },
	{ name: 'an answer of another program', answer: answers.otherProgram },
	{ name: 'an App without its owner', answer: withField('owner', undefined) },
	{ name: 'an App without a word about its key', answer: withField('is_key_usable', undefined) },
	{ name: 'an App with a time that is no time', answer: withField('connected_at', 'yesterday') },
	{ name: 'no answer in 5 s', answer: answers.silence }
]) {
	test(`${name} for the GitHub settings shows an alert, and Try again asks again`, async ({
		page,
		server
	}) => {
		server.github.settingsAnswer = answer;
		await page.goto(PATH);
		await expect(alert(page)).toHaveText(NO_SETTINGS, { timeout: 15_000 });
		// Without the settings, the Admin could connect a second App without knowing it.
		await expect(panel(page).locator('input')).toHaveCount(0);
		await expect(continueButton(page)).toHaveCount(0);
		await expect(testButton(page)).toHaveCount(0);
		server.github.settingsAnswer = undefined;
		await tryAgain(page).click();
		await expect(address(page)).toHaveValue(ADDRESS);
		await expect(alert(page)).toHaveCount(0);
		expect(server.github.asked).toEqual([read, read]);
	});
}

test('Home says that an Admin can connect GitHub, and no longer that Fixes cannot', async ({
	page,
	server
}) => {
	server.person = people.withoutRole;
	await page.goto('/');
	const main = page.getByRole('main');
	await expect(main).toContainText(/An Admin can connect GitHub/);
	await expect(main).not.toContainText(/cannot connect to GitHub/);
});
