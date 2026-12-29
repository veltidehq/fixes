// Browser tests: the pages with and without a session, and the user menu.
import type { Page } from '@playwright/test';
import { answers, expect, people, test } from './built-interface';
import { asMe } from './built-project-people';
import { billing } from './built-projects';
import { afterThirtySeconds } from './project-people-panel';

const NO_ROLE = 'You have no role in Fixes yet. Ask an Admin for access.';
const SESSION_ENDED = 'Your session ended.';
const SIGNED_OUT = 'You signed out of Fixes only.';
/** Two query pairs, an encoded sign and a fragment: each of them can get lost on the way. */
const LONG_ADDRESS = '/outcomes?period=30&team=a%2Bb#top';

const title = (page: Page, name?: string) => page.getByRole('heading', { level: 1, name });
const shell = (page: Page) => page.getByRole('navigation', { name: 'Main' });
const signIn = (page: Page) => page.getByRole('link', { name: 'Sign in' });

/** Does the step, then waits for the answer about the session and for one turn of the page. */
async function afterTheAnswer(page: Page, step: () => Promise<unknown>) {
	const answer = page.waitForResponse('**/api/v1/people/me');
	await step();
	await (await answer).finished();
	// One turn, so that a wrong reaction to the answer would show.
	await page.evaluate(() => new Promise((resolve) => setTimeout(resolve)));
}

/** Opens the user menu, whose button has the name of the person. */
async function openUserMenu(page: Page, name: string) {
	const button = page.getByRole('button', { name });
	await expect(button).toBeVisible();
	await button.click();
}

test('without a session, the first load shows only the sign-in page', async ({ page, server }) => {
	server.person = undefined;
	await page.goto('/projects?tab=people#top');
	await expect(signIn(page)).toBeVisible();
	// No page was there before, so no focus is lost.
	await expect(title(page)).not.toBeFocused();
	await expect(shell(page)).toHaveCount(0);
	await expect(title(page, 'Projects')).toHaveCount(0);
	await expect(page.getByText(SESSION_ENDED)).toHaveCount(0);
	await expect(page.getByText(SIGNED_OUT)).toHaveCount(0);

	await signIn(page).click();
	await expect(title(page, 'Projects')).toBeVisible();
	await expect(page).toHaveURL('/projects?tab=people#top');
	expect(server.signIns).toEqual(['/projects?tab=people#top']);
});

test('a person without a role sees no Project and reads why', async ({ page, server }) => {
	server.person = people.withoutRole;
	await page.goto('/');
	await expect(title(page, 'Home')).toBeVisible();
	await expect(page.getByText(NO_ROLE)).toBeVisible();
	await shell(page).getByRole('link', { name: 'Projects' }).click();
	await expect(title(page, 'Projects')).toBeVisible();
	await expect(page.getByText(NO_ROLE)).toBeVisible();
	await expect(page.getByText('There are no Projects yet.')).toHaveCount(0);

	await expect(page.getByRole('button', { name: 'Grace Hopper' })).toContainText('No role');
	await openUserMenu(page, 'Grace Hopper');
	await expect(page.getByRole('menu')).toContainText('No role');
});

for (const role of ['maintainer', 'viewer'] as const) {
	test(`the user menu of a ${role} says that there is a role in Projects`, async ({
		page,
		server
	}) => {
		server.person = people.withoutRole;
		server.projects.all = [billing];
		server.projectPeople.change(billing, people.withoutRole, role);
		await page.goto('/');
		await expect(page.getByRole('button', { name: 'Grace Hopper' })).toContainText(
			'Role in Projects'
		);
		await openUserMenu(page, 'Grace Hopper');
		await expect(page.getByRole('menu')).toContainText('Role in Projects');
		await expect(page.getByRole('menu')).not.toContainText('No role');
		await expect(page.getByText(NO_ROLE)).toHaveCount(0);
	});
}

