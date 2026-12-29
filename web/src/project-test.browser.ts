// Browser tests: the Overview of a Project and its connection test, which runs one time by itself.
import { type Answer, answers, expect, held, people, test } from './built-interface';
import { billing, website } from './built-projects';
import { inWords } from './github-panel';
import { part, tabs } from './project-people-panel';
import {
	NOT_CONNECTED,
	NOT_FOUND,
	NOT_TESTED,
	NO_PROJECT,
	PASSED,
	TEST_RUNS,
	alert,
	expectSeen,
	failedOn,
	githubLink,
	news,
	oneTurn,
	openOverview,
	overviewOf,
	panel,
	rows,
	sent,
	testButton,
	testOf,
	title,
	useStoppedClock,
	workedOn
} from './projects-panel';

const BEFORE = '24 Dec 2026, 09:12';
const AFTER = '24 Dec 2026, 10:30';

test('the Overview tests the connection one time by itself, and shows the pass and its time', async ({
	page,
	server
}) => {
	server.projects.all = [billing];
	const answer = held(server.projects.sendTest);
	server.projects.testAnswer = answer.answer;
	await page.goto(overviewOf(billing));
	await expect(page).toHaveTitle('Billing · Fixes');
	await expectSeen(news(page, TEST_RUNS));
	await expectSeen(panel(page).getByText(workedOn(BEFORE)));
	const repository = panel(page).getByRole('link', { name: 'acme/billing' });
	await expect(repository).toHaveAttribute('href', 'https://github.com/acme/billing');
	await expect(testButton(page)).toHaveAttribute('aria-disabled', 'true');
	answer.release();
	await expectSeen(news(page, PASSED));
	await expectSeen(panel(page).getByText(workedOn(AFTER)));
	// The row of the list has the new time too.
	await expect(rows(page)).toContainText(workedOn(AFTER));
	await expect(alert(page)).toHaveCount(0);
	await oneTurn(page);
	expect(sent(server)).toEqual([testOf(billing)]);

	await testButton(page).click();
	await expect.poll(() => sent(server)).toHaveLength(2);
	await expectSeen(news(page, PASSED));
	await expect(testButton(page)).toBeFocused();
});

test('a renamed or moved repository shows its new name, here and in the list', async ({
	page,
	server
}) => {
	await openOverview(page, server);
	server.projects.renamed = 'beta/payments';
	await testButton(page).click();
	const repository = panel(page).getByRole('link', { name: 'beta/payments' });
	await expect(repository).toHaveAttribute('href', 'https://github.com/beta/payments');
	await expect(rows(page)).toContainText('beta/payments');
	await expect(title(page, 'Billing')).toBeVisible();
	await expect(page).toHaveURL(overviewOf(billing));
});

for (const { reason, status, leads } of [
	{ reason: 'repository_not_reached', status: null, leads: 1 },
	{ reason: 'repository_not_reached', status: 422, leads: 1 },
	{ reason: 'app_suspended', status: null, leads: 0 },
	{ reason: 'permissions_missing', status: 200, leads: 0 },
	{ reason: 'github_failed', status: 503, leads: 0 }
] as const) {
	test(`a test that fails with ${reason} and the status ${String(status)} says so, and Test again can pass`, async ({
		page,
		server
	}) => {
		server.projects.all = [billing];
		server.projects.lookup = { reason, status };
		await page.goto(overviewOf(billing));
		await expect(alert(page)).toHaveText(inWords(reason, status));
		await expectSeen(alert(page));
		await expectSeen(panel(page).getByText(failedOn(AFTER)));
		await expect(rows(page)).toContainText(failedOn(AFTER));
		await expect(news(page, PASSED)).toHaveCount(0);
		await expect(githubLink(page)).toHaveCount(leads);
		server.projects.lookup = { reason: null, status: null };
		await testButton(page).click();
		await expectSeen(news(page, PASSED));
		await expect(alert(page)).toHaveCount(0);
		await expect(githubLink(page)).toHaveCount(0);
		await expect(rows(page)).toContainText(workedOn(AFTER));
	});
}

const withOddReason: Answer = (route) => {
	const connection = { ...billing.connection, reason: 'bad_weather' };
	return route.fulfill({ json: { ...billing, connection } });
};

