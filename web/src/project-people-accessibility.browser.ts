// Browser tests: WCAG rules, focus and tab order of the tab People and of the Overview of a Viewer, in both themes.
import type { Page } from '@playwright/test';
import { expectNoFailure, expectNoSideScroll, nameOfVisibleFocus } from './accessibility-checks';
import { answers, expect, test } from './built-interface';
import { projectOf } from './built-projects';
import type { Person } from './lib/api/client';
import {
	NOBODY_APPROVES,
	NO_LIMITS_YET,
	NO_PEOPLE,
	ada,
	button,
	found,
	grace,
	members,
	nobodyMatches,
	openPeople,
	pager,
	peopleOf,
	searchField,
	signInAs,
	tabs
} from './project-people-panel';
import { NOT_FOUND, alert, overviewOf, panel, status, title } from './projects-panel';

const windows = [
	{ name: 'wide', width: 1440, height: 900 },
	{ name: 'rail', width: 1279, height: 900 },
	{ name: '320px', width: 320, height: 640 }
];
/** Without a hyphen, at which a browser would break the line by itself. */
const LONG = 'brewstermurray'.repeat(7);
const project = projectOf(1, LONG, `${LONG}/${LONG}`);
const personOf = (number: number): Person => ({
	id: `019b4f2c-0000-7000-8000-0000000000${String(number)}`,
	name: `${LONG}${String(number)}`,
	email: `${LONG}@example.com`,
	is_admin: false
});
const [maintainer, viewer, stranger] = [personOf(12), personOf(11), personOf(10)];

async function check(page: Page, state: string) {
	await expectNoFailure(page, state);
	await expectNoSideScroll(page, state);
}

async function expectOrder(page: Page, names: string[]) {
	for (const name of names) {
		await page.keyboard.press('Tab');
		expect(await nameOfVisibleFocus(page)).toBe(name);
	}
}

for (const theme of ['light', 'dark']) {
	for (const { name, ...size } of windows) {
		test.describe(`${theme}, ${name}`, () => {
			test.use({ viewport: size });
			test.beforeEach(async ({ page }) => {
				await page.addInitScript((value) => localStorage.setItem('fixes-theme', value), theme);
			});

			test('WCAG 2.1 AA: the tab People of an Admin in each state', async ({ page, server }) => {
				server.projects.all = [project];
				server.everyone = [ada, maintainer, viewer, stranger];
				server.projectPeople.change(project, maintainer, 'maintainer');
				server.projectPeople.change(project, viewer, 'viewer');
				await openPeople(page, 2, project);
				await check(page, 'the people');
				await tabs(page).nth(0).focus();
				expect(await nameOfVisibleFocus(page)).toBe('Overview');
				await expectOrder(page, ['People']);
				await button(page, 'Make Viewer', maintainer).focus();
				await expectOrder(page, [
					`Name as Approver (${maintainer.name})`,
					`Remove from Project (${maintainer.name})`,
					`Make Maintainer (${viewer.name})`,
					`Name as Approver (${viewer.name})`
				]);

				server.projectPeople.changeAnswer = answers.roleNeeded;
				await page.keyboard.press('Enter');
				await expect(button(page, 'Confirm', viewer)).toBeFocused();
				expect(await nameOfVisibleFocus(page)).toBe(`Confirm (${viewer.name})`);
				await check(page, 'an open question');
				await page.keyboard.press('Enter');
				await expect(alert(page)).toBeVisible();
				await check(page, 'an open question with an alert');
				await expectOrder(page, [`Cancel (${viewer.name})`]);
				await page.keyboard.press('Enter');

				await searchField(page).focus();
				expect(await nameOfVisibleFocus(page)).toBe('Name or email address');
				await page.keyboard.type('brewster');
				await expectOrder(page, ['Search']);
				await page.keyboard.press('Enter');
				await expect(found(page)).toHaveCount(1);
				await check(page, 'the search found a person');
				await button(page, 'Add as Maintainer', stranger).focus();
				await expectOrder(page, [`Add as Viewer (${stranger.name})`]);
				await page.keyboard.press('Enter');
				await expect(button(page, 'Confirm', stranger)).toBeFocused();
				await check(page, 'an open question in the search');

				await searchField(page).fill(LONG.slice(0, 90) + '%');
				await page.keyboard.press('Enter');
				const nobody = panel(page).getByText(nobodyMatches(LONG.slice(0, 90) + '%'));
				await expect(nobody).toBeVisible();
				await check(page, 'the search found nobody');
				server.projectPeople.searchAnswer = answers.databaseDown;
				await page.keyboard.press('Enter');
				await expect(alert(page)).toBeVisible();
				await check(page, 'the search failed');
			});

			test('WCAG 2.1 AA: the tab People without rows, with pages, and while it loads', async ({
				page,
				server
			}) => {
				server.projects.all = [project];
				await page.goto(peopleOf(project));
				await expect(panel(page).getByText(NOBODY_APPROVES)).toBeVisible();
				await check(page, 'nobody');
				const many = Array.from({ length: 26 }, (_, index) => personOf(index + 10));
				server.everyone = many;
				for (const one of many) server.projectPeople.change(project, one, 'viewer');
				await openPeople(page, 25, project);
				await pager(page).focus();
				expect(await nameOfVisibleFocus(page)).toBe('Next page');
				await check(page, 'a page of people');
				server.projectPeople.listAnswer = answers.databaseDown;
				await page.goto(peopleOf(project));
				await expect(alert(page)).toHaveText(NO_PEOPLE);
				await check(page, 'no people');
				server.projectPeople.listAnswer = answers.silence;
				await page.goto(peopleOf(project));
				await expect(status(page, 'Loading')).toBeVisible();
				await check(page, 'loading');
				// After 5 s the page shows an alert, and then the check above would be about that state.
				await expect(status(page, 'Loading')).toBeVisible();
			});

			test('WCAG 2.1 AA: the pages of a Viewer', async ({ page, server }) => {
				const connection = {
					tested_at: '2026-12-24T09:12:00.000000Z',
					reason: 'repository_not_reached',
					status: 422
				} as const;
				const limits = { runs_at_one_time: 3, run_time_seconds: 1800 };
				server.projects.all = [{ ...project, connection }];
				signInAs(server, 'viewer', project);
				await page.goto(overviewOf(project));
				await expect(panel(page).getByText(NO_LIMITS_YET)).toBeVisible();
				await check(page, 'the Overview without limits');
				server.projects.all = [{ ...project, limits }];
				await page.goto(overviewOf(project));
				await expect(panel(page).getByText('Minutes for each Run')).toBeVisible();
				await check(page, 'the Overview with limits');
				await tabs(page).nth(1).focus();
				expect(await nameOfVisibleFocus(page)).toBe('People');
				await expectOrder(page, [project.repository]);

				server.everyone = [grace, maintainer];
				server.projectPeople.change(project, maintainer, 'maintainer');
				await page.goto(peopleOf(project));
				await expect(members(page)).toHaveCount(2);
				await expect(title(page, LONG)).toBeVisible();
				await check(page, 'the people');
				server.projectPeople.change(project, grace, null);
				await page.goto(peopleOf(project));
				await expect(page.getByRole('heading', { name: NOT_FOUND })).toBeVisible();
				await check(page, 'a hidden Project');
			});
		});
	}
}