test('an Admin has the pages, and the user menu names the role', async ({ page }) => {
	await page.goto('/');
	await expect(page.getByText('Nothing is ready to review')).toBeVisible();
	await expect(page.getByText(NO_ROLE)).toHaveCount(0);
	await shell(page).getByRole('link', { name: 'Projects' }).click();
	await expect(page.getByText('There are no Projects yet.')).toBeVisible();
	await expect(page.getByText(NO_ROLE)).toHaveCount(0);

	await openUserMenu(page, 'Ada Lovelace');
	await expect(page.getByRole('menu')).toContainText('Admin');
	await expect(page.getByRole('menu')).toContainText('ada@example.com');
	await expect(page.getByRole('menu')).not.toContainText('No role');
	await expect(page.getByRole('menuitem', { name: 'Sign out' })).toBeVisible();
});

test('a person whose name is the address sees it one time in the user menu', async ({
	page,
	server
}) => {
	const email = people.withoutRole.email;
	server.person = { ...people.withoutRole, name: email };
	await page.goto('/');
	await openUserMenu(page, email);
	await expect(page.getByRole('menu').getByText(email)).toHaveCount(1);
});

test('the initials are the first letter of the first and of the last word', async ({
	page,
	server
}) => {
	for (const [name, initials] of [
		['grace@example.com', 'g'],
		['Grace Brewster Murray Hopper-Lovelace', 'GH'],
		// More than one space, and a letter that is two UTF-16 units.
		[' 𝒜da  Lovelace ', '𝒜L']
	] as const) {
		server.person = { ...people.withoutRole, name };
		await page.goto('/');
		const shown = shell(page).getByRole('button').locator('[aria-hidden]');
		await expect(shown, name).toHaveText(initials);
	}
});

test('a person who loses the role while a page is open reads it at the next page', async ({
	page,
	server
}) => {
	await page.goto('/');
	await expect(page.getByRole('button', { name: 'Ada Lovelace' })).toBeVisible();
	server.person = { ...people.admin, is_admin: false };
	await shell(page).getByRole('link', { name: 'Projects' }).click();
	await expect(page.getByText(NO_ROLE)).toBeVisible();
	await openUserMenu(page, 'Ada Lovelace');
	await expect(page.getByRole('menu')).toContainText('No role');
	await expect(page.getByRole('menu')).not.toContainText('Admin');
});

test('a session that ended asks for sign-in, then returns to the same page', async ({
	page,
	server
}) => {
	await page.goto(LONG_ADDRESS);
	await expect(title(page, 'Outcomes')).toBeVisible();
	// The question of this page change must still get the person.
	await afterTheAnswer(page, () => shell(page).getByRole('link', { name: 'Problems' }).click());
	await expect(title(page, 'Problems')).toBeVisible();
	expect(server.sessionAsked).toBe(2);

	server.person = undefined;
	await page.goBack();
	await expect(page.getByText(SESSION_ENDED)).toBeVisible();
	await expect(title(page)).toBeFocused();
	await expect(title(page, 'Outcomes')).toHaveCount(0);
	await expect(shell(page)).toHaveCount(0);

	// A second refusal keeps the sentence.
	for (const step of [() => page.goForward(), () => page.goBack()]) {
		await afterTheAnswer(page, step);
		await expect(page.getByText(SESSION_ENDED)).toBeVisible();
	}

	await signIn(page).click();
	await expect(title(page, 'Outcomes')).toBeVisible();
	await expect(page).toHaveURL(LONG_ADDRESS);
	expect(server.signIns).toEqual([LONG_ADDRESS]);
	await expect(page.getByText(SESSION_ENDED)).toHaveCount(0);
});

test('Sign out ends the session and shows the sign-in page', async ({ page, server }) => {
	await page.goto('/problems');
	await openUserMenu(page, 'Ada Lovelace');
	await page.getByRole('menuitem', { name: 'Sign out' }).click();
	await expect(signIn(page)).toBeVisible();
	expect(server.signOuts).toBe(1);
	await expect(page.getByText(SIGNED_OUT)).toBeVisible();
	await expect(title(page)).toBeFocused();
	await expect(shell(page)).toHaveCount(0);
	await expect(page.getByText(SESSION_ENDED)).toHaveCount(0);
});

