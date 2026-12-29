// Browser tests: what an Admin, a Maintainer, a Viewer and a person without a role see on Home, in the list and in the Overview.
import { type Page } from '@playwright/test';
import { answers, expect, test } from './built-interface';
import { billing, manyProjects, projectOf, website } from './built-projects';
import { inWords } from './github-panel';
import {
	NO_LIMITS_YET,
	NO_ROLE,
	OWN_PROJECTS,
	ada,
	afterThirtySeconds,
	button,
	changeOf,
	changes,
	grace,
	member,
	members,
	searchField,
	signInAs,
	tabs
} from './project-people-panel';
import {
	LIST,
	NEW,
	NOT_CONNECTED,
	NOT_FOUND,
	NO_LIMITS,
	NO_LIST,
	PASSED,
	SAVED,
	addLinks,
	alert,
	expectSeen,
	failedOn,
	githubLink,
	limeActions,
	limitsOf,
	list,
	listed,
	minutesField,
	news,
	oneTurn,
	openOverview,
	overviewOf,
	panel,
	rows,
	runsField,
	saveButton,
	sent,
	testButton,
	testOf,
	title,
	workedOn
} from './projects-panel';

const limits = { runs_at_one_time: 3, run_time_seconds: 1800 };
const roles = ['maintainer', 'viewer'] as const;
/** The value beside this name, as text. */
const value = (page: Page, name: string) =>
	panel(page)
		.locator('dl > div')
		.filter({ has: page.getByText(name, { exact: true }) })
		.getByRole('definition');

for (const role of roles) {
	test(`a ${role} sees only the own Projects, without Add Project`, async ({ page, server }) => {
		server.projects.all = [billing, website];
		signInAs(server, role, website);
		await page.goto(LIST);
		await expect(rows(page)).toHaveText([/^Website/]);
		await expectSeen(list(page).getByText(OWN_PROJECTS));
		await expect(addLinks(page)).toHaveCount(0);
		await expect(page.getByText(NO_ROLE)).toHaveCount(0);
		await expect(page.getByRole('main')).not.toContainText('Billing');
		expect(await limeActions(page)).toEqual([]);
		await rows(page).click();
		await expect(title(page, 'Website')).toBeVisible();
		await expect(addLinks(page)).toHaveCount(0);
		await page.goto(NEW);
		await expect(page.getByRole('heading', { level: 1, name: NOT_FOUND })).toBeVisible();
		await expect(panel(page)).toHaveCount(0);
		expect(server.refused).toBe(0);
	});

	test(`Home of a ${role} has no first steps and asks for no data`, async ({ page, server }) => {
		signInAs(server, role);
		await page.goto('/');
		await expect(page.getByText('Nothing is ready to review.')).toBeVisible();
		await expect(title(page, 'Nothing to show yet')).toBeVisible();
		await expect(page.getByText(NO_ROLE)).toHaveCount(0);
		await expect(panel(page).getByRole('link')).toHaveCount(0);
		await expect(page.getByText('First steps')).toHaveCount(0);
		await oneTurn(page);
		expect(server.refused).toBe(0);
	});

	test(`a ${role} has only Personal in Settings, and Access does not exist`, async ({
		page,
		server
	}) => {
		signInAs(server, role);
		await page.goto('/settings');
		await expect(list(page).getByRole('link')).toHaveText([/^Personal/]);
		for (const path of ['/settings/access', '/settings/github']) {
			await page.goto(path);
			await expect(page.getByRole('heading', { level: 1, name: NOT_FOUND })).toBeVisible();
		}
		await oneTurn(page);
		expect(server.refused).toBe(0);
	});
}

test('a person without a role sees no list, and the page does not ask for one', async ({
	page,
	server
}) => {
	server.projects.all = [billing];
	server.person = grace;
	await page.goto(LIST);
	await expect(page.getByText(NO_ROLE)).toBeVisible();
	await expect(rows(page).or(addLinks(page))).toHaveCount(0);
	await oneTurn(page);
	expect(server.projects.asked).toEqual([]);
});

