// Browser tests: the limits of a Project, the notice until somebody saves them, and what the fields refuse.
import type { Page } from '@playwright/test';
import { answers, expect, held, people, test } from './built-interface';
import { billing } from './built-projects';
import {
	LIMITS_REFUSED,
	NOT_FOUND,
	NOT_SAVED,
	NO_LIMITS,
	PASSED,
	SAVED,
	alert,
	expectSeen,
	limeActions,
	limitsOf,
	minutesField,
	news,
	oneTurn,
	openOverview,
	overviewOf,
	panel,
	runsField,
	saveButton,
	sent
} from './projects-panel';

const withLimits = { ...billing, limits: { runs_at_one_time: 3, run_time_seconds: 1800 } };
const notice = (page: Page) => panel(page).getByText(NO_LIMITS, { exact: true });
const saves = (all: ReturnType<typeof sent>) => all.filter(({ method }) => method === 'PUT');

async function fill(page: Page, runs: string, minutes: string) {
	await runsField(page).fill(runs);
	await minutesField(page).fill(minutes);
}

test('a Project without limits says that no Run starts, until a person saves them', async ({
	page,
	server
}) => {
	await openOverview(page, server);
	await expectSeen(notice(page));
	// Fixes has no default.
	await expect(runsField(page)).toHaveValue('');
	await expect(minutesField(page)).toHaveValue('');
	expect(await limeActions(page)).toEqual(['Save']);

	await fill(page, '3', '30');
	const answer = held(server.projects.sendLimits);
	server.projects.limitsAnswer = answer.answer;
	await page.keyboard.press('Enter');
	await expect(saveButton(page)).toHaveAttribute('aria-disabled', 'true');
	await expectSeen(notice(page));
	await page.keyboard.press('Enter');
	await oneTurn(page);
	expect(saves(sent(server))).toEqual([limitsOf(billing, 3, 1800)]);
	answer.release();
	await expectSeen(news(page, SAVED));
	await expect(notice(page)).toHaveCount(0);

	await page.reload();
	await expect(runsField(page)).toHaveValue('3');
	await expect(minutesField(page)).toHaveValue('30');
	await expect(notice(page)).toHaveCount(0);
	await expect(panel(page)).toContainText('They apply to Runs that start after you save.');
});

for (const [runs, minutes, wrong] of [
	['', '30', 'runs'],
	['3', '', 'minutes'],
	['0', '30', 'runs'],
	['101', '30', 'runs'],
	['1.5', '30', 'runs'],
	['3', '0', 'minutes'],
	['3', '1441', 'minutes'],
	['3', '0.5', 'minutes']
] as const) {
	test(`the fields refuse ${runs || 'nothing'} Runs of ${minutes || 'no'} minutes`, async ({
		page,
		server
	}) => {
		await openOverview(page, server);
		await fill(page, runs, minutes);
		await saveButton(page).click();
		await oneTurn(page);
		await expect(wrong === 'runs' ? runsField(page) : minutesField(page)).toBeFocused();
		expect(saves(sent(server))).toEqual([]);
		await expectSeen(notice(page));
	});
}

test('the ends of both ranges are good', async ({ page, server }) => {
	await openOverview(page, server);
	for (const [runs, minutes] of [
		['1', '1'],
		['100', '1440']
	] as const) {
		await fill(page, runs, minutes);
		await expect(news(page, SAVED)).toHaveCount(0);
		await saveButton(page).click();
		await expectSeen(news(page, SAVED));
	}
	expect(saves(sent(server))).toEqual([limitsOf(billing, 1, 60), limitsOf(billing, 100, 86_400)]);
});

for (const { name, answer, words } of [
	{ name: 'a refusal', answer: answers.invalidRequest, words: LIMITS_REFUSED },
	{ name: 'no database', answer: answers.databaseDown, words: NOT_SAVED },
	{ name: 'a page of a proxy', answer: answers.proxyPage, words: NOT_SAVED },
	{ name: 'an answer of another program', answer: answers.otherProgram, words: NOT_SAVED }
]) {
	test(`${name} at the save is an alert, the values stay, and so does the notice`, async ({
		page,
		server
	}) => {
		await openOverview(page, server);
		server.projects.limitsAnswer = answer;
		await fill(page, '3', '30');
		await saveButton(page).click();
		await expect(alert(page)).toHaveText(words);
		await expectSeen(alert(page));
		await expect(runsField(page)).toHaveValue('3');
		await expect(minutesField(page)).toHaveValue('30');
		await expectSeen(notice(page));
		server.projects.limitsAnswer = undefined;
		await saveButton(page).click();
		await expectSeen(news(page, SAVED));
		await expect(alert(page)).toHaveCount(0);
		await expect(notice(page)).toHaveCount(0);
	});
}

test('a test that started before the save does not bring the notice back', async ({
	page,
	server
}) => {
	server.projects.all = [billing];
	const old = held((route) => route.fulfill({ json: billing }));
	server.projects.testAnswer = old.answer;
	await page.goto(overviewOf(billing));
	await expect(saveButton(page)).toBeVisible();
	await fill(page, '3', '30');
	await saveButton(page).click();
	await expectSeen(news(page, SAVED));
	old.release();
	await expectSeen(news(page, PASSED));
	await expect(notice(page)).toHaveCount(0);
	await expect(runsField(page)).toHaveValue('3');
});

test('a test keeps values that nobody saved yet', async ({ page, server }) => {
	await openOverview(page, server, withLimits);
	await runsField(page).fill('7');
	await page.getByRole('button', { name: 'Test again' }).click();
	await expectSeen(news(page, PASSED));
	await expect(runsField(page)).toHaveValue('7');
});

test('a value that changes during the save is not called saved', async ({ page, server }) => {
	await openOverview(page, server);
	const answer = held(server.projects.sendLimits);
	server.projects.limitsAnswer = answer.answer;
	await fill(page, '3', '30');
	await saveButton(page).click();
	await expect(saveButton(page)).toHaveText('Saving…');
	await runsField(page).fill('7');
	answer.release();
	// The notice says that the limits are there, and the field keeps the newer value.
	await expect(notice(page)).toHaveCount(0);
	await expect(saveButton(page)).toHaveText('Save');
	await expect(runsField(page)).toHaveValue('7');
	await expect(news(page, SAVED)).toHaveCount(0);
});

test('a role that is lost at the save closes the page', async ({ page, server }) => {
	await openOverview(page, server, withLimits);
	server.person = { ...people.admin, is_admin: false };
	await saveButton(page).click();
	await expect(page.getByRole('heading', { level: 1, name: NOT_FOUND })).toBeFocused();
});
