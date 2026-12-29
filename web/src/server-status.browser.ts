// Browser tests: the band when the server or the database does not answer.
import type { Page } from '@playwright/test';
import { answers, expect, test } from './built-interface';
import { oneTurn } from './model-panel';
import { afterThirtySeconds } from './project-people-panel';

const band = (page: Page) => page.getByRole('alert');
const tryAgain = (page: Page) => page.getByRole('button', { name: 'Try again' });

/** Opens Home at 09:12 with a server that answers, then lets time pass without a new question. */
async function openAt0912(page: Page, date = '2026-12-23') {
	await page.clock.install({ time: new Date(`${date}T09:12:00Z`) });
	const answered = page.waitForResponse('**/readyz');
	await page.goto('/');
	await (await answered).finished();
	// The shell comes with the person, so the first question about the session is over.
	await expect(page.getByRole('navigation', { name: 'Main' })).toBeVisible();
	await expect(band(page)).toHaveCount(0);
}

const failures = [
	{ name: 'a network error', answer: answers.networkError, sentence: "Fixes can't be reached." },
	{ name: 'the 502 of a proxy', answer: answers.badGateway, sentence: "Fixes can't be reached." },
	{ name: 'a page of a proxy', answer: answers.proxyPage, sentence: "Fixes can't be reached." },
	{
		name: 'a database that is down',
		answer: answers.databaseDown,
		sentence: 'The database of Fixes does not answer.'
	}
];

for (const { name, answer, sentence } of failures) {
	test(`${name} shows the band with the time of the data`, async ({ page, server }) => {
		await openAt0912(page);
		server.answer = answer;
		await page.clock.fastForward(30_000);
		await expect(band(page)).toHaveText(`${sentence} What you see is from 09:12.`);
		await expect(tryAgain(page)).toHaveCSS('font-size', '12px');
		await expect(page.getByRole('heading', { level: 1, name: 'Home' })).toBeVisible();
	});

	test(`${name} at the first request shows no time`, async ({ page, server }) => {
		server.answer = answer;
		// Home loads data of its own, which has a time.
		await page.goto('/problems');
		await expect(band(page)).toHaveText(sentence);
	});
}

test('no answer in 5 s shows the band', async ({ page, server }) => {
	server.answer = answers.silence;
	await page.goto('/problems');
	await expect.poll(() => server.asked).toBe(1);
	const start = Date.now();
	await expect(band(page)).toHaveText("Fixes can't be reached.", { timeout: 15_000 });
	expect(Date.now() - start).toBeGreaterThan(4000);
});

test('data of an earlier day has its date', async ({ page, server }) => {
	await openAt0912(page);
	server.answer = answers.networkError;
	await page.clock.fastForward('24:00:00');
	await expect(band(page)).toHaveText(
		"Fixes can't be reached. What you see is from 23 Dec, 09:12."
	);
});

test('the band goes away when the server answers again', async ({ page, server }) => {
	server.answer = answers.networkError;
	await page.clock.install();
	await page.goto('/');
	await expect(band(page)).toBeVisible();
	server.answer = answers.ready;
	await page.clock.fastForward(30_000);
	await expect(band(page)).toHaveCount(0);
	await expect(page.getByRole('main')).not.toBeFocused();
});

test('the focus is not lost when the server returns while Try again has it', async ({
	page,
	server
}) => {
	server.answer = answers.networkError;
	await page.clock.install();
	await page.goto('/');
	await tryAgain(page).focus();
	server.answer = answers.ready;
	await page.clock.fastForward(30_000);
	await expect(band(page)).toHaveCount(0);
	await expect(page.getByRole('main')).toBeFocused();
});

test('only Try again shows that it tries, and one question serves all who ask', async ({
	page,
	server
}) => {
	const trying = page.getByRole('button', { name: 'Trying…' });
	server.answer = answers.networkError;
	await page.goto('/');
	await expect(band(page)).toBeVisible();

	server.answer = answers.silence;
	await page.getByRole('link', { name: 'Problems' }).click();
	await expect.poll(() => server.asked).toBe(2);
	await expect(trying).toHaveCount(0);
	await tryAgain(page).click();
	await expect(trying).toBeVisible();
	await page.getByRole('link', { name: 'Projects' }).click();
	await expect(page.getByRole('heading', { level: 1, name: 'Projects' })).toBeVisible();
	expect(server.asked).toBe(2);
});

test('Try again keeps the focus until the server answers, then moves it to the main area', async ({
	page,
	server
}) => {
	server.answer = answers.networkError;
	await page.goto('/');
	const announced = await band(page).elementHandle();
	await tryAgain(page).focus();
	await page.keyboard.press('Enter');
	await expect.poll(() => server.asked).toBe(2);
	await expect(tryAgain(page)).toBeFocused();
	// A screen reader says an alert again only when it is a new element.
	await expect.poll(() => announced?.evaluate((element) => element.isConnected)).toBe(false);
	await expect(band(page)).toBeVisible();

	server.answer = answers.ready;
	await tryAgain(page).click();
	await expect(band(page)).toHaveCount(0);
	await expect(page.getByRole('main')).toBeFocused();
});

