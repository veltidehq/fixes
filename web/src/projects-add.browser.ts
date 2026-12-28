// Browser tests: the form for a new Project, each reason for which Fixes saves nothing, and the way to the new Project.
import type { Page } from '@playwright/test';
import { type Answer, answers, expect, held, people, test } from './built-interface';
import { type Failure, billing } from './built-projects';
import { connectedByMarta, inWords } from './github-panel';
import {
	ADDING,
	LIST,
	NEW,
	NOT_ADDED,
	NOT_CONNECTED,
	NOT_FOUND,
	NOT_READABLE,
	NO_LIMITS,
	TAKEN,
	addButton,
	addOf,
	alert,
	expectSeen,
	githubLink,
	limeActions,
	nameField,
	news,
	oneTurn,
	overviewOf,
	repositoryField,
	rows,
	sent,
	testOf,
	title,
	useStoppedClock
} from './projects-panel';

async function fill(page: Page, name = 'Billing', repository = 'acme/billing') {
	await page.goto(NEW);
	await nameField(page).fill(name);
	await repositoryField(page).fill(repository);
}

async function expectValues(page: Page, name = 'Billing', repository = 'acme/billing') {
	await expect(nameField(page)).toHaveValue(name);
	await expect(repositoryField(page)).toHaveValue(repository);
}

test('an add leads to the Overview of the new Project, which is in the list and is tested', async ({
	page,
	server
}) => {
	await fill(page, ' Billing ', ' acme/billing ');
	expect(await limeActions(page)).toEqual(['Add Project']);
	const answer = held(server.projects.sendAdd);
	server.projects.addAnswer = answer.answer;
	await page.keyboard.press('Enter');
	await expectSeen(news(page, ADDING));
	await expect(addButton(page)).toHaveAttribute('aria-disabled', 'true');
	// A second Enter sends no second request.
	await page.keyboard.press('Enter');
	await oneTurn(page);
	expect(sent(server)).toEqual([addOf(' Billing ', ' acme/billing ')]);
	answer.release();
	await expect(page).toHaveURL(overviewOf(billing));
	await expect(title(page, 'Billing')).toBeFocused();
	await expect(rows(page)).toHaveCount(1);
	await expect(rows(page)).toContainText('acme/billing');
	await expectSeen(page.getByText(NO_LIMITS));
	await expect.poll(() => sent(server)).toHaveLength(2);
	expect(sent(server)[1]).toEqual(testOf(billing));
	// Back opens the form again, and not the answer to an add.
	await page.goBack();
	await expect(page).toHaveURL(NEW);
	await expectValues(page, '', '');
});

test('the browser asks for each empty field, and Fixes gets no request', async ({
	page,
	server
}) => {
	await page.goto(NEW);
	await addButton(page).click();
	await expect(nameField(page)).toBeFocused();
	await nameField(page).fill('Billing');
	await addButton(page).click();
	await expect(repositoryField(page)).toBeFocused();
	expect(sent(server)).toEqual([]);
});

test('the field Repository suggests what the App reaches, and works before and without that', async ({
	page,
	server
}) => {
	server.github.connection = connectedByMarta;
	const answer = held(server.github.sendTest);
	server.github.testAnswer = answer.answer;
	await fill(page);
	const suggestions = page.locator('datalist option');
	await expect(suggestions).toHaveCount(0);
	answer.release();
	await expect(suggestions).toHaveCount(2);
	const values = await suggestions.evaluateAll((all) =>
		all.map((one) => (one as HTMLOptionElement).value)
	);
	expect(values).toEqual(['acme/billing', 'acme/website']);
	const list = await repositoryField(page).getAttribute('list');
	await expect(page.locator('datalist')).toHaveAttribute('id', list ?? '');
	await expectValues(page);

	// A test that fails is no alert here, because the person did not ask for one.
	server.github.testAnswer = answers.notConnected;
	await fill(page);
	await oneTurn(page);
	await expect(alert(page)).toHaveCount(0);
	await addButton(page).click();
	await expect(page).toHaveURL(overviewOf(billing));
});

const failures: Failure[] = [
	{ reason: 'no_answer_in_time', status: null },
	{ reason: 'certificate_or_tls', status: null },
	{ reason: 'no_connection', status: null },
	{ reason: 'redirect', status: 302 },
	{ reason: 'key_refused', status: 401 },
	{ reason: 'not_found', status: 404 },
	{ reason: 'too_many_requests', status: 429 },
	{ reason: 'request_refused', status: 403 },
	{ reason: 'github_failed', status: 503 },
	{ reason: 'answer_not_readable', status: 200 },
	{ reason: 'permissions_missing', status: 200 },
	{ reason: 'token_too_wide', status: 201 },
	{ reason: 'app_suspended', status: null },
	{ reason: 'repository_not_reached', status: null },
	{ reason: 'repository_not_reached', status: 422 }
];

