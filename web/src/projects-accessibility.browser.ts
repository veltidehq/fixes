// Browser tests: WCAG rules, focus and tab order of the pages of the Projects, in both themes.
import type { Page } from '@playwright/test';
import { expectNoFailure, expectNoSideScroll, nameOfVisibleFocus } from './accessibility-checks';
import { answers, expect, held, test } from './built-interface';
import { billing, manyProjects, projectOf } from './built-projects';
import {
	ADDING,
	LIST,
	NEW,
	NOT_FOUND,
	NO_LIMITS,
	NO_LIST,
	NO_PROJECT,
	PASSED,
	SAVED,
	TEST_RUNS,
	addButton,
	alert,
	githubLink,
	list,
	minutesField,
	nameField,
	news,
	overviewOf,
	panel,
	repositoryField,
	rows,
	runsField,
	saveButton,
	status,
	testButton
} from './projects-panel';

const windows = [
	{ name: 'wide', width: 1440, height: 900 },
	{ name: 'rail', width: 1279, height: 900 },
	{ name: '320px', width: 320, height: 640 }
];
/** Without a hyphen, at which a browser would break the line by itself. */
const LONG = 'brewstermurray'.repeat(7);
const long = {
	...projectOf(1, LONG, `${LONG}/${LONG}`),
	connection: {
		tested_at: '2026-12-24T09:12:00.000000Z',
		reason: 'repository_not_reached',
		status: 422
	} as const
};

async function check(page: Page, state: string) {
	await expectNoFailure(page, state);
	await expectNoSideScroll(page, state);
}

async function expectOrder(page: Page, names: (string | RegExp)[]) {
	for (const name of names) {
		await page.keyboard.press('Tab');
		expect(await nameOfVisibleFocus(page)).toMatch(name);
	}
}

for (const theme of ['light', 'dark']) {
	for (const { name, ...size } of windows) {
		test.describe(`${theme}, ${name}`, () => {
			test.use({ viewport: size });
			test.beforeEach(async ({ page }) => {
				await page.addInitScript((value) => localStorage.setItem('fixes-theme', value), theme);
			});

			test('WCAG 2.1 AA: the list of the Projects in each state', async ({ page, server }) => {
				await page.goto(LIST);
				await expect(page.getByText('There are no Projects yet.')).toBeVisible();
				await check(page, 'no Project');
				server.projects.all = [long, ...manyProjects];
				await page.goto(LIST);
				await expect(rows(page)).toHaveCount(25);
				await check(page, 'a page of Projects');
				await page.getByRole('main').focus();
				await expectOrder(page, ['Add Project', new RegExp(`^${LONG}`), /^Service 01/]);
				await list(page).getByRole('link', { name: 'Next page' }).focus();
				expect(await nameOfVisibleFocus(page)).toBe('Next page');

				server.projects.listAnswer = answers.databaseDown;
				await page.goto(LIST);
				await expect(list(page).getByRole('alert')).toHaveText(NO_LIST);
				await check(page, 'no list');
				await page.getByRole('main').focus();
				await expectOrder(page, ['Add Project', /^Try again/]);
				server.projects.listAnswer = answers.silence;
				await page.goto(LIST);
				const loading = list(page).getByRole('status').filter({ hasText: 'Loading' });
				await expect(loading).toBeVisible();
				await check(page, 'loading');
				await expect(loading).toBeVisible();
			});

			test('WCAG 2.1 AA: the form for a new Project in each state', async ({ page, server }) => {
				await page.goto(NEW);
				await expect(nameField(page)).toBeVisible();
				await check(page, 'an empty form');
				if (name === '320px') await page.getByRole('link', { name: 'Back to Projects' }).focus();
				else await page.getByRole('main').focus();
				await expectOrder(page, ['Name', 'Repository', 'Add Project']);

				await nameField(page).fill(LONG.slice(0, 100));
				await repositoryField(page).fill(`${LONG}/${LONG}`);
				const answer = held(server.projects.sendAdd);
				server.projects.addAnswer = answer.answer;
				server.projects.lookup = { reason: 'repository_not_reached', status: 422 };
				await addButton(page).focus();
				await page.keyboard.press('Enter');
				await expect(news(page, ADDING)).toBeVisible();
				expect(await nameOfVisibleFocus(page)).toBe('Adding…');
				await check(page, 'the add runs');
				answer.release();
				await expect(alert(page)).toBeVisible();
				await check(page, 'the add failed');
				await expectOrder(page, ['Open the GitHub settings']);
			});

			test('WCAG 2.1 AA: the Overview of a Project in each state', async ({ page, server }) => {
				server.projects.all = [long];
				const answer = held(server.projects.sendTest);
				server.projects.testAnswer = answer.answer;
				server.projects.lookup = { reason: 'repository_not_reached', status: 422 };
				await page.goto(overviewOf(long));
				await expect(news(page, TEST_RUNS)).toBeVisible();
				await expect(panel(page).getByText(NO_LIMITS)).toBeVisible();
				await check(page, 'the test runs, without limits');
				answer.release();
				await expect(githubLink(page)).toBeVisible();
				await check(page, 'the test failed');
				await panel(page).getByRole('link', { name: long.repository }).focus();
				expect(await nameOfVisibleFocus(page)).toBe(long.repository);
				await expectOrder(page, [
					'Test again',
					'Open the GitHub settings',
					'Runs at one time',
					'Minutes for each Run',
					'Save'
				]);

				server.projects.lookup = { reason: null, status: null };
				await testButton(page).focus();
				await page.keyboard.press('Enter');
				await expect(news(page, PASSED)).toBeVisible();
				await runsField(page).fill('3');
				await minutesField(page).fill('30');
				server.projects.limitsAnswer = answers.databaseDown;
				await saveButton(page).focus();
				await page.keyboard.press('Enter');
				await expect(alert(page)).toBeVisible();
				await check(page, 'the save failed');
				server.projects.limitsAnswer = undefined;
				await page.keyboard.press('Enter');
				await expect(news(page, SAVED)).toBeVisible();
				expect(await nameOfVisibleFocus(page)).toBe('Save');
				await check(page, 'a pass and saved limits');

				server.projects.readAnswer = answers.databaseDown;
				await page.goto(overviewOf(long));
				await expect(alert(page)).toHaveText(NO_PROJECT);
				await check(page, 'no Project');
				server.projects.readAnswer = answers.silence;
				await page.goto(overviewOf(long));
				await expect(status(page, 'Loading')).toBeVisible();
				await check(page, 'loading');
				await expect(status(page, 'Loading')).toBeVisible();
				server.projects.readAnswer = answers.notFound;
				await page.goto(overviewOf(billing));
				await expect(page.getByRole('heading', { name: NOT_FOUND })).toBeVisible();
				await check(page, 'an unknown Project');
			});
		});
	}
}
