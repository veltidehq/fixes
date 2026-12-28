// Browser tests: the return page of GitHub when Fixes gets no App, and what the person can do then.
import type { AppReason } from './built-github';
import { type Answer, answers, expect, held, test } from './built-interface';
import {
	CODE,
	DELETE_APP,
	NOT_CONFIRMED,
	PATH,
	REGISTRATION_UNKNOWN,
	RETURN_NOT_READABLE,
	RETURN_RUNS,
	STATE,
	address,
	alert,
	appLink,
	appOf,
	connectedByMarta,
	continueButton,
	expectNoCode,
	expectSeen,
	failedTest,
	inWords,
	news,
	oneTurn,
	returnPath,
	sent,
	startAgain,
	startRegistration,
	tested,
	title,
	tryAgain
} from './github-panel';

const returned = appOf({ code: CODE, state: STATE });

/** The answer of a newer server. */
const newReason: Answer = (route) =>
	route.fulfill({ json: { connection: null, reason: 'new_reason', status: null } });

const withoutStatus: Answer = (route) =>
	route.fulfill({ json: { connection: null, reason: 'github_failed' } });

/** The failures of GitHub before it gave the App, so the same code can still be good. */
const repeatable: { reason: AppReason; status: number | null }[] = [
	{ reason: 'no_answer_in_time', status: null },
	{ reason: 'certificate_or_tls', status: null },
	{ reason: 'no_connection', status: null },
	{ reason: 'redirect', status: 302 },
	{ reason: 'key_refused', status: 401 },
	{ reason: 'not_found', status: 404 },
	{ reason: 'too_many_requests', status: 429 },
	{ reason: 'request_refused', status: 422 },
	{ reason: 'github_failed', status: 503 }
];

for (const { reason, status } of repeatable) {
	test(`a return that fails with ${reason} shows the reason, and Try again sends the same code again`, async ({
		page,
		server
	}) => {
		startRegistration(server);
		server.github.appResult = { reason, status };
		await page.goto(returnPath());
		await expect(alert(page)).toHaveText(inWords(reason, status));
		await expectSeen(alert(page));
		await expect(news(page, RETURN_RUNS)).toHaveCount(0);
		await expect(title(page)).toBeVisible();
		// The page keeps the code only in its memory.
		await expectNoCode(page);
		expect(sent(server)).toEqual([returned]);

		server.github.appResult = { reason: null, status: null };
		await tryAgain(page).click();
		await expect(page).toHaveURL(PATH);
		await expectSeen(appLink(page));
		await expect(title(page)).toBeFocused();
		await expect(alert(page)).toHaveCount(0);
		await expectNoCode(page);
		await expect.poll(() => sent(server)).toEqual([returned, returned, tested]);
	});
}

test('after a failed return, Back does not open the address with the code again', async ({
	page,
	server
}) => {
	startRegistration(server);
	server.github.appResult = { reason: 'github_failed', status: 503 };
	await page.goto('/settings/personal');
	const personal = page.getByRole('heading', { level: 2, name: 'Personal' });
	await expect(personal).toBeVisible();
	await page.goto(returnPath());
	await expect(alert(page)).toHaveText(inWords('github_failed', 503));
	await expectNoCode(page);
	await page.goBack();
	await expect(page).toHaveURL('/settings/personal');
	await expect(personal).toBeVisible();
	await expectNoCode(page);
	await oneTurn(page);
	expect(sent(server)).toEqual([returned]);
});

for (const { reason, status } of [
	{ reason: 'answer_not_readable', status: 201 },
	{ reason: 'permissions_missing', status: 201 },
	{ reason: 'not_saved', status: null }
] as const) {
	test(`after ${reason}, the page says to delete the new App at GitHub and start again, without Try again`, async ({
		page,
		server
	}) => {
		startRegistration(server);
		server.github.appResult = { reason, status };
		await page.goto(returnPath());
		await expect(alert(page)).toHaveText(`${inWords(reason, status)} ${DELETE_APP}`);
		await expectSeen(alert(page));
		await expect(alert(page)).not.toHaveCSS('position', 'fixed');
		await expect(tryAgain(page)).toHaveCount(0);
		await expectNoCode(page);
		await startAgain(page).click();
		await expect(page).toHaveURL(PATH);
		await expect(address(page)).toBeVisible();
		await expect(alert(page)).toHaveCount(0);
		await oneTurn(page);
		expect(sent(server)).toEqual([returned]);
	});
}

test('a registration that Fixes does not know leads to the App, when Fixes has one', async ({
	page,
	server
}) => {
	// As after a reload during the wait: the first request connected the App.
	server.github.connection = connectedByMarta;
	await page.goto(returnPath());
	await expect(page).toHaveURL(PATH);
	await expectSeen(appLink(page));
	await expect(alert(page)).toHaveCount(0);
	await expectNoCode(page);
	await expect.poll(() => sent(server)).toEqual([returned, tested]);
});

test('a registration that Fixes does not know shows its alert, when the key of the App does not open', async ({
	page,
	server
}) => {
	// Only an older App can have such a key, so the new one is not connected.
	server.github.connection = { ...connectedByMarta, is_key_usable: false };
	await page.goto(returnPath());
	await expect(alert(page)).toHaveText(REGISTRATION_UNKNOWN);
	await expect(startAgain(page)).toBeVisible();
	await expectNoCode(page);
	expect(sent(server)).toEqual([returned]);
});