for (const { name, answer, words, leads } of [
	{ name: 'no App', answer: answers.notConnected, words: NOT_CONNECTED, leads: 1 },
	{ name: 'no database', answer: answers.databaseDown, words: NOT_TESTED, leads: 0 },
	{ name: 'no connection', answer: answers.networkError, words: NOT_TESTED, leads: 0 },
	{ name: 'a page of a proxy', answer: answers.proxyPage, words: NOT_TESTED, leads: 0 },
	{
		name: 'an answer of another program',
		answer: answers.otherProgram,
		words: NOT_TESTED,
		leads: 0
	}
]) {
	test(`${name} at the test is an alert, and the last result stays`, async ({ page, server }) => {
		server.projects.all = [billing];
		server.projects.testAnswer = answer;
		await page.goto(overviewOf(billing));
		await expect(alert(page)).toHaveText(words);
		await expect(githubLink(page)).toHaveCount(leads);
		await expectSeen(panel(page).getByText(workedOn(BEFORE)));
		server.projects.testAnswer = undefined;
		await testButton(page).click();
		await expectSeen(news(page, PASSED));
	});
}

test('a reason that the page does not know is a failure', async ({ page, server }) => {
	server.projects.all = [billing];
	server.projects.testAnswer = withOddReason;
	await page.goto(overviewOf(billing));
	await expect(alert(page)).toHaveText(
		'GitHub failed with a reason that this page does not know. Reload the page.'
	);
	await expect(news(page, PASSED)).toHaveCount(0);
	await expectSeen(panel(page).getByText(failedOn(BEFORE)));
});

test('no answer from Fixes in 40 s ends the test', async ({ page, server }) => {
	await useStoppedClock(page);
	server.projects.all = [billing];
	server.projects.testAnswer = answers.silence;
	await page.goto(overviewOf(billing));
	await expectSeen(news(page, TEST_RUNS));
	await expect.poll(() => sent(server)).toHaveLength(1);
	await page.clock.fastForward(39_999);
	await expectSeen(news(page, TEST_RUNS));
	await page.clock.fastForward(1);
	await expect(alert(page)).toHaveText(NOT_TESTED);
});

test('a Project that does not load shows an alert, and Try again helps', async ({
	page,
	server
}) => {
	server.projects.all = [billing];
	server.projects.readAnswer = answers.databaseDown;
	await page.goto(overviewOf(billing));
	await expect(alert(page)).toHaveText(NO_PROJECT);
	// The list knows the name already.
	await expect(title(page, 'Billing')).toBeVisible();
	expect(sent(server)).toEqual([]);
	server.projects.readAnswer = undefined;
	await panel(page)
		.getByRole('button', { name: /^Try again/ })
		.click();
	await expectSeen(news(page, PASSED));
});

test('the role that is lost at a test closes the page, also when the answer is "not found"', async ({
	page,
	server
}) => {
	await openOverview(page, server);
	server.person = { ...people.admin, is_admin: false };
	await testButton(page).click();
	await expect(page.getByRole('heading', { level: 1, name: NOT_FOUND })).toBeFocused();
	await expect(page.getByRole('main')).not.toContainText('Billing');
	// The page also knows now that the person has no role.
	await expect(page.getByRole('button', { name: /No role/ })).toBeVisible();
});

test('an answer about one Project does not come into the page of another one', async ({
	page,
	server
}) => {
	server.projects.all = [billing, website];
	const answer = held(server.projects.sendTest);
	server.projects.testAnswer = answer.answer;
	server.projects.lookup = { reason: 'github_failed', status: 500 };
	await page.goto(overviewOf(billing));
	await expectSeen(news(page, TEST_RUNS));
	server.projects.testAnswer = async (route) => {
		await route.fulfill({ json: website });
	};
	await rows(page).nth(1).click();
	await expect(title(page, 'Website')).toBeVisible();
	await expectSeen(news(page, PASSED));
	answer.release();
	// The list gets the result of the earlier page, and this page does not.
	await expect(rows(page).nth(0)).toContainText(failedOn(AFTER));
	await expect(alert(page)).toHaveCount(0);
	await expect(title(page, 'Website')).toBeVisible();
	await expect(panel(page)).toContainText('acme/website');
});

test('a look at the tab People starts no second test, and its result is there after it', async ({
	page,
	server
}) => {
	server.projects.all = [billing];
	const answer = held(server.projects.sendTest);
	server.projects.testAnswer = answer.answer;
	server.projects.lookup = { reason: 'github_failed', status: 503 };
	await page.goto(overviewOf(billing));
	await expectSeen(news(page, TEST_RUNS));
	await tabs(page).nth(1).click();
	await expect(part(page, 'People')).toBeVisible();
	await tabs(page).nth(0).click();
	await expectSeen(news(page, TEST_RUNS));
	await tabs(page).nth(1).click();
	await expect(part(page, 'People')).toBeVisible();
	answer.release();
	await expect(rows(page)).toContainText(failedOn(AFTER));
	await tabs(page).nth(0).click();
	await expect(alert(page)).toHaveText(inWords('github_failed', 503));
	await oneTurn(page);
	expect(sent(server)).toEqual([testOf(billing)]);
});
