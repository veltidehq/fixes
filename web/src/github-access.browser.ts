// Browser tests: who can see the panel GitHub and its return page, and a role or a session that ends.
import type { Page } from '@playwright/test';
import { type Server, answers, expect, people, test } from './built-interface';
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
	continueButton,
	expectNoCode,
	githubLink,
	news,
	oneTurn,
	openConnected,
	panel,
	read,
	returnPath,
	sent,
	startRegistration,
	testButton,
	tested,
	title,
	tryAgain
} from './github-panel';

const NOT_FOUND =
	'This page does not exist, or you have no access to its Project. Ask a Maintainer.';
const ENDED = 'Your session ended.';
const returned = appOf({ code: CODE, state: STATE });
const signIn = (page: Page) => page.getByRole('link', { name: 'Sign in', exact: true });

/** Does the step, then waits for the answer about the session and for one turn of the page. */
async function afterTheAnswer(page: Page, step: () => Promise<unknown>) {
	const answer = page.waitForResponse('**/api/v1/people/me');
	await step();
	await (await answer).finished();
	await oneTurn(page);
}

test('a person without the role sees no GitHub in Settings, and each address of it does not exist', async ({
	page,
	server
}) => {
	// With the role, the row and the panel are there: so the search below can find them.
	await page.goto(PATH);
	await expect(address(page)).toBeVisible();
	await expect(githubLink(page)).toBeVisible();
	expect(server.github.asked).toEqual([read]);

	server.person = people.withoutRole;
	startRegistration(server);
	const ofThePanel = [PATH, RETURN_PATH, returnPath()];
	for (const path of ['/settings', '/settings/personal', ...ofThePanel]) {
		await afterTheAnswer(page, () => page.goto(path));
		await expect(page.getByRole('navigation', { name: 'Main' })).toBeVisible();
		await expect(githubLink(page), path).toHaveCount(0);
		await expect(page.getByRole('main'), path).not.toContainText('GitHub');
		const notFound = page.getByRole('heading', { name: NOT_FOUND });
		await expect(notFound, path).toHaveCount(ofThePanel.includes(path) ? 1 : 0);
	}
	// NOTE: the proof is `refused`, because the fake server refuses a person without the role before it counts.
	expect(server.refused).toBe(0);
	expect(server.github.asked).toEqual([read]);
});

const causes = [
	{ name: 'role', person: { ...people.admin, is_admin: false }, expected: NOT_FOUND, refused: 1 },
	{ name: 'session', person: undefined, expected: ENDED, refused: 0 }
];
const steps = [
	{
		step: 'Continue',
		button: continueButton,
		open: async (page: Page) => {
			await page.goto(PATH);
			await expect(address(page)).toHaveValue(ADDRESS);
		}
	},
	{ step: 'Test again', button: testButton, open: openConnected }
];

for (const { step, button, open } of steps) {
	for (const { name, person, expected, refused } of causes) {
		test(`${step} without the ${name} closes the panel GitHub, as in Access`, async ({
			page,
			server
		}) => {
			await open(page, server);
			const asked = server.sessionAsked;
			server.person = person;
			await button(page).click();
			await expect(page.getByText(expected)).toBeVisible();
			await expect(panel(page)).toHaveCount(0);
			await expect(githubLink(page)).toHaveCount(0);
			await expect(page).toHaveURL(PATH);
			// The title that takes the place of the panel gets the focus.
			await expect(page.getByRole('heading', { level: 1 })).toBeFocused();
			await oneTurn(page);
			expect(server.sessionAsked).toBe(asked + 1);
			expect(server.refused).toBe(refused);
		});
	}
}

test('Continue at an install that lost its sign-in settings closes the panel too', async ({
	page,
	server
}) => {
	await page.goto(PATH);
	await expect(address(page)).toHaveValue(ADDRESS);
	server.github.registrationAnswer = answers.notSetUp;
	server.sessionAnswer = answers.notSetUp;
	await continueButton(page).click();
	await expect(page.getByRole('heading', { name: 'Sign-in is not set up' })).toBeVisible();
	await expect(panel(page)).toHaveCount(0);
});