test('a registration that Fixes does not know shows its alert, when Fixes still has the App that it replaces', async ({
	page,
	server
}) => {
	// Somebody deleted this App at GitHub, but Fixes can still open its key.
	server.github.connection = connectedByMarta;
	server.github.testResult = failedTest('not_found', 404);
	await page.goto(PATH);
	await continueButton(page).click();
	await expect(page).toHaveURL(/\/form$/);
	// The person came back after more than one hour.
	server.github.registrations.clear();
	await page.goto(returnPath());
	await expect(alert(page)).toHaveText(REGISTRATION_UNKNOWN);
	await expect(startAgain(page)).toBeVisible();
	await expectNoCode(page);

	// Another App is the new one, for example after a reload during the wait.
	server.github.connection = { ...connectedByMarta, connected_at: server.github.now };
	await page.goto(returnPath());
	await expect(page).toHaveURL(PATH);
	await expectSeen(appLink(page));
	await expect(title(page)).toBeFocused();
	await expectNoCode(page);
});

for (const { name, code, words } of [
	{ name: 'a registration that Fixes does not know', code: CODE, words: REGISTRATION_UNKNOWN },
	{ name: 'a code with another sign', code: 'a.code/of..GitHub', words: RETURN_NOT_READABLE }
]) {
	test(`${name}, without an App, shows an alert and a way to start again`, async ({
		page,
		server
	}) => {
		await page.goto(returnPath(code));
		await expect(alert(page)).toHaveText(words);
		await expectSeen(alert(page));
		await expect(alert(page)).not.toHaveCSS('position', 'fixed');
		await expect(tryAgain(page)).toHaveCount(0);
		await expectNoCode(page);
		expect(await page.content()).not.toContain(code);
		await startAgain(page).click();
		await expect(page).toHaveURL(PATH);
		await expect(address(page)).toBeVisible();
		expect(sent(server)).toEqual([appOf({ code, state: STATE })]);
	});
}

for (const { name, answer } of [
	{ name: 'a database that does not answer', answer: answers.databaseDown },
	{ name: 'no connection to Fixes', answer: answers.networkError },
	{ name: 'a page of a proxy', answer: answers.proxyPage },
	{ name: 'an answer of another program', answer: answers.otherProgram },
	{ name: 'a reason that the page does not know', answer: newReason },
	{ name: 'a reason without a status', answer: withoutStatus },
	{ name: 'an install without its sign-in settings', answer: answers.notSetUp }
]) {
	test(`${name} at the return shows an alert, and Try again connects the App`, async ({
		page,
		server
	}) => {
		startRegistration(server);
		server.github.appAnswer = answer;
		await page.goto(returnPath());
		await expect(alert(page)).toHaveText(NOT_CONFIRMED);
		await expect(news(page, RETURN_RUNS)).toHaveCount(0);
		await expectNoCode(page);
		server.github.appAnswer = undefined;
		await tryAgain(page).click();
		await expect(page).toHaveURL(PATH);
		await expectSeen(appLink(page));
		await expectNoCode(page);
		await expect.poll(() => sent(server)).toEqual([returned, returned, tested]);
	});
}

test('a pass without an App is not from Fixes, so the page does not say that GitHub is connected', async ({
	page,
	server
}) => {
	startRegistration(server);
	server.github.appAnswer = (route) =>
		route.fulfill({ json: { connection: null, reason: null, status: null } });
	await page.goto(returnPath());
	await expect(alert(page)).toHaveText(NOT_CONFIRMED);
	await expect(tryAgain(page)).toBeVisible();
	await expectNoCode(page);
	expect(sent(server)).toEqual([returned]);
});

test('Try again shows the band, sends one request while it waits, and says a second equal failure again', async ({
	page,
	server
}) => {
	startRegistration(server);
	server.github.appResult = { reason: 'github_failed', status: 500 };
	await page.goto(returnPath());
	await expect(alert(page)).toHaveText(inWords('github_failed', 500));
	const announced = await alert(page).elementHandle();
	const answer = held(server.github.takeApp);
	server.github.appAnswer = answer.answer;
	await tryAgain(page).focus();
	await page.keyboard.press('Enter');
	await expectSeen(news(page, RETURN_RUNS));
	await expect(tryAgain(page)).toHaveAttribute('aria-disabled', 'true');
	await expect(tryAgain(page)).toBeFocused();
	await expect.poll(() => sent(server)).toEqual([returned, returned]);
	await page.keyboard.press('Enter');
	await oneTurn(page);
	expect(sent(server)).toEqual([returned, returned]);

	answer.release();
	await expect(news(page, RETURN_RUNS)).toHaveCount(0);
	await expect(alert(page)).toHaveText(inWords('github_failed', 500));
	// A screen reader says an alert again only when it is a new element.
	expect(await announced?.evaluate((element) => element.isConnected)).toBe(false);
	await expect(tryAgain(page)).toHaveText('Try again');
	await expect(tryAgain(page)).toBeFocused();
	await expectNoCode(page);
});
