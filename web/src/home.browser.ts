// Browser tests: the three first steps on Home, each number of open ones, and Home when none is open.
import type { Page } from '@playwright/test';
import { expectNoFailure, expectNoSideScroll, nameOfVisibleFocus } from './accessibility-checks';
import { type Server, answers, expect, held, people, test } from './built-interface';
import { billing } from './built-projects';
import { connectedByMarta } from './github-panel';
import { savedByMarta } from './model-panel';
import { alert, expectSeen, limeActions, oneTurn, panel, status } from './projects-panel';

const TITLE = 'First steps';
const NO_STATE = 'Fixes did not get the state of the first steps.';
const NOTHING = 'Nothing to show yet';
const LINKS = ['Connect GitHub', 'Connect a model', 'Add a Project'];

const steps = (page: Page) => panel(page).getByRole('listitem');
const link = (page: Page, name: string) => panel(page).getByRole('link', { name, exact: true });
const heading = (page: Page, name: string) => page.getByRole('heading', { level: 2, name });

function finish(server: Server, [github, model, project]: readonly [boolean, boolean, boolean]) {
	server.github.connection = github ? connectedByMarta : null;
	server.model.connection = model ? savedByMarta : null;
	server.projects.all = project ? [billing] : [];
}

for (const { done, lime, states } of [
	{
		done: [false, false, false],
		lime: LINKS[0],
		states: ['Not connected yet.', 'Not connected yet.', 'No Project yet.']
	},
	{
		done: [true, false, false],
		lime: LINKS[1],
		states: ['Connected.', 'Not connected yet.', 'No Project yet.']
	},
	{
		done: [false, true, false],
		lime: LINKS[0],
		states: ['Not connected yet.', 'Connected.', 'No Project yet.']
	},
	{
		done: [true, true, false],
		lime: LINKS[2],
		states: ['Connected.', 'Connected.', 'No Project yet.']
	},
	{
		done: [true, false, true],
		lime: LINKS[1],
		states: ['Connected.', 'Not connected yet.', 'Added.']
	}
] as const) {
	test(`Home with the finished steps ${done.join(', ')} has one lime link: ${String(lime)}`, async ({
		page,
		server
	}) => {
		finish(server, done);
		await page.goto('/');
		await expect(heading(page, TITLE)).toBeVisible();
		await expect(steps(page)).toHaveCount(3);
		for (const [number, state] of states.entries()) {
			const step = steps(page).nth(number);
			await expect(step.getByRole('link')).toHaveText(LINKS[number] ?? '');
			await expect(step.getByRole('paragraph')).toHaveText(state);
			await expectSeen(step.getByRole('paragraph'));
		}
		expect(await limeActions(page)).toEqual([lime]);
		await expect(alert(page)).toHaveCount(0);
	});
}

test('each step leads to the place where a person does it', async ({ page }) => {
	for (const [name, path] of [
		[LINKS[0], '/settings/github'],
		[LINKS[1], '/settings/model'],
		[LINKS[2], '/projects/new']
	] as const) {
		await page.goto('/');
		await link(page, name ?? '').click();
		await expect(page).toHaveURL(path);
	}
});

test('a saved App or model whose key does not open is an open step', async ({ page, server }) => {
	finish(server, [true, true, true]);
	server.model.connection = { ...savedByMarta, is_key_usable: false };
	await page.goto('/');
	await expect(steps(page).nth(1)).toContainText('Fixes cannot open the saved key.');
	expect(await limeActions(page)).toEqual([LINKS[1]]);
	await expect(link(page, LINKS[2] ?? '')).toHaveAttribute('href', '/projects');

	server.github.connection = { ...connectedByMarta, is_key_usable: false };
	await page.reload();
	await expect(steps(page).nth(0)).toContainText('Fixes cannot open the private key of its App.');
	expect(await limeActions(page)).toEqual([LINKS[0]]);
});

