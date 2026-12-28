// Browser tests: WCAG rules, focus and tab order of the panel GitHub and its return page, in both themes.
import type { Page } from '@playwright/test';
import { expectNoFailure, expectNoSideScroll, nameOfVisibleFocus } from './accessibility-checks';
import { answers, expect, held, test } from './built-interface';
import {
	DELETE_APP,
	GONE,
	INSTALL,
	KEY_NOT_USABLE,
	NOT_PERMITTED,
	NO_SETTINGS,
	PASSED,
	PATH,
	REGISTRATION_UNKNOWN,
	RETURN_RUNS,
	START_AGAIN,
	TESTING,
	TEST_RUNS,
	address,
	alert,
	appLink,
	connectedByMarta,
	continueButton,
	failedTest,
	inWords,
	installLink,
	loading,
	moreButton,
	news,
	openConnected,
	panel,
	reachable,
	repositories,
	returnPath,
	showMore,
	startAgain,
	startRegistration,
	suspended,
	testButton,
	tryAgain
} from './github-panel';

const windows = [
	{ name: 'wide', width: 1440, height: 900 },
	{ name: 'rail', width: 1279, height: 900 },
	{ name: '320px', width: 320, height: 640 }
];

async function check(page: Page, state: string) {
	await expectNoFailure(page, state);
	await expectNoSideScroll(page, state);
}

for (const theme of ['light', 'dark']) {
	for (const { name, ...size } of windows) {
		test.describe(`${theme}, ${name}`, () => {
			test.use({ viewport: size });
			test.beforeEach(async ({ page }) => {
				await page.addInitScript((value) => localStorage.setItem('fixes-theme', value), theme);
			});

			test('WCAG 2.1 AA: the panel GitHub without an App, its order of focus, and a refusal', async ({
				page,
				server
			}) => {
				await page.goto(PATH);
				await expect(address(page)).toBeVisible();
				await check(page, 'no App');
				// The fields and the button come directly after the rows of Settings.
				const before = name === '320px' ? 'Back to Settings' : /^Personal/;
				await page.getByRole('link', { name: before }).focus();
				for (const control of ['Address', 'Organisation', 'Continue']) {
					await page.keyboard.press('Tab');
					expect(await nameOfVisibleFocus(page)).toBe(control);
				}
				server.github.registrationAnswer = answers.addressNotPermitted;
				await address(page).fill(`https://github.example/${'a-long-path/'.repeat(12)}`);
				await continueButton(page).focus();
				await page.keyboard.press('Enter');
				await expect(alert(page)).toHaveText(NOT_PERMITTED);
				expect(await nameOfVisibleFocus(page)).toBe('Continue');
				await check(page, 'a refused address');

				server.github.settingsAnswer = answers.databaseDown;
				await page.goto(PATH);
				await expect(alert(page)).toHaveText(NO_SETTINGS);
				await tryAgain(page).focus();
				expect(await nameOfVisibleFocus(page)).toMatch(/^Try again/);
				await check(page, 'no settings');

				server.github.settingsAnswer = answers.silence;
				await page.goto(PATH);
				await expect(loading(page)).toBeVisible();
				await check(page, 'loading');
				// After 5 s the page shows an alert, and then the checks above would be about that state.
				await expect(loading(page)).toBeVisible();
			});

			test('WCAG 2.1 AA: the panel GitHub with an App, while the test runs and with each kind of result', async ({
				page,
				server
			}) => {
				// Without a hyphen, at which a browser would break the line by itself.
				const longName = 'brewstermurray'.repeat(7);
				server.github.connection = {
					...connectedByMarta,
					address: `https://${'averylongname'.repeat(4)}.example`,
					app_name: `Fixes-${longName}`,
					owner: longName,
					connected_by: `Marta ${longName}`
				};
				const many = reachable(30);
				server.github.testResult = {
					...many,
					repositories: [`${longName}/${longName}`, ...many.repositories.slice(1)],
					suspended_accounts: [longName]
				};
				await openConnected(page, server);
				await expect(panel(page).getByText(suspended(longName), { exact: true })).toBeVisible();
				await check(page, 'an App with a pass');
				await appLink(page, `Fixes-${longName}`).focus();
				expect(await nameOfVisibleFocus(page)).toBe(`Fixes-${longName}`);
				await moreButton(page).focus();
				expect(await nameOfVisibleFocus(page)).toBe(showMore('5'));
				await page.keyboard.press('Enter');
				await expect(repositories(page)).toHaveCount(30);
				await check(page, 'all repositories');

				const answer = held(server.github.sendTest);
				server.github.testAnswer = answer.answer;
				// With the keyboard, because a click shows no focus ring.
				await testButton(page).focus();
				await page.keyboard.press('Enter');
				await expect(news(page, TEST_RUNS)).toBeVisible();
				expect(await nameOfVisibleFocus(page)).toBe(TESTING);
				await check(page, 'the test runs');
				server.github.testResult = reachable(0);
				answer.release();
				await expect(news(page, PASSED)).toBeVisible();
				await installLink(page).focus();
				expect(await nameOfVisibleFocus(page)).toBe(INSTALL);
				await check(page, 'no repository');

				server.github.testAnswer = undefined;
				server.github.testResult = failedTest('token_too_wide', 201);
				await testButton(page).focus();
				await page.keyboard.press('Enter');
				await expect(alert(page)).toHaveText(inWords('token_too_wide', 201));
				expect(await nameOfVisibleFocus(page)).toBe('Test again');
				await check(page, 'the test failed');

				server.github.testResult = failedTest('not_found', 404);
				await page.keyboard.press('Enter');
				await expect(panel(page).getByText(GONE, { exact: true })).toBeVisible();
				for (const control of ['Address', 'Organisation', 'Continue']) {
					await page.keyboard.press('Tab');
					expect(await nameOfVisibleFocus(page)).toBe(control);
				}
				await check(page, 'the App is gone at GitHub');

				server.github.connection = { ...server.github.connection, is_key_usable: false };
				await page.goto(PATH);
				await expect(panel(page).getByText(KEY_NOT_USABLE, { exact: true })).toBeVisible();
				await check(page, 'a key that does not open');
			});

			test('WCAG 2.1 AA: the return page of GitHub while it waits and with each kind of alert', async ({
				page,
				server
			}) => {
				startRegistration(server);
				const answer = held(server.github.takeApp);
				server.github.appAnswer = answer.answer;
				server.github.appResult = { reason: 'certificate_or_tls', status: null };
				await page.goto(returnPath());
				await expect(news(page, RETURN_RUNS)).toBeVisible();
				await check(page, 'the return waits');
				answer.release();
				await expect(alert(page)).toHaveText(inWords('certificate_or_tls', null));
				await check(page, 'an alert with Try again');

				server.github.appAnswer = undefined;
				server.github.appResult = { reason: 'permissions_missing', status: 201 };
				await tryAgain(page).focus();
				expect(await nameOfVisibleFocus(page)).toBe('Try again');
				await page.keyboard.press('Enter');
				await expect(alert(page)).toContainText(DELETE_APP);
				await check(page, 'an alert about the new App');
				await startAgain(page).focus();
				expect(await nameOfVisibleFocus(page)).toBe(START_AGAIN);

				await page.goto(returnPath('another-code', 'another-state'));
				await expect(alert(page)).toHaveText(REGISTRATION_UNKNOWN);
				await check(page, 'an unknown registration');
			});
		});
	}
}