test('a session that ends before the test that runs by itself leads to the sign-in and back to the panel', async ({
	page,
	server
}) => {
	server.github.connection = connectedByMarta;
	server.github.testAnswer = (route) => {
		server.person = undefined;
		return answers.signedOut(route);
	};
	await page.goto(PATH);
	await expect(page.getByText(ENDED)).toBeVisible();
	server.github.testAnswer = undefined;
	await signIn(page).click();
	await expect(appLink(page)).toBeVisible();
	expect(server.signIns).toEqual([PATH]);
	await expect.poll(() => sent(server)).toEqual([tested, tested]);
});

/** Signs in on the return page, and checks that Fixes then gets the code of the same address. */
async function signInAndConnect(page: Page, server: Server) {
	await expect(page).toHaveURL(returnPath());
	await signIn(page).click();
	await expect(page).toHaveURL(PATH);
	await expect(appLink(page)).toBeVisible();
	await expect(title(page)).toBeFocused();
	await expectNoCode(page);
	expect(server.signIns).toEqual([returnPath()]);
}

test('the return page without a session leads to the sign-in and back to the same code', async ({
	page,
	server
}) => {
	startRegistration(server);
	server.person = undefined;
	await page.goto(returnPath());
	await expect(signIn(page)).toBeVisible();
	expect(server.github.asked).toEqual([]);
	await signInAndConnect(page, server);
	await expect.poll(() => sent(server)).toEqual([returned, tested]);
});

test('a session that ends at the return keeps the code in the address for the time after the sign-in', async ({
	page,
	server
}) => {
	startRegistration(server);
	server.github.appAnswer = (route) => {
		server.person = undefined;
		return answers.signedOut(route);
	};
	await page.goto(returnPath());
	await expect(page.getByText(ENDED)).toBeVisible();
	server.github.appAnswer = undefined;
	await signInAndConnect(page, server);
	await expect.poll(() => sent(server)).toEqual([returned, returned, tested]);
});

test('a return without a session shows an alert, when the page then finds a session', async ({
	page,
	server
}) => {
	// As after a new sign-in in another tab.
	startRegistration(server);
	server.github.appAnswer = answers.signedOut;
	await page.goto(returnPath());
	await expect(alert(page)).toHaveText(NOT_CONFIRMED);
	await expect(news(page, RETURN_RUNS)).toHaveCount(0);
	server.github.appAnswer = undefined;
	await tryAgain(page).click();
	await expect(appLink(page)).toBeVisible();
	await expectNoCode(page);
	await expect.poll(() => sent(server)).toEqual([returned, returned, tested]);
});

test('a role that is lost at the return closes the page, and the code leaves the address', async ({
	page,
	server
}) => {
	startRegistration(server);
	server.github.appAnswer = (route) => {
		server.person = people.withoutRole;
		return answers.forbidden(route);
	};
	await page.goto(returnPath());
	const notFound = page.getByRole('heading', { name: NOT_FOUND });
	await expect(notFound).toBeFocused();
	await expect(panel(page)).toHaveCount(0);
	await expectNoCode(page);
	await oneTurn(page);
	expect(sent(server)).toEqual([returned]);
	expect(server.github.connection).toBeNull();
});

test('the return page sends nothing until Fixes knows who the person is', async ({
	page,
	server
}) => {
	startRegistration(server);
	server.sessionAnswer = answers.networkError;
	await page.goto(returnPath());
	await expect(page.getByText('Fixes does not know yet who you are')).toBeVisible();
	await oneTurn(page);
	expect(server.github.asked).toEqual([]);
	server.sessionAnswer = undefined;
	await page.getByRole('button', { name: 'Try again' }).click();
	await expect(appLink(page)).toBeVisible();
	await expect(page).toHaveURL(PATH);
	await expect.poll(() => sent(server)).toEqual([returned, tested]);
});
