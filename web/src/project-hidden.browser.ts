// Browser tests: a hidden Project is as unknown as one that nobody has, and an open page of it goes away with the role.
import type { Page } from '@playwright/test';
import { type Server, answers, expect, held, test } from './built-interface';
import { billing, projectOf, website } from './built-projects';
import {
	NO_ROLE,
	ada,
	afterThirtySeconds,
	button,
	expectGone,
	expectNotInTheList,
	grace,
	hedy,
	member,
	notFound,
	openPeople,
	peopleOf,
	signInAs,
	startWithTwo,
	tryAgain
} from './project-people-panel';
import {
	LIST,
	NOT_FOUND,
	PASSED,
	alert,
	expectSeen,
	news,
	oneTurn,
	overviewOf,
	rows,
	runsField,
	saveButton,
	testButton,
	title
} from './projects-panel';

const unknown = projectOf(9, 'Nowhere', 'acme/nowhere');
const unreadable = { ...unknown, id: 'x' };
/** The window is visible in each test, so the page sees only the event. */
const becomeVisible = (page: Page) =>
	page.evaluate(() => void document.dispatchEvent(new Event('visibilitychange')));
for (const { name, prepare } of [
	{ name: 'a role in another Project', prepare: (server: Server) => signInAs(server, null) },
	{
		name: 'no role at all',
		prepare: (server: Server) => {
			signInAs(server, null);
			server.projectPeople.change(website, grace, null);
		}
	}
]) {
	test(`with ${name}, a hidden and an unknown Project give the same page after the same calls`, async ({
		page,
		server
	}) => {
		server.projectPeople.change(website, grace, 'viewer');
		prepare(server);
		const calls = () =>
			server.projects.asked.length + server.projectPeople.asked.length + server.refused;
		for (const address of [overviewOf, peopleOf]) {
			const seen: unknown[] = [];
			for (const project of [billing, unknown, unreadable]) {
				const before = calls();
				await page.goto(address(project));
				await expectGone(page);
				await oneTurn(page);
				seen.push([await page.title(), await page.locator('body').innerText(), calls() - before]);
			}
			expect(seen[1]).toEqual(seen[0]);
			expect(seen[2]).toEqual(seen[0]);
		}
	});
}

test('an Admin gets the same page for the people of a Project that nobody has', async ({
	page,
	server
}) => {
	server.projects.all = [website];
	for (const project of [unknown, unreadable]) {
		await page.goto(peopleOf(project));
		await expect(notFound(page)).toBeVisible();
		await expect(page).toHaveTitle(`${NOT_FOUND} · Fixes`);
		await expect(alert(page)).toHaveCount(0);
		await expect(tryAgain(page)).toHaveCount(0);
	}
});

for (const { name, open } of [
	{
		name: 'the Overview',
		open: async (page: Page) => {
			await page.goto(overviewOf(billing));
			await expectSeen(news(page, PASSED));
		}
	},
	{ name: 'the tab People', open: (page: Page) => openPeople(page, 3) }
]) {
	test(`a role that goes away closes ${name} after 30 s, and the Project leaves the list`, async ({
		page,
		server
	}) => {
		await page.clock.install();
		startWithTwo(server);
		await open(page);
		await expect(rows(page)).toHaveCount(2);
		server.projectPeople.change(billing, grace, null);
		await afterThirtySeconds(page);
		await expectGone(page);
		await expect(notFound(page)).toBeFocused();
		await expectNotInTheList(page);
	});
}

test('a role that goes away closes the page when the window is visible again', async ({
	page,
	server
}) => {
	startWithTwo(server, 'viewer');
	await openPeople(page, 3);
	server.projectPeople.change(billing, grace, null);
	await becomeVisible(page);
	await expectGone(page);
});

test('the old rows go away before the new list comes', async ({ page, server }) => {
	await page.clock.install();
	startWithTwo(server);
	await page.goto(LIST);
	await expect(rows(page)).toHaveCount(2);
	const answer = held(server.projects.sendPage);
	server.projects.listAnswer = answer.answer;
	server.projectPeople.change(billing, grace, null);
	await afterThirtySeconds(page);
	await expect(page.getByRole('main')).not.toContainText('Billing');
	answer.release();
	await expect(rows(page)).toHaveText([/^Website/]);
});