test('after a sign-out, a page change keeps the sentence and changes the page to return to', async ({
	page,
	server
}) => {
	await page.goto(LONG_ADDRESS);
	await shell(page).getByRole('link', { name: 'Problems' }).click();
	await expect(title(page, 'Problems')).toBeVisible();
	await openUserMenu(page, 'Ada Lovelace');
	await page.getByRole('menuitem', { name: 'Sign out' }).click();
	await expect(page.getByText(SIGNED_OUT)).toBeVisible();

	await afterTheAnswer(page, () => page.goBack());
	await expect(page.getByText(SIGNED_OUT)).toBeVisible();
	await signIn(page).click();
	await expect(title(page, 'Outcomes')).toBeVisible();
	expect(server.signIns).toEqual([LONG_ADDRESS]);
});

const failedSignOuts = [
	{ name: 'without an answer in 5 s', answer: answers.silence },
	{ name: 'without a connection', answer: answers.networkError },
	{ name: 'that the server refuses', answer: answers.databaseDown },
	{ name: 'that another program answers', answer: answers.otherProgram }
];

for (const { name, answer } of failedSignOuts) {
	test(`a sign-out ${name} keeps the page and says so each time`, async ({ page, server }) => {
		await page.goto('/problems');
		await expect(title(page, 'Problems')).toBeVisible();
		server.sessionAnswer = answer;
		const alert = page.getByRole('alert');
		const inTime = { timeout: 8000 };
		for (let attempt = 0; attempt < 2; attempt += 1) {
			const announced = await alert.elementHandles();
			expect(announced).toHaveLength(attempt);
			await openUserMenu(page, 'Ada Lovelace');
			await page.getByRole('menuitem', { name: 'Sign out' }).click();
			for (const earlier of announced) {
				const isShown = () => earlier.evaluate((element) => element.isConnected);
				await expect.poll(isShown, inTime).toBe(false);
			}
			await expect(alert).toHaveText('Fixes did not sign you out. Try again.', inTime);
		}
		await expect(title(page, 'Problems')).toBeVisible();
		expect(server.signOuts).toBe(2);

		await shell(page).getByRole('link', { name: 'Outcomes' }).click();
		await expect(title(page, 'Outcomes')).toBeVisible();
		await expect(alert).toHaveCount(0);
	});
}

test('an install without sign-in says so and offers no sign-in', async ({ page, server }) => {
	server.sessionAnswer = answers.notSetUp;
	await page.goto('/projects');
	await expect(title(page, 'Sign-in is not set up')).toBeVisible();
	await expect(signIn(page)).toHaveCount(0);
	await expect(shell(page)).toHaveCount(0);
});

test('after somebody sets up sign-in, a page change offers it', async ({ page, server }) => {
	await page.goto('/problems');
	await expect(title(page, 'Problems')).toBeVisible();
	await afterTheAnswer(page, () => shell(page).getByRole('link', { name: 'Projects' }).click());
	await expect(title(page, 'Projects')).toBeVisible();
	server.sessionAnswer = answers.notSetUp;
	await page.goBack();
	await expect(title(page, 'Sign-in is not set up')).toBeVisible();
	server.sessionAnswer = undefined;
	await page.goForward();
	await expect(title(page, 'Projects')).toBeVisible();
	await expect(shell(page)).toBeVisible();

	server.sessionAnswer = answers.notSetUp;
	await page.goBack();
	await expect(title(page, 'Sign-in is not set up')).toBeVisible();
	server.sessionAnswer = answers.signedOut;
	await page.goForward();
	await expect(signIn(page)).toBeVisible();
	await expect(page.getByText(SESSION_ENDED)).toHaveCount(0);
});

test('Sign out of a session that already ended leads to the sign-in page', async ({
	page,
	server
}) => {
	await page.goto('/problems');
	await openUserMenu(page, 'Ada Lovelace');
	server.person = undefined;
	await page.getByRole('menuitem', { name: 'Sign out' }).click();
	await expect(signIn(page)).toBeVisible();
	await expect(page.getByText(SIGNED_OUT)).toBeVisible();
});

