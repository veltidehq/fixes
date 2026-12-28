// Browser tests: the time of the data in the band while the server is away.
import type { Page } from '@playwright/test';
import { answers, expect, held, people, signInSettings, test } from './built-interface';
import { billing } from './built-projects';
import { appLink, connectedByMarta } from './github-panel';
import { NOT_SAVED, SAVED, address, alert, news, save, savedByMarta } from './model-panel';

const START = new Date('2026-12-23T09:12:00Z');

const panel = (page: Page) => page.locator('section[aria-labelledby=detail-title]');
const row = (page: Page) =>
	panel(page).getByRole('listitem').filter({ hasText: people.withoutRole.name });

const expectSettings = (page: Page) =>
	expect(panel(page).getByText(signInSettings.issuer)).toBeVisible();

/** Does the step, then waits for the answer to /readyz and for one turn of the page. */
async function afterReadyz(page: Page, step: () => Promise<unknown>) {
	const answered = page.waitForResponse('**/readyz');
	await step();
	await (await answered).finished();
	// One turn, because a question joins an earlier one that is still open.
	await page.evaluate(() => new Promise((resolve) => setTimeout(resolve)));
}

async function openProblems(page: Page) {
	await page.getByRole('link', { name: 'Problems' }).click();
	await expect(page.getByRole('heading', { level: 1, name: 'Problems' })).toBeVisible();
}

/** The band of the server says that what the person sees is from this time. */
const expectTime = (page: Page, time: string) =>
	expect(
		page.getByRole('main').getByRole('alert').filter({ hasText: 'What you see is' })
	).toHaveText(`Fixes can't be reached. What you see is from ${time}.`);

test('with the server away, the band gives the time when the people were loaded', async ({
	page,
	server
}) => {
	await page.clock.install({ time: START });
	await afterReadyz(page, () => page.goto('/settings/access'));
	await expect(row(page)).toBeVisible();
	await expectSettings(page);
	// Two more answers of the server, at 09:12:30 and at 09:13:00: the people are still from 09:12.
	for (const asked of [2, 3]) {
		await afterReadyz(page, () => page.clock.fastForward(30_000));
		expect(server.asked).toBe(asked);
	}
	server.answer = answers.networkError;
	await page.clock.fastForward(30_000);
	await expectTime(page, '09:12');
	await expect(row(page)).toBeVisible();

	// Another page shows nothing of 09:12, so the band gives the last answer of the server again.
	await openProblems(page);
	await expectTime(page, '09:13');
});

test('with the server away, the band gives the time when the entries were loaded', async ({
	page,
	server
}) => {
	const entries = panel(page).getByRole('listitem');
	await page.clock.install({ time: START });
	await afterReadyz(page, () => page.goto('/settings/audit-record'));
	await expect(entries).toHaveCount(3);
	// Two more answers of the server, the last one at 09:13: the entries are still from 09:12.
	for (const asked of [2, 3]) {
		await afterReadyz(page, () => page.clock.fastForward(30_000));
		expect(server.asked).toBe(asked);
	}
	server.answer = answers.networkError;
	await page.clock.fastForward(30_000);
	await expectTime(page, '09:12');
	await expect(entries).toHaveCount(3);
});

test('with the server away, the band gives the time when the model settings were loaded or saved', async ({
	page,
	server
}) => {
	server.model.connection = savedByMarta;
	await page.clock.install({ time: START });
	await afterReadyz(page, () => page.goto('/settings/model'));
	await expect(address(page)).toBeVisible();
	// Two more answers of the server, the last one at 09:13: the settings are still from 09:12.
	await afterReadyz(page, () => page.clock.fastForward(30_000));
	await afterReadyz(page, () => page.clock.fastForward(30_000));
	server.answer = answers.networkError;
	await page.clock.fastForward(30_000);
	await expectTime(page, '09:12');

	// A save without an answer leaves the settings of 09:12 in the page.
	server.model.saveAnswer = answers.networkError;
	await save(page).click();
	await expect(alert(page)).toHaveText(NOT_SAVED);
	await expectTime(page, '09:12');

	// The answer to a save has the settings of that moment.
	server.model.saveAnswer = undefined;
	await save(page).click();
	await expect(news(page, SAVED)).toBeVisible();
	await expectTime(page, '09:13');
	await openProblems(page);
	await expectTime(page, '09:13');
});

test('with the server away, the band gives the time when the GitHub settings were loaded', async ({
	page,
	server
}) => {
	server.github.connection = connectedByMarta;
	await page.clock.install({ time: START });
	await afterReadyz(page, () => page.goto('/settings/github'));
	await expect(appLink(page)).toBeVisible();
	// Two more answers of the server, the last one at 09:13: the settings are still from 09:12.
	await afterReadyz(page, () => page.clock.fastForward(30_000));
	await afterReadyz(page, () => page.clock.fastForward(30_000));
	server.answer = answers.networkError;
	await page.clock.fastForward(30_000);
	await expectTime(page, '09:12');
	await openProblems(page);
	await expectTime(page, '09:13');
});