test('a list from before the role went away does not bring the Project back', async ({
	page,
	server
}) => {
	startWithTwo(server);
	const old = held((route) =>
		route.fulfill({ json: { projects: [billing, website], next_cursor: null } })
	);
	server.projects.listAnswer = old.answer;
	await page.goto(LIST);
	await expect.poll(() => server.projects.asked).toHaveLength(1);
	server.projects.listAnswer = undefined;
	server.projectPeople.change(billing, grace, null);
	// Not with the clock, which would end the question for the old list.
	await becomeVisible(page);
	await expect(rows(page)).toHaveText([/^Website/]);
	const answered = page.waitForResponse('**/api/v1/projects');
	old.release();
	const late = await answered;
	await late.finished();
	await oneTurn(page);
	await expect(rows(page)).toHaveText([/^Website/]);
});

test('without the last role, the list says so and keeps no row', async ({ page, server }) => {
	await page.clock.install();
	signInAs(server, 'viewer');
	await page.goto(LIST);
	await expect(rows(page)).toHaveCount(1);
	server.projectPeople.change(billing, grace, null);
	await afterThirtySeconds(page);
	await expect(page.getByText(NO_ROLE)).toBeVisible();
	await expect(rows(page)).toHaveCount(0);
	await expect(page.getByRole('main')).not.toContainText('Billing');
});

test('the page of another Project stays when a role goes away, with values that nobody saved', async ({
	page,
	server
}) => {
	await page.clock.install();
	startWithTwo(server);
	server.projectPeople.change(website, grace, 'maintainer');
	await page.goto(overviewOf(website));
	await expectSeen(news(page, PASSED));
	await runsField(page).fill('7');
	server.projectPeople.change(billing, grace, null);
	await afterThirtySeconds(page);
	await expect(rows(page)).toHaveText([/^Website/]);
	await expect(title(page, 'Website')).toBeVisible();
	await expect(runsField(page)).toHaveValue('7');
});

test('a Maintainer who becomes a Viewer loses the actions after 30 s, and a new Maintainer gets them', async ({
	page,
	server
}) => {
	await page.clock.install();
	startWithTwo(server);
	await page.goto(overviewOf(billing));
	await expectSeen(news(page, PASSED));
	server.projectPeople.change(billing, grace, 'viewer');
	await afterThirtySeconds(page);
	await expect(testButton(page).or(saveButton(page))).toHaveCount(0);
	await expect(title(page, 'Billing')).toBeVisible();
	server.projectPeople.change(billing, grace, 'maintainer');
	await afterThirtySeconds(page);
	await expect(saveButton(page)).toBeVisible();
	await expect(testButton(page)).toBeVisible();
});

for (const { name, answer } of [
	{ name: 'no database', answer: answers.databaseDown },
	{ name: 'no connection', answer: answers.networkError },
	{ name: 'a page of a proxy', answer: answers.proxyPage }
]) {
	test(`${name} in the background keeps the page of a Project and its values`, async ({
		page,
		server
	}) => {
		await page.clock.install();
		startWithTwo(server);
		await page.goto(overviewOf(billing));
		await expectSeen(news(page, PASSED));
		await runsField(page).fill('7');
		server.answer = server.sessionAnswer = answer;
		await page.clock.fastForward(30_000);
		await expect.poll(() => server.sessionAsked).toBe(2);
		await expect(page.getByRole('main').getByRole('alert')).toHaveCount(1);
		await expect(title(page, 'Billing')).toBeVisible();
		await expect(runsField(page)).toHaveValue('7');
		await expect(rows(page)).toHaveCount(2);
	});
}

test('an answer with the same roles loads nothing again, and an open question stays', async ({
	page,
	server
}) => {
	await page.clock.install();
	startWithTwo(server);
	server.person = ada;
	await openPeople(page, 3);
	await expect(rows(page)).toHaveCount(2);
	await button(page, 'Make Maintainer', hedy).click();
	const [projects, people] = [server.projects.asked.length, server.projectPeople.asked.length];
	await afterThirtySeconds(page);
	await afterThirtySeconds(page);
	expect(server.projects.asked).toHaveLength(projects);
	expect(server.projectPeople.asked).toHaveLength(people);
	await expect(button(page, 'Confirm', hedy)).toBeFocused();

	server.person = grace;
	await page.goto(overviewOf(billing));
	await expectSeen(news(page, PASSED));
	const later = server.projects.asked.length;
	await afterThirtySeconds(page);
	expect(server.projects.asked).toHaveLength(later);
	await expect(member(page, hedy)).toHaveCount(0);
});