test('an answer from before the sign-out does not open the page again', async ({
	page,
	server
}) => {
	await page.goto('/problems');
	await expect(page.getByRole('button', { name: 'Ada Lovelace' })).toBeVisible();
	let release = () => {};
	const released = new Promise<void>((resolve) => (release = resolve));
	server.sessionAnswer = async (route) => {
		await released;
		await route.fulfill({ json: asMe(people.admin) });
	};
	await shell(page).getByRole('link', { name: 'Outcomes' }).click();
	await expect.poll(() => server.sessionAsked).toBe(2);
	server.sessionAnswer = undefined;
	await openUserMenu(page, 'Ada Lovelace');
	await page.getByRole('menuitem', { name: 'Sign out' }).click();
	await expect(signIn(page)).toBeVisible();
	await afterTheAnswer(page, async () => release());
	await expect(shell(page)).toHaveCount(0);
	await expect(signIn(page)).toBeVisible();
});

test('no answer about the session in 5 s shows the shell with the band', async ({
	page,
	server
}) => {
	let start = Infinity;
	server.sessionAnswer = () => {
		start = Date.now();
		return answers.silence();
	};
	await page.goto('/problems');
	await expect.poll(() => server.sessionAsked).toBe(1);
	await expect(page.getByRole('alert')).toHaveText("Fixes can't be reached.", { timeout: 6500 });
	// The limit of the page started some milliseconds before the fake server got the question.
	expect(Date.now() - start).toBeGreaterThanOrEqual(4900);
	await expect(shell(page)).toBeVisible();
});

const reasons = [
	{ reason: 'cancelled', sentence: 'The sign-in was cancelled' },
	{ reason: 'expired', sentence: 'The sign-in took too long' },
	{ reason: 'provider', sentence: 'The sign-in service of your company did not answer' },
	{ reason: 'refused', sentence: 'Fixes could not prove' },
	{ reason: 'server', sentence: 'Fixes could not save your session' },
	{ reason: 'constructor', sentence: 'Something went wrong during the sign-in.' }
];

for (const { reason, sentence } of reasons) {
	test(`the failure page explains "${reason}", and Try again keeps the page`, async ({
		page,
		server
	}) => {
		server.person = undefined;
		const query = new URLSearchParams({ reason, return_to: LONG_ADDRESS });
		await page.goto(`/sign-in-failed?${query}`);
		await expect(title(page, 'Fixes did not sign you in')).toBeVisible();
		await expect(page.getByText(sentence)).toBeVisible();
		await expect(shell(page)).toHaveCount(0);
		await expect.poll(() => server.asked).toBe(1);
		expect(server.sessionAsked).toBe(0);
		await page.getByRole('link', { name: 'Try again' }).click();
		await expect(page).toHaveURL(LONG_ADDRESS);
		expect(server.signIns).toEqual([LONG_ADDRESS]);
		await expect(title(page, 'Outcomes')).toBeVisible();
		expect(server.sessionAsked, 'only the page after the sign-in asks').toBe(1);
	});
}

test('the failure page without a reason and a page leads to Home', async ({ page, server }) => {
	server.person = undefined;
	await page.goto('/sign-in-failed');
	await expect(page.getByText('Something went wrong during the sign-in.')).toBeVisible();
	await page.getByRole('link', { name: 'Try again' }).click();
	await expect(title(page, 'Home')).toBeVisible();
	expect(server.signIns).toEqual(['/']);
});

const away = [
	{ name: 'no answer', answer: answers.networkError, sentence: "Fixes can't be reached." },
	{ name: 'a page of a proxy', answer: answers.proxyPage, sentence: "Fixes can't be reached." },
	{
		name: 'JSON of another program',
		answer: answers.otherProgram,
		sentence: "Fixes can't be reached."
	},
	{
		name: 'a person without a name',
		answer: answers.personWithoutName,
		sentence: "Fixes can't be reached."
	},
	{
		name: 'a person without the roles in Projects',
		answer: answers.personWithoutProjectRoles,
		sentence: "Fixes can't be reached."
	},
	{
		name: 'a person with an unknown role in a Project',
		answer: answers.personWithUnknownRole,
		sentence: "Fixes can't be reached."
	},
	{
		name: 'a database that is down',
		answer: answers.databaseDown,
		sentence: 'The database of Fixes does not answer.'
	}
];