for (const { reason, status } of failures) {
	test(`an add that fails with ${String(reason)} and the status ${String(status)} shows it, and the values stay`, async ({
		page,
		server
	}) => {
		if (reason === null) throw new Error('a pass is no failure');
		server.projects.lookup = { reason, status };
		await fill(page);
		await addButton(page).click();
		await expect(alert(page)).toHaveText(inWords(reason, status));
		await expectSeen(alert(page));
		await expect(alert(page)).not.toHaveCSS('position', 'fixed');
		await expect(news(page, ADDING)).toHaveCount(0);
		await expect(page).toHaveURL(NEW);
		await expectValues(page);
		await expect(addButton(page)).toBeFocused();
		await expect(githubLink(page)).toHaveCount(reason === 'repository_not_reached' ? 1 : 0);
		// The same values pass when GitHub works.
		server.projects.lookup = { reason: null, status: null };
		await addButton(page).click();
		await expect(page).toHaveURL(overviewOf(billing));
	});
}

test('a repository with a Project says so, and the list then shows that Project', async ({
	page,
	server
}) => {
	await fill(page, 'Again');
	await expect(page.getByText('There are no Projects yet.')).toBeVisible();
	// Another Admin added it in the meantime.
	server.projects.all = [billing];
	await addButton(page).click();
	await expect(alert(page)).toHaveText(TAKEN);
	await expect(rows(page)).toContainText(['Billing']);
	await expectValues(page, 'Again');
	await expect(githubLink(page)).toHaveCount(0);
});

test('an add whose answer got lost can be sent again, and then names the Project', async ({
	page,
	server
}) => {
	server.projects.addAnswer = async (route) => {
		// The server saves the Project, and the page gets nothing of it.
		server.projects.all = [billing];
		await route.abort('connectionreset');
	};
	await fill(page);
	await addButton(page).click();
	await expect(alert(page)).toHaveText(NOT_ADDED);
	server.projects.addAnswer = undefined;
	await addButton(page).click();
	await expect(alert(page)).toHaveText(TAKEN);
	await expect(rows(page)).toHaveCount(1);
});

test('values that Fixes refuses stay in the form', async ({ page }) => {
	await fill(page, 'Billing', 'https://github.com/acme/billing');
	await addButton(page).click();
	await expect(alert(page)).toHaveText(NOT_READABLE);
	await expectValues(page, 'Billing', 'https://github.com/acme/billing');
});

test('without an App that Fixes can use, the form leads to the panel GitHub', async ({
	page,
	server
}) => {
	server.projects.addAnswer = answers.notConnected;
	await fill(page);
	await addButton(page).click();
	await expect(alert(page)).toHaveText(NOT_CONNECTED);
	await githubLink(page).click();
	await expect(page).toHaveURL('/settings/github');
});

const passWithoutProject: Answer = (route) =>
	route.fulfill({ json: { project: null, reason: null, status: null } });

const withOddId: Answer = (route) => {
	const project = { ...billing, id: 'x/../y' };
	return route.fulfill({ json: { project, reason: null, status: null } });
};

for (const { name, answer } of [
	{ name: 'a database that does not answer', answer: answers.databaseDown },
	{ name: 'a page of a proxy', answer: answers.proxyPage },
	{ name: 'an answer of another program', answer: answers.otherProgram },
	{ name: 'a pass without a Project', answer: passWithoutProject },
	{ name: 'an ID that changes an address', answer: withOddId }
]) {
	test(`${name} is an alert, and the values stay`, async ({ page, server }) => {
		server.projects.addAnswer = answer;
		await fill(page);
		await addButton(page).click();
		await expect(alert(page)).toHaveText(NOT_ADDED);
		await expect(page).toHaveURL(NEW);
		await expectValues(page);
	});
}

test('no answer from Fixes in 40 s ends the add', async ({ page, server }) => {
	await useStoppedClock(page);
	server.projects.addAnswer = answers.silence;
	await fill(page);
	await addButton(page).click();
	await expectSeen(news(page, ADDING));
	await expect.poll(() => sent(server)).toHaveLength(1);
	await page.clock.fastForward(39_999);
	await expectSeen(news(page, ADDING));
	await page.clock.fastForward(1);
	await expect(alert(page)).toHaveText(NOT_ADDED);
});

test('a role that is lost during the add closes the form', async ({ page, server }) => {
	server.projects.addAnswer = (route) => {
		server.person = { ...people.admin, is_admin: false };
		return answers.forbidden(route);
	};
	await fill(page);
	await addButton(page).click();
	await expect(page.getByRole('heading', { level: 1, name: NOT_FOUND })).toBeFocused();
});

test('a person who leaves the form stays there, and the list gets the new Project', async ({
	page,
	server
}) => {
	const answer = held(server.projects.sendAdd);
	server.projects.addAnswer = answer.answer;
	await fill(page);
	await addButton(page).click();
	await expect.poll(() => sent(server)).toHaveLength(1);
	await page
		.getByRole('navigation', { name: 'Main' })
		.getByRole('link', { name: 'Projects' })
		.click();
	await expect(page).toHaveURL(LIST);
	answer.release();
	await expect(rows(page)).toHaveCount(1);
	await expect(page).toHaveURL(LIST);
});
