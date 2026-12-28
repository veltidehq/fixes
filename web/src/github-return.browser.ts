// Browser tests: the page to which GitHub sends the person back, until the panel shows the App.
import type { Page } from '@playwright/test';
import { answers, expect, held, people, test } from './built-interface';
import {
	ADDRESS,
	CODE,
	NOT_CONFIRMED,
	PATH,
	RETURN_PATH,
	RETURN_RUNS,
	STATE,
	address,
	alert,
	appLink,
	appOf,
	connectedByMarta,
	connectedOn,
	continueButton,
	expectNoCode,
	expectSeen,
	news,
	oneTurn,
	organisation,
	panel,
	personalLink,
	read,
	registrationOf,
	repositories,
	returnPath,
	sent,
	startRegistration,
	tested,
	title,
	tryAgain,
	useStoppedClock
} from './github-panel';

const returned = appOf({ code: CODE, state: STATE });
/** The time of a connection in the fake server, and the Admin of each test. */
const BY_ADA = connectedOn('24 Dec 2026, 10:30', people.admin.name);

/** Checks the panel with the new App, to which the return page leads. */
async function expectConnected(page: Page) {
	await expect(page).toHaveURL(PATH);
	await expect(page).toHaveTitle('GitHub · Fixes');
	await expectSeen(appLink(page));
	await expectSeen(panel(page).getByText(BY_ADA, { exact: true }));
	await expect(title(page)).toBeFocused();
	await expect(news(page, RETURN_RUNS)).toHaveCount(0);
	await expect(alert(page)).toHaveCount(0);
}

test('the return page sends the code one time with a band, and then the panel shows the App with the focus on its heading', async ({
	page,
	server
}) => {
	startRegistration(server);
	const answer = held(server.github.takeApp);
	server.github.appAnswer = answer.answer;
	await page.goto(returnPath());
	await expect(title(page)).toBeVisible();
	await expect(page).toHaveTitle('GitHub · Fixes');
	await expectSeen(news(page, RETURN_RUNS));
	await expect(alert(page)).toHaveCount(0);
	// A second registration in this moment would lose the first one.
	await expect(continueButton(page)).toHaveCount(0);
	await expect.poll(() => sent(server)).toEqual([returned]);
	await oneTurn(page);
	expect(sent(server)).toEqual([returned]);

	answer.release();
	await expectConnected(page);
	await expect(repositories(page)).toHaveCount(2);
	await expectNoCode(page);
	await expect.poll(() => sent(server)).toEqual([returned, tested]);
});

test('an App that Fixes confirms after the person left the page takes nobody away from another page', async ({
	page,
	server
}) => {
	startRegistration(server);
	const answer = held(server.github.takeApp);
	server.github.appAnswer = answer.answer;
	await page.goto(returnPath());
	await expect.poll(() => sent(server)).toEqual([returned]);
	await personalLink(page).click();
	await expect(page).toHaveURL('/settings/personal');
	const answered = page.waitForResponse(`**${returned.path}`);
	answer.release();
	await (await answered).finished();
	await oneTurn(page);
	await expect(page).toHaveURL('/settings/personal');
	expect(sent(server)).toEqual([returned]);
});

test('the whole way: Continue, the form of Fixes, GitHub, and the panel with the App', async ({
	page,
	server
}) => {
	await page.goto(PATH);
	await organisation(page).fill('acme');
	await continueButton(page).click();
	await expect(page.getByRole('heading', { name: 'Continue to github.com' })).toBeVisible();
	const [state] = [...server.github.registrations.keys()];
	expect(state).toBeDefined();
	await page.goto(returnPath(CODE, state));
	await expectConnected(page);
	await expectNoCode(page);
	await expect
		.poll(() => sent(server))
		.toEqual([
			registrationOf({ address: ADDRESS, organization: 'acme' }),
			appOf({ code: CODE, state: state ?? '' }),
			tested
		]);
});