test('the pages of the list have 25 visible Projects, and tell nothing of the hidden ones', async ({
	page,
	server
}) => {
	const own = manyProjects.filter((_, index) => index % 2 === 0).slice(0, 26);
	const hidden = projectOf(1, 'Hidden', 'acme/hidden');
	server.projects.all = [hidden, ...manyProjects];
	server.person = grace;
	for (const project of own) server.projectPeople.change(project, grace, 'viewer');
	await page.goto(LIST);
	await expect(rows(page)).toHaveCount(25);
	await expect(rows(page).first()).toContainText('Service 01');
	await expect(rows(page).nth(1)).toContainText('Service 03');
	await page.getByRole('link', { name: 'Next page' }).click();
	await expect(rows(page)).toHaveText([/^Service 51/]);
	await expect(page.getByRole('link', { name: 'Next page' })).toHaveCount(0);
	await expect(page.getByText('Hidden')).toHaveCount(0);
});

test('a list that does not load is an alert for a Viewer too, and Try again helps', async ({
	page,
	server
}) => {
	signInAs(server, 'viewer');
	server.projects.listAnswer = answers.databaseDown;
	await page.goto(LIST);
	await expect(list(page).getByRole('alert')).toHaveText(NO_LIST);
	server.projects.listAnswer = undefined;
	await list(page).getByRole('button', { name: 'Try again' }).click();
	await expect(rows(page)).toHaveText([/^Billing/]);
});

test('a Project that a person gets while the list is open comes into it', async ({
	page,
	server
}) => {
	await page.clock.install();
	server.projects.all = [billing, website];
	server.person = grace;
	await page.goto(LIST);
	await expect(page.getByText(NO_ROLE)).toBeVisible();
	server.projectPeople.change(billing, grace, 'viewer');
	await afterThirtySeconds(page);
	await expect(rows(page)).toHaveText([/^Billing/]);
	await expect(page.getByText(NO_ROLE)).toHaveCount(0);
	server.projectPeople.change(website, grace, 'maintainer');
	await afterThirtySeconds(page);
	await expect(rows(page)).toHaveText([/^Billing/, /^Website/]);
});

test('a Maintainer tests the connection and saves the limits, as an Admin does', async ({
	page,
	server
}) => {
	signInAs(server, 'maintainer');
	await openOverview(page, server);
	await expectSeen(panel(page).getByText(NO_LIMITS));
	expect(await limeActions(page)).toEqual(['Save']);
	await testButton(page).click();
	await expect.poll(() => sent(server)).toEqual([testOf(billing), testOf(billing)]);
	await expectSeen(news(page, PASSED));
	await runsField(page).fill('3');
	await minutesField(page).fill('30');
	await saveButton(page).click();
	await expectSeen(news(page, SAVED));
	expect(sent(server).at(-1)).toEqual(limitsOf(billing, 3, 1800));
	expect(server.refused).toBe(0);
});

test('a Maintainer reads why the connection fails, without the way to Settings', async ({
	page,
	server
}) => {
	signInAs(server, 'maintainer');
	server.projects.lookup = { reason: 'repository_not_reached', status: null };
	await page.goto(overviewOf(billing));
	await expect(alert(page)).toHaveText(inWords('repository_not_reached', null));
	await expect(githubLink(page)).toHaveCount(0);
	server.projects.testAnswer = answers.notConnected;
	await testButton(page).click();
	await expect(alert(page)).toHaveText(NOT_CONNECTED);
	await expect(githubLink(page)).toHaveCount(0);
	await expect(page.locator('a[href*="settings/"]')).toHaveCount(0);
});

test('a Viewer reads the last result and the limits as text, and no test runs', async ({
	page,
	server
}) => {
	server.projects.all = [{ ...billing, limits }, website];
	signInAs(server, 'viewer');
	await page.goto(overviewOf(billing));
	await expectSeen(panel(page).getByText(workedOn('24 Dec 2026, 09:12')));
	await expectSeen(value(page, 'Runs at one time').locator('..'));
	await expect(value(page, 'Runs at one time')).toHaveText('3');
	await expect(value(page, 'Minutes for each Run')).toHaveText('30');
	const repository = panel(page).getByRole('link', { name: 'acme/billing' });
	await expect(repository).toHaveAttribute('href', 'https://github.com/acme/billing');
	await expect(panel(page).getByRole('button')).toHaveCount(0);
	await expect(panel(page).locator('form, input')).toHaveCount(0);
	await expect(alert(page)).toHaveCount(0);
	expect(await limeActions(page)).toEqual([]);
	await oneTurn(page);
	expect(sent(server)).toEqual([]);
	expect(server.refused).toBe(0);
});

