// Browser tests: the connection test in the panel GitHub, which runs by itself, and each of its results.
import type { TestReason } from './built-github';
import { type Answer, answers, expect, held, test } from './built-interface';
import {
	GONE,
	NOT_CONNECTED,
	NOT_TESTED,
	PASSED,
	PATH,
	REASONS,
	TESTING,
	TEST_RUNS,
	address,
	alert,
	appLink,
	connectedByMarta,
	expectSeen,
	failedTest,
	inWords,
	installLink,
	limeActions,
	moreButton,
	news,
	oneTurn,
	openConnected,
	organisation,
	panel,
	reachable,
	read,
	repositories,
	status,
	testButton,
	tested,
	useStoppedClock
} from './github-panel';

test('the test runs one time by itself with a band, and then the panel shows the pass and Test again', async ({
	page,
	server
}) => {
	server.github.connection = connectedByMarta;
	const answer = held(server.github.sendTest);
	server.github.testAnswer = answer.answer;
	await page.goto(PATH);
	await expectSeen(news(page, TEST_RUNS));
	// The App does not wait for the test.
	await expectSeen(appLink(page));
	await expect(news(page, PASSED)).toHaveCount(0);
	await expect(installLink(page)).toHaveCount(0);
	await expect(alert(page)).toHaveCount(0);
	await expect.poll(() => server.github.asked).toEqual([read, tested]);

	answer.release();
	await expectSeen(news(page, PASSED));
	await expect(news(page, TEST_RUNS)).toHaveCount(0);
	await expect(testButton(page)).toHaveText('Test again');
	await expect(testButton(page)).not.toHaveAttribute('aria-disabled', 'true');
	await expect(repositories(page)).toHaveText(['acme/billing', 'acme/website']);
	await expect(alert(page)).toHaveCount(0);
	await expect(status(page, PASSED)).not.toHaveCSS('position', 'fixed');
	await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
	// The Admin did nothing yet, so the test leaves the focus where it is.
	await expect(page.locator('body')).toBeFocused();
	await oneTurn(page);
	expect(server.github.asked).toEqual([read, tested]);
});

test('Test again sends one more test, keeps the focus, and does nothing while the test runs', async ({
	page,
	server
}) => {
	await openConnected(page, server);
	const answer = held(server.github.sendTest);
	server.github.testAnswer = answer.answer;
	server.github.testResult = reachable(3);
	await testButton(page).click();
	await expectSeen(news(page, TEST_RUNS));
	await expect(testButton(page)).toHaveText(TESTING);
	await expect(testButton(page)).toHaveAttribute('aria-disabled', 'true');
	await expect(testButton(page)).toBeFocused();
	await expect(news(page, PASSED)).toHaveCount(0);
	await expect.poll(() => server.github.asked).toEqual([read, tested, tested]);
	await page.keyboard.press('Enter');
	await oneTurn(page);
	expect(server.github.asked).toEqual([read, tested, tested]);
	answer.release();
	await expectSeen(news(page, PASSED));
	await expect(repositories(page)).toHaveCount(3);
	await expect(testButton(page)).toHaveText('Test again');
	await expect(testButton(page)).toBeFocused();
	expect(server.github.asked).toEqual([read, tested, tested]);
});

/** Each reason of the real server, with a status that GitHub can have. */
const failures: { reason: TestReason; status: number | null }[] = [
	{ reason: 'no_answer_in_time', status: null },
	{ reason: 'certificate_or_tls', status: null },
	{ reason: 'no_connection', status: null },
	{ reason: 'redirect', status: 302 },
	{ reason: 'key_refused', status: 401 },
	{ reason: 'not_found', status: 404 },
	{ reason: 'too_many_requests', status: 429 },
	{ reason: 'request_refused', status: 422 },
	{ reason: 'github_failed', status: 503 },
	{ reason: 'answer_not_readable', status: 200 },
	{ reason: 'permissions_missing', status: 200 },
	{ reason: 'token_too_wide', status: 201 }
];

test('each reason has a sentence of its own', () => {
	const sentences = Object.values(REASONS);
	expect(sentences).toHaveLength(15);
	expect(new Set(sentences).size).toBe(15);
	expect(new Set(failures.map(({ reason }) => reason)).size).toBe(12);
});