test('with the server away, the band gives the time when the Projects were loaded', async ({
	page,
	server
}) => {
	server.projects.all = [billing];
	await page.clock.install({ time: START });
	await afterReadyz(page, () => page.goto('/projects'));
	await expect(page.getByRole('link', { name: /^Billing/ })).toBeVisible();
	// Two more answers of the server, the last one at 09:13: the list is still from 09:12.
	await afterReadyz(page, () => page.clock.fastForward(30_000));
	await afterReadyz(page, () => page.clock.fastForward(30_000));
	server.answer = answers.networkError;
	await page.clock.fastForward(30_000);
	await expectTime(page, '09:12');
	await openProblems(page);
	await expectTime(page, '09:13');
});

test('with the server away, the band gives the time when the first steps were loaded', async ({
	page,
	server
}) => {
	await page.clock.install({ time: START });
	await afterReadyz(page, () => page.goto('/'));
	await expect(panel(page).getByRole('listitem')).toHaveCount(3);
	await afterReadyz(page, () => page.clock.fastForward(30_000));
	await afterReadyz(page, () => page.clock.fastForward(30_000));
	server.answer = answers.networkError;
	await page.clock.fastForward(30_000);
	await expectTime(page, '09:12');
	await openProblems(page);
	await expectTime(page, '09:13');
});

test('an add that ends after the person left the Projects gives no time to another page', async ({
	page,
	server
}) => {
	await page.clock.install({ time: START });
	await afterReadyz(page, () => page.goto('/projects/new'));
	const late = held(server.projects.sendAdd);
	server.projects.addAnswer = late.answer;
	await page.getByLabel('Name', { exact: true }).fill('Billing');
	await page.getByLabel('Repository', { exact: true }).fill('acme/billing');
	await page.getByRole('button', { name: 'Add Project' }).click();
	await expect.poll(() => server.projects.asked.some(({ method }) => method === 'POST')).toBe(true);
	await afterReadyz(page, () => openProblems(page));
	const answered = page.waitForResponse('**/api/v1/projects');
	late.release();
	await (await answered).finished();
	await afterReadyz(page, () => page.clock.fastForward(30_000));
	await afterReadyz(page, () => page.clock.fastForward(30_000));
	server.answer = answers.networkError;
	await page.clock.fastForward(30_000);
	await expectTime(page, '09:13');
});

test('a save that ends after the person left the panel gives no time to another page', async ({
	page,
	server
}) => {
	server.model.connection = savedByMarta;
	await page.clock.install({ time: START });
	await afterReadyz(page, () => page.goto('/settings/model'));
	const late = held(server.model.sendSettings);
	server.model.saveAnswer = late.answer;
	await save(page).click();
	await afterReadyz(page, () => openProblems(page));
	const answered = page.waitForResponse('**/api/v1/model-settings');
	late.release();
	await (await answered).finished();
	// Two more answers of the server, the last one at 09:13.
	await afterReadyz(page, () => page.clock.fastForward(30_000));
	await afterReadyz(page, () => page.clock.fastForward(30_000));
	server.answer = answers.networkError;
	await page.clock.fastForward(30_000);
	await expectTime(page, '09:13');
});

test('people who come after the person left the panel give no time to another page', async ({
	page,
	server
}) => {
	await page.clock.install({ time: START });
	const list = held((route) =>
		route.fulfill({ json: { people: server.everyone, next_cursor: null } })
	);
	server.peopleAnswer = list.answer;
	await afterReadyz(page, () => page.goto('/settings/access'));
	await expect.poll(() => server.peopleAsked).toEqual([null]);
	await afterReadyz(page, () => openProblems(page));
	const answered = page.waitForResponse('**/api/v1/people');
	list.release();
	await (await answered).finished();
	// Two more answers of the server, the last one at 09:13.
	await afterReadyz(page, () => page.clock.fastForward(30_000));
	await afterReadyz(page, () => page.clock.fastForward(30_000));
	server.answer = answers.networkError;
	await page.clock.fastForward(30_000);
	await expectTime(page, '09:13');
});

test('sign-in settings that load later do not change the time of the people', async ({
	page,
	server
}) => {
	await page.clock.install({ time: START });
	server.settingsAnswer = answers.databaseDown;
	await afterReadyz(page, () => page.goto('/settings/access'));
	await expect(row(page)).toBeVisible();
	const tryAgain = panel(page).getByRole('button', { name: 'Try again (Sign-in settings)' });
	await expect(tryAgain).toBeVisible();
	await afterReadyz(page, () => page.clock.fastForward(60_000));
	server.settingsAnswer = undefined;
	await tryAgain.click();
	await expectSettings(page);
	server.answer = answers.networkError;
	await page.clock.fastForward(30_000);
	await expectTime(page, '09:12');
});