for (const { name, answer, sentence } of away) {
	test(`${name} at the first load shows the shell without a user menu`, async ({
		page,
		server
	}) => {
		server.answer = answer;
		server.sessionAnswer = answer;
		await page.goto('/projects');
		await expect(page.getByRole('alert')).toHaveText(sentence);
		await expect(shell(page)).toBeVisible();
		await expect(shell(page).getByRole('button')).toHaveCount(0);
		await expect(title(page, 'Projects')).toBeVisible();
		await expect(page.getByText(NO_ROLE), 'nobody knows the role yet').toHaveCount(0);

		// The server is back, but it still says nothing about the session.
		server.answer = answers.ready;
		const tryAgain = page.getByRole('button', { name: 'Try again' });
		await tryAgain.click();
		await expect.poll(() => server.sessionAsked).toBe(2);
		await expect(tryAgain).toBeVisible();
		await expect(page.getByRole('alert')).toHaveText(sentence);

		server.sessionAnswer = undefined;
		await tryAgain.click();
		await expect(page.getByRole('button', { name: 'Ada Lovelace' })).toBeVisible();
		await expect(page.getByRole('alert')).toHaveCount(0);
		await expect(page.getByRole('main')).toBeFocused();
	});
}

test('Try again without a session leads to the sign-in page', async ({ page, server }) => {
	server.answer = answers.networkError;
	server.sessionAnswer = answers.networkError;
	await page.goto('/problems');
	await expect(page.getByRole('alert')).toBeVisible();
	server.answer = answers.ready;
	server.sessionAnswer = answers.signedOut;
	await page.getByRole('button', { name: 'Try again' }).click();
	await expect(signIn(page)).toBeVisible();
	await expect(title(page)).toBeFocused();
	await expect(page.getByText(SESSION_ENDED)).toHaveCount(0);
});

test('the window is empty until the server says who the person is', async ({ page, server }) => {
	let release = () => {};
	const released = new Promise<void>((resolve) => (release = resolve));
	server.sessionAnswer = async (route) => {
		await released;
		await answers.signedOut(route);
	};
	await page.goto('/problems');
	await expect.poll(() => server.asked).toBe(1);
	expect((await page.locator('body').innerText()).trim()).toBe('');
	release();
	await expect(signIn(page)).toBeVisible();
});

test('a server that is away does not take an open page away', async ({ page, server }) => {
	await page.goto('/problems');
	await expect(page.getByRole('button', { name: 'Ada Lovelace' })).toBeVisible();
	server.sessionAnswer = answers.badGateway;
	await afterTheAnswer(page, () => shell(page).getByRole('link', { name: 'Outcomes' }).click());
	await expect(title(page, 'Outcomes')).toBeVisible();
	await expect(page.getByRole('button', { name: 'Ada Lovelace' })).toBeVisible();
});

test('the page asks about the session in the background, also while the server is away', async ({
	page,
	server
}) => {
	await page.clock.install();
	await page.goto('/problems');
	const menu = page.getByRole('button', { name: 'Ada Lovelace' });
	await expect(menu).toContainText('Admin');
	server.person = { ...people.admin, is_admin: false };
	server.answer = answers.networkError;
	for (const asked of [2, 3]) {
		await afterThirtySeconds(page);
		expect(server.asked).toBe(asked);
		expect(server.sessionAsked).toBe(asked);
	}
	await expect(menu).toContainText('No role');
	await expect(page.getByRole('alert')).toBeVisible();
	server.answer = answers.ready;
	await page.getByRole('button', { name: 'Try again' }).click();
	await expect(page.getByRole('alert')).toHaveCount(0);
	await expect.poll(() => server.sessionAsked).toBe(4);
});