test('Home without an open step says what this version does', async ({ page, server }) => {
	finish(server, [true, true, true]);
	const answer = held(server.model.sendSettings);
	server.model.settingsAnswer = answer.answer;
	await page.goto('/');
	await expect(status(page, 'Loading')).toBeVisible();
	// Nobody knows yet if a step is open, so the page does not say so.
	await expect(heading(page, TITLE)).toHaveCount(0);
	answer.release();
	await expect(heading(page, NOTHING)).toBeVisible();
	await expect(panel(page)).toContainText('This version of Fixes cannot connect to a Source yet.');
	await expect(heading(page, TITLE)).toHaveCount(0);
	expect(await limeActions(page)).toEqual([]);
});

test('Home for a person without the role asks for no data', async ({ page, server }) => {
	server.person = people.withoutRole;
	await page.goto('/');
	await expect(heading(page, NOTHING)).toBeVisible();
	await expect(page.getByText('You have no role in Fixes yet.')).toBeVisible();
	await expect(steps(page)).toHaveCount(0);
	await oneTurn(page);
	// The fake server counts here each call that a person without the role makes.
	expect(server.refused).toBe(0);
});

for (const failing of ['github', 'model', 'projects'] as const) {
	test(`Home without an answer about ${failing} shows an alert, and Try again helps`, async ({
		page,
		server
	}) => {
		if (failing === 'projects') server.projects.listAnswer = answers.databaseDown;
		else server[failing].settingsAnswer = answers.databaseDown;
		await page.goto('/');
		await expect(alert(page)).toHaveText(NO_STATE);
		await expectSeen(alert(page));
		await expect(steps(page)).toHaveCount(0);
		server.projects.listAnswer = undefined;
		server.github.settingsAnswer = server.model.settingsAnswer = undefined;
		await panel(page).getByRole('button', { name: 'Try again' }).click();
		await expect(steps(page)).toHaveCount(3);
		await expect(alert(page)).toHaveCount(0);
		// The button is gone, and the title has the focus in its place.
		await expect(heading(page, TITLE)).toBeFocused();
	});
}

test('a role that is lost before Home loads shows Home without the steps', async ({
	page,
	server
}) => {
	server.github.settingsAnswer = (route) => {
		server.person = { ...people.admin, is_admin: false };
		return answers.forbidden(route);
	};
	await page.goto('/');
	await expect(page.getByText('You have no role in Fixes yet.')).toBeVisible();
	await expect(heading(page, NOTHING)).toBeVisible();
	await expect(alert(page)).toHaveCount(0);
});

for (const theme of ['light', 'dark']) {
	for (const { name, ...size } of [
		{ name: 'wide', width: 1440, height: 900 },
		{ name: 'rail', width: 1279, height: 900 },
		{ name: '320px', width: 320, height: 640 }
	]) {
		test(`WCAG 2.1 AA: the first steps, ${theme}, ${name}`, async ({ page, server }) => {
			await page.setViewportSize(size);
			await page.addInitScript((value) => localStorage.setItem('fixes-theme', value), theme);
			const check = async (state: string) => {
				await expectNoFailure(page, state);
				await expectNoSideScroll(page, state);
			};
			finish(server, [true, false, false]);
			server.github.connection = { ...connectedByMarta, is_key_usable: false };
			await page.goto('/');
			await expect(steps(page)).toHaveCount(3);
			await check('open steps');
			await page.getByRole('main').focus();
			for (const step of LINKS) {
				await page.keyboard.press('Tab');
				expect(await nameOfVisibleFocus(page)).toBe(step);
			}
			server.model.settingsAnswer = answers.databaseDown;
			await page.goto('/');
			await expect(alert(page)).toHaveText(NO_STATE);
			await check('no state');
			const answer = held(server.model.sendSettings);
			server.model.settingsAnswer = answer.answer;
			await page.goto('/');
			await expect(status(page, 'Loading')).toBeVisible();
			await check('loading');
			await expect(status(page, 'Loading')).toBeVisible();
			answer.release();
		});
	}
}