for (const { reason, status } of failures) {
	test(`a GitHub test that fails with ${reason} and the status ${String(status)} shows its reason in words`, async ({
		page,
		server
	}) => {
		server.github.connection = connectedByMarta;
		server.github.testResult = failedTest(reason, status);
		await page.goto(PATH);
		await expect(alert(page)).toHaveText(inWords(reason, status));
		await expectSeen(alert(page));
		await expect(alert(page)).not.toHaveCSS('position', 'fixed');
		await expect(testButton(page)).toHaveText('Test again');
		await expect(news(page, TEST_RUNS)).toHaveCount(0);
		await expect(news(page, PASSED)).toHaveCount(0);
		await expectSeen(appLink(page));
		// Fixes does not know the repositories, so the page does not say that there are none.
		await expect(installLink(page)).toHaveCount(0);
		// Only with these two, the App or its key is gone at GitHub, and a new App helps.
		const isGone = ['key_refused', 'not_found'].includes(reason);
		await expect(panel(page).getByText(GONE)).toHaveCount(isGone ? 1 : 0);
		if (isGone) await expectSeen(panel(page).getByText(GONE));
		await expect(address(page)).toHaveCount(isGone ? 1 : 0);
		expect(await limeActions(page)).toEqual(isGone ? ['Continue'] : []);
		await oneTurn(page);
		expect(server.github.asked).toEqual([read, tested]);
	});
}

test('a failure after a pass takes the old pass and its repositories away', async ({
	page,
	server
}) => {
	await openConnected(page, server);
	await expect(repositories(page)).toHaveCount(2);
	server.github.testResult = failedTest('github_failed', 503);
	await testButton(page).click();
	await expect(alert(page)).toHaveText(inWords('github_failed', 503));
	await expect(news(page, PASSED)).toHaveCount(0);
	await expect(repositories(page)).toHaveCount(0);
});

test('Test again takes the old alert away while it runs, and says a second equal failure again', async ({
	page,
	server
}) => {
	server.github.connection = connectedByMarta;
	server.github.testResult = failedTest('github_failed', 500);
	await page.goto(PATH);
	await expect(alert(page)).toHaveText(inWords('github_failed', 500));
	const announced = await alert(page).elementHandle();
	const answer = held(server.github.sendTest);
	server.github.testAnswer = answer.answer;
	await testButton(page).focus();
	await page.keyboard.press('Enter');
	await expectSeen(news(page, TEST_RUNS));
	await expect(alert(page)).toHaveCount(0);
	answer.release();
	await expect(alert(page)).toHaveText(inWords('github_failed', 500));
	// A screen reader says an alert again only when it is a new element.
	expect(await announced?.evaluate((element) => element.isConnected)).toBe(false);
	await expect(testButton(page)).toBeFocused();
	expect(server.github.asked).toEqual([read, tested, tested]);
});

test('Test again keeps the entered values of a new App when GitHub still refuses the key', async ({
	page,
	server
}) => {
	server.github.connection = connectedByMarta;
	server.github.testResult = failedTest('key_refused', 401);
	await page.goto(PATH);
	await address(page).fill('https://git.example');
	await organisation(page).fill('acme');
	const answer = held(server.github.sendTest);
	server.github.testAnswer = answer.answer;
	await testButton(page).click();
	await expectSeen(news(page, TEST_RUNS));
	await expect(address(page)).toHaveValue('https://git.example');
	answer.release();
	await expect(alert(page)).toHaveText(inWords('key_refused', 401));
	await expect(address(page)).toHaveValue('https://git.example');
	await expect(organisation(page)).toHaveValue('acme');
	// After a pass, a lime Continue beside the working App would replace it.
	server.github.testResult = reachable(1);
	await testButton(page).click();
	await expectSeen(news(page, PASSED));
	await expect(address(page)).toHaveCount(0);
	await expect(panel(page).getByText(GONE)).toHaveCount(0);
	expect(await limeActions(page)).toEqual([]);
});

