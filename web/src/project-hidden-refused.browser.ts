// Browser tests: what an open page of a Project does when Fixes refuses its list, change, test or save.
import type { Page } from '@playwright/test';
import { answers, expect, held, test } from './built-interface';
import { billing } from './built-projects';
import {
	ada,
	button,
	expectGone,
	expectNotInTheList,
	grace,
	hedy,
	members,
	notFound,
	openPeople,
	searchField,
	setPeople,
	startWithTwo,
	tabs
} from './project-people-panel';
import {
	PASSED,
	alert,
	expectSeen,
	minutesField,
	news,
	oneTurn,
	overviewOf,
	panel,
	rows,
	runsField,
	saveButton,
	testButton,
	title
} from './projects-panel';

const steps = {
	test: async (page: Page) => testButton(page).click(),
	save: async (page: Page) => {
		await runsField(page).fill('3');
		await minutesField(page).fill('30');
		await saveButton(page).click();
	}
};

for (const [name, step] of Object.entries(steps)) {
	test(`a ${name} after the role went away closes the page without Try again`, async ({
		page,
		server
	}) => {
		startWithTwo(server);
		await page.goto(overviewOf(billing));
		await expectSeen(news(page, PASSED));
		server.projectPeople.change(billing, grace, null);
		await step(page);
		await expectGone(page);
		await expect(notFound(page)).toBeFocused();
		await expectNotInTheList(page);
	});

	test(`a ${name} after a Maintainer became a Viewer keeps the page and takes the actions away`, async ({
		page,
		server
	}) => {
		startWithTwo(server);
		await page.goto(overviewOf(billing));
		await expectSeen(news(page, PASSED));
		server.projectPeople.change(billing, grace, 'viewer');
		await step(page);
		await expect(saveButton(page)).toHaveCount(0);
		await expect(testButton(page)).toHaveCount(0);
		await expect(title(page, 'Billing')).toBeVisible();
		await expect(notFound(page)).toHaveCount(0);
		await expect(alert(page)).toHaveCount(0);
		await expect(rows(page)).toHaveCount(2);
	});

	test(`a ${name} without a session leads to the sign-in page`, async ({ page, server }) => {
		startWithTwo(server);
		await page.goto(overviewOf(billing));
		await expectSeen(news(page, PASSED));
		server.person = undefined;
		await step(page);
		await expect(page.getByText('Your session ended.')).toBeVisible();
		await expect(panel(page)).toHaveCount(0);
	});

	test(`a ${name} that Fixes refuses while it cannot say who the person is keeps the page`, async ({
		page,
		server
	}) => {
		startWithTwo(server);
		await page.goto(overviewOf(billing));
		await expectSeen(news(page, PASSED));
		server.projects.testAnswer = server.projects.limitsAnswer = answers.notFound;
		server.projects.readAnswer = server.sessionAnswer = answers.databaseDown;
		const asked = server.sessionAsked;
		await step(page);
		await expect.poll(() => server.sessionAsked).toBe(asked + 1);
		await expect(alert(page)).toBeVisible();
		await expect(title(page, 'Billing')).toBeVisible();
		await expect(testButton(page)).toHaveText('Test again');
		await expect(saveButton(page)).toHaveText('Save');
		await expect(notFound(page)).toHaveCount(0);
	});
}

test('the people whom Fixes refuses close the page without Try again', async ({ page, server }) => {
	startWithTwo(server);
	await page.goto(overviewOf(billing));
	await expectSeen(news(page, PASSED));
	const answer = held(answers.notFound);
	server.projectPeople.listAnswer = answer.answer;
	const session = page.waitForResponse('**/api/v1/people/me');
	await tabs(page).nth(1).click();
	const known = await session;
	await known.finished();
	await oneTurn(page);
	// Only the answer to the list knows of the loss, because the page change asked for the session before it.
	server.projectPeople.change(billing, grace, null);
	answer.release();
	await expectGone(page);
	await expectNotInTheList(page);
});

for (const { name, role, stays } of [
	{ name: 'without a role in the Project', role: null, stays: false },
	{ name: 'who is a Maintainer here', role: 'maintainer', stays: true }
] as const) {
	test(`a change of an Admin ${name} after the role Admin went away`, async ({ page, server }) => {
		setPeople(server, [[hedy, 'viewer']]);
		server.projectPeople.change(billing, ada, role);
		await openPeople(page, stays ? 2 : 1);
		await button(page, 'Make Maintainer', hedy).click();
		server.person = { ...ada, is_admin: false };
		await button(page, 'Confirm', hedy).click();
		await expect(notFound(page)).toHaveCount(stays ? 0 : 1);
		await expect(members(page)).toHaveCount(stays ? 2 : 0);
		await expect(panel(page).getByRole('button')).toHaveCount(0);
		await expect(searchField(page)).toHaveCount(0);
		await expect(alert(page)).toHaveCount(0);
		await expect(page.getByRole('main').getByText('Hedy Lamarr')).toHaveCount(stays ? 1 : 0);
	});
}

test('a search after the role Admin went away closes the page', async ({ page, server }) => {
	setPeople(server, [[hedy, 'viewer']]);
	await openPeople(page, 1);
	server.person = { ...ada, is_admin: false };
	await searchField(page).fill('grace');
	await page.keyboard.press('Enter');
	await expectGone(page);
});

test('a search without a session leads to the sign-in page', async ({ page, server }) => {
	setPeople(server, [[hedy, 'viewer']]);
	await openPeople(page, 1);
	server.person = undefined;
	await searchField(page).fill('grace');
	await page.keyboard.press('Enter');
	await expect(page.getByText('Your session ended.')).toBeVisible();
	await expect(panel(page)).toHaveCount(0);
});