test('Back does not return to the code, and a reload sends nothing again', async ({
	page,
	server
}) => {
	startRegistration(server);
	await page.goto('/settings/personal');
	await expect(page.getByRole('heading', { level: 2, name: 'Personal' })).toBeVisible();
	await page.goto(returnPath());
	await expectConnected(page);
	await page.reload();
	await expectSeen(appLink(page));
	await page.goBack();
	await expect(page).toHaveURL('/settings/personal');
	await expect(page.getByRole('heading', { level: 2, name: 'Personal' })).toBeVisible();
	await expectNoCode(page);
	expect(sent(server).filter(({ path }) => path === returned.path)).toEqual([returned]);
});

test('an App that Fixes confirms just before 20 s still shows', async ({ page, server }) => {
	await useStoppedClock(page);
	startRegistration(server);
	const answer = held(server.github.takeApp);
	server.github.appAnswer = answer.answer;
	await page.goto(returnPath());
	await expectSeen(news(page, RETURN_RUNS));
	await expect.poll(() => sent(server)).toEqual([returned]);
	await page.clock.fastForward(19_999);
	await expectSeen(news(page, RETURN_RUNS));
	answer.release();
	await expectConnected(page);
});

test('no answer from Fixes in 20 s shows an alert, and Try again finds the App that Fixes connected later', async ({
	page,
	server
}) => {
	await useStoppedClock(page);
	startRegistration(server);
	server.github.appAnswer = answers.silence;
	await page.goto(returnPath());
	await expectSeen(news(page, RETURN_RUNS));
	await expect.poll(() => sent(server)).toEqual([returned]);
	await page.clock.fastForward(20_000);
	await expect(alert(page)).toHaveText(NOT_CONFIRMED);
	await expectSeen(alert(page));
	await expect(news(page, RETURN_RUNS)).toHaveCount(0);
	await expectNoCode(page);

	// The first request went on in Fixes, which took the code and ended the registration.
	server.github.registrations.clear();
	server.github.connection = connectedByMarta;
	server.github.appAnswer = undefined;
	await tryAgain(page).click();
	await expect(page).toHaveURL(PATH);
	await expectSeen(appLink(page));
	await expect(title(page)).toBeFocused();
	await expect(alert(page)).toHaveCount(0);
	await expectNoCode(page);
	await expect.poll(() => sent(server)).toEqual([returned, returned, tested]);
});

test('a person who leaves while the page looks for the App of an earlier return stays away', async ({
	page,
	server
}) => {
	// The registration is over, so the page reads the settings after the refusal.
	server.github.connection = connectedByMarta;
	const settings = held(server.github.sendSettings);
	server.github.settingsAnswer = settings.answer;
	await page.goto(returnPath());
	await expect.poll(() => server.github.asked).toEqual([returned, read]);
	await personalLink(page).click();
	await expect(page).toHaveURL('/settings/personal');
	const answered = page.waitForResponse(`**${read.path}`);
	settings.release();
	await (await answered).finished();
	await oneTurn(page);
	await expect(page).toHaveURL('/settings/personal');
});

for (const { name, query } of [
	{ name: 'a code and a state', query: '' },
	{ name: 'a code', query: `?state=${STATE}` },
	{ name: 'a state', query: `?code=${CODE}` },
	{ name: 'a text in the code', query: `?code=&state=${STATE}` }
]) {
	test(`the return page without ${name} opens the panel and sends nothing`, async ({
		page,
		server
	}) => {
		startRegistration(server);
		await page.goto(RETURN_PATH + query);
		await expect(address(page)).toHaveValue(ADDRESS);
		await expect(page).toHaveURL(PATH);
		await expect(alert(page)).toHaveCount(0);
		await oneTurn(page);
		expect(sent(server)).toEqual([]);
	});
}

test('the return page without a code shows the App that Fixes has', async ({ page, server }) => {
	server.github.connection = connectedByMarta;
	await page.goto(RETURN_PATH);
	await expectSeen(appLink(page));
	await expect(page).toHaveURL(PATH);
	await expect.poll(() => sent(server)).toEqual([tested]);
});