test('Test again shows only the first 25 repositories again', async ({ page, server }) => {
	server.github.testResult = reachable(30);
	await openConnected(page, server);
	await moreButton(page).click();
	await expect(repositories(page)).toHaveCount(30);
	await testButton(page).click();
	await expectSeen(news(page, PASSED));
	await expect(repositories(page)).toHaveCount(25);
	await expect(moreButton(page)).toBeVisible();
});

/** A good answer that has another value in one field. */
const withField = (field: string, value: unknown): Answer => {
	return (route) => route.fulfill({ json: { ...reachable(1), [field]: value } });
};

for (const { name, answer, words } of [
	{ name: 'no App that Fixes can use', answer: answers.notConnected, words: NOT_CONNECTED },
	{ name: 'a database that does not answer', answer: answers.databaseDown, words: NOT_TESTED },
	{ name: 'no connection to Fixes', answer: answers.networkError, words: NOT_TESTED },
	{ name: 'a page of a proxy', answer: answers.proxyPage, words: NOT_TESTED },
	{ name: 'an answer of another program', answer: answers.otherProgram, words: NOT_TESTED },
	{
		name: 'a reason that the page does not know',
		answer: withField('reason', 'new_reason'),
		words: NOT_TESTED
	},
	{ name: 'no reason', answer: withField('reason', undefined), words: NOT_TESTED },
	{ name: 'a status that is no number', answer: withField('status', '200'), words: NOT_TESTED },
	{ name: 'no repositories', answer: withField('repositories', undefined), words: NOT_TESTED },
	{
		name: 'a repository without a name',
		answer: withField('repositories', [7]),
		words: NOT_TESTED
	},
	{ name: 'no count', answer: withField('repository_count', undefined), words: NOT_TESTED },
	{
		name: 'no suspended accounts',
		answer: withField('suspended_accounts', undefined),
		words: NOT_TESTED
	}
]) {
	test(`${name} in the answer to the test shows an alert, and Test again tries again`, async ({
		page,
		server
	}) => {
		server.github.connection = connectedByMarta;
		server.github.testAnswer = answer;
		await page.goto(PATH);
		await expect(alert(page)).toHaveText(words);
		await expectSeen(alert(page));
		await expect(news(page, TEST_RUNS)).toHaveCount(0);
		await expect(news(page, PASSED)).toHaveCount(0);
		await expect(installLink(page)).toHaveCount(0);
		await expectSeen(appLink(page));
		server.github.testAnswer = undefined;
		await testButton(page).click();
		await expectSeen(news(page, PASSED));
		await expect(alert(page)).toHaveCount(0);
		await expect(testButton(page)).toBeFocused();
		expect(server.github.asked).toEqual([read, tested, tested]);
	});
}

test('a result that Fixes sends just before 40 s still shows', async ({ page, server }) => {
	await useStoppedClock(page);
	server.github.connection = connectedByMarta;
	const answer = held(server.github.sendTest);
	server.github.testAnswer = answer.answer;
	await page.goto(PATH);
	await expectSeen(news(page, TEST_RUNS));
	await expect.poll(() => server.github.asked).toEqual([read, tested]);
	await page.clock.fastForward(39_999);
	await expectSeen(news(page, TEST_RUNS));
	answer.release();
	await expectSeen(news(page, PASSED));
	await expect(alert(page)).toHaveCount(0);
	expect(server.github.asked).toEqual([read, tested]);
});

test('no answer from Fixes in 40 s ends the test with an alert', async ({ page, server }) => {
	await useStoppedClock(page);
	server.github.connection = connectedByMarta;
	server.github.testAnswer = answers.silence;
	await page.goto(PATH);
	await expectSeen(news(page, TEST_RUNS));
	await expect.poll(() => server.github.asked).toEqual([read, tested]);
	await page.clock.fastForward(40_000);
	await expect(alert(page)).toHaveText(NOT_TESTED);
	await expect(news(page, TEST_RUNS)).toHaveCount(0);
	await expect(testButton(page)).toHaveText('Test again');
	await page.clock.resume();
	await oneTurn(page);
	expect(server.github.asked).toEqual([read, tested]);
});