test('a page change works without the server and asks again', async ({ page, server }) => {
	await page.goto('/');
	await expect(page.getByRole('heading', { level: 1, name: 'Home' })).toBeVisible();
	// The shell waits for the session, so its fonts start to load only now.
	await page.evaluate(async () => void (await document.fonts.ready));
	expect(server.asked).toBe(1);
	await page.route('**/_app/**', (route) => route.abort());
	server.answer = answers.networkError;
	await page.getByRole('link', { name: 'Outcomes' }).click();
	await expect(page.getByRole('heading', { level: 1, name: 'Outcomes' })).toBeVisible();
	await expect(band(page)).toBeVisible();
	expect(server.asked).toBe(2);
});

const setVisibility = (page: Page, state: DocumentVisibilityState) =>
	page.evaluate((value) => {
		Object.defineProperty(document, 'visibilityState', { value, configurable: true });
		document.dispatchEvent(new Event('visibilitychange'));
	}, state);

test('a hidden tab does not ask, and asks at once when it is visible again', async ({
	page,
	server
}) => {
	await openAt0912(page);
	await setVisibility(page, 'hidden');
	await page.clock.runFor(90_000);
	expect(server.asked).toBe(1);
	expect(server.sessionAsked).toBe(1);
	await setVisibility(page, 'visible');
	await expect.poll(() => server.asked).toBe(2);
	await expect.poll(() => server.sessionAsked).toBe(2);
});

test('each question for the server also asks who uses the page', async ({ page, server }) => {
	await openAt0912(page);
	for (const asked of [2, 3, 4]) {
		await afterThirtySeconds(page);
		expect(server.asked).toBe(asked);
		expect(server.sessionAsked).toBe(asked);
	}
	await expect(page.getByRole('button', { name: 'Ada Lovelace' })).toBeVisible();
});

for (const { name, answer } of [
	...failures,
	{ name: 'an answer of another program', answer: answers.otherProgram }
]) {
	test(`${name} about the session in the background keeps the person and the page`, async ({
		page,
		server
	}) => {
		await openAt0912(page);
		server.sessionAnswer = answer;
		await afterThirtySeconds(page);
		await expect(page.getByRole('button', { name: 'Ada Lovelace' })).toContainText('Admin');
		await expect(page.getByRole('heading', { level: 1, name: 'Home' })).toBeVisible();
		// The server itself is ready, so there is no band.
		await expect(band(page)).toHaveCount(0);
	});
}

test('no answer about the session in the background keeps the person and the page', async ({
	page,
	server
}) => {
	await openAt0912(page);
	await expect(page.getByRole('button', { name: 'Ada Lovelace' })).toBeVisible();
	await oneTurn(page);
	server.sessionAnswer = answers.silence;
	await page.clock.fastForward(30_000);
	await expect.poll(() => server.sessionAsked).toBe(2);
	await page.clock.fastForward(5000);
	await expect(page.getByRole('button', { name: 'Ada Lovelace' })).toBeVisible();
	// The next question goes out, because the page gave up the one without an answer.
	await page.clock.fastForward(25_000);
	await expect.poll(() => server.sessionAsked).toBe(3);
});

test('a session that ended closes the page by itself', async ({ page, server }) => {
	await openAt0912(page);
	server.person = undefined;
	await afterThirtySeconds(page);
	await expect(page.getByText('Your session ended.')).toBeVisible();
	await expect(page.getByRole('heading', { level: 1 })).toBeFocused();
	await expect(page.getByRole('navigation', { name: 'Main' })).toHaveCount(0);
	await expect(page.getByRole('link', { name: 'Sign in' })).toBeVisible();
});

test('a page that did not know the person learns it by itself', async ({ page, server }) => {
	await page.clock.install();
	server.sessionAnswer = answers.databaseDown;
	await page.goto('/problems');
	await expect(band(page)).toHaveText('The database of Fixes does not answer.');
	server.sessionAnswer = undefined;
	await afterThirtySeconds(page);
	await expect(band(page)).toHaveCount(0);
	await expect(page.getByRole('button', { name: 'Ada Lovelace' })).toBeVisible();
});

test('the page of a failed sign-in asks for the server only', async ({ page, server }) => {
	await page.clock.install();
	server.person = undefined;
	const answered = page.waitForResponse('**/readyz');
	await page.goto('/sign-in-failed?reason=expired');
	// A question joins an earlier one that is still open, so the first one must be over.
	await (await answered).finished();
	await oneTurn(page);
	expect(server.asked).toBe(1);
	await afterThirtySeconds(page, ['**/readyz']);
	expect(server.asked).toBe(2);
	await setVisibility(page, 'visible');
	await expect.poll(() => server.asked).toBe(3);
	await oneTurn(page);
	expect(server.sessionAsked).toBe(0);
	await expect(page.getByRole('heading', { name: 'Fixes did not sign you in' })).toBeVisible();
});