test('a Viewer reads why the last test failed, and that nobody set the limits', async ({
	page,
	server
}) => {
	const reason = 'repository_not_reached';
	const connection = { tested_at: billing.connection.tested_at, reason, status: 422 } as const;
	server.projects.all = [{ ...billing, connection }, website];
	signInAs(server, 'viewer');
	await page.goto(overviewOf(billing));
	await expectSeen(panel(page).getByText(failedOn('24 Dec 2026, 09:12')));
	await expectSeen(panel(page).getByText(inWords(reason, 422)));
	await expectSeen(panel(page).getByText(NO_LIMITS_YET));
	// That sentence is for a person who can save them.
	await expect(panel(page).getByText(NO_LIMITS)).toHaveCount(0);
	await expect(githubLink(page)).toHaveCount(0);
	await expect(panel(page).getByRole('button')).toHaveCount(0);
});

test('an Admin who takes the own role Admin away keeps the role in a Project', async ({
	page,
	server
}) => {
	server.projects.all = [billing, website];
	server.projectPeople.change(website, ada, 'viewer');
	server.everyone = [ada, { ...grace, is_admin: true }];
	await page.goto('/settings/access');
	const menu = page.getByRole('button', { name: /^Ada Lovelace/ });
	await expect(menu).toContainText('Admin');
	await panel(page).getByRole('button', { name: 'Remove Admin (Ada Lovelace)' }).click();
	await panel(page).getByRole('button', { name: 'Confirm (Ada Lovelace)' }).click();
	await expect(page).toHaveURL('/settings');
	await expect(menu).toContainText('Role in Projects');
	await page.getByRole('link', { name: 'Projects', exact: true }).click();
	await expect(rows(page)).toHaveText([/^Website/]);
});

test('an Admin sees each Project without a role in it, and keeps the own role after the loss of Admin', async ({
	page,
	server
}) => {
	await page.clock.install();
	server.projects.all = [billing, website];
	server.projectPeople.change(website, ada, 'viewer');
	await page.goto(LIST);
	await expect(rows(page)).toHaveCount(2);
	await expect(addLinks(page)).toHaveCount(1);
	expect(server.projects.asked).toEqual([listed]);
	server.person = { ...ada, is_admin: false };
	await afterThirtySeconds(page);
	await expect(rows(page)).toHaveText([/^Website/]);
	await expect(addLinks(page)).toHaveCount(0);
	await expect(page.getByRole('main')).not.toContainText('Billing');
});

test('an Admin who is a Viewer in the Project can still do everything there', async ({
	page,
	server
}) => {
	server.projects.all = [billing, website];
	server.projectPeople.change(website, ada, 'viewer');
	server.projectPeople.change(website, grace, 'viewer');
	await openOverview(page, server, website);
	await testButton(page).click();
	await expect.poll(() => sent(server)).toEqual([testOf(website), testOf(website)]);
	await expectSeen(news(page, PASSED));
	await runsField(page).fill('3');
	await minutesField(page).fill('30');
	await saveButton(page).click();
	await expectSeen(news(page, SAVED));
	expect(sent(server).at(-1)).toEqual(limitsOf(website, 3, 1800));

	await tabs(page).nth(1).click();
	await expect(members(page)).toHaveCount(2);
	await expect(searchField(page)).toBeVisible();
	await button(page, 'Make Maintainer', grace).click();
	await button(page, 'Confirm', grace).click();
	await expect(member(page, grace).getByText('Maintainer', { exact: true })).toBeVisible();
	expect(changes(server)).toEqual([changeOf(grace, { role: 'maintainer' }, website)]);
});

test('an address with the ID in capital letters opens the Project of a Viewer', async ({
	page,
	server
}) => {
	signInAs(server, 'viewer');
	await page.goto(overviewOf({ ...billing, id: billing.id.toUpperCase() }));
	await expect(title(page, 'Billing')).toBeVisible();
	await expect(rows(page)).toHaveAttribute('aria-current', 'true');
});
