// The first day of an install in a real browser: the three first steps, a second Admin, a role in a Project, the audit record.
import { type Browser, type Download, type Page, expect } from '@playwright/test';
import {
	expectNoFailure,
	expectNoSideScroll,
	nameOfVisibleFocus
} from '../src/accessibility-checks';
import { type StandIns, test } from './stand-ins';

const panel = (page: Page) => page.locator('section[aria-labelledby=detail-title]');
const open = (page: Page, name: RegExp) => page.getByRole('link', { name }).click();

/** Each error of a page, also when its policy refuses something. The browser itself reports a refused call to the API. */
function collectProblems(page: Page): string[] {
	const problems: string[] = [];
	page.on('pageerror', (error) => problems.push(String(error)));
	page.on('console', (message) => {
		// The form for GitHub is a page with a policy of its own, although it is below the API.
		const { pathname } = new URL(message.location().url || 'about:blank');
		const isRefusal = pathname.startsWith('/api/v1/') && !pathname.endsWith('/form');
		if (message.type() === 'error' && !isRefusal) problems.push(message.text());
	});
	return problems;
}

async function signIn(browser: Browser, name: string) {
	const page = await (await browser.newContext()).newPage();
	const problems = collectProblems(page);
	await page.goto('/');
	await page.getByRole('link', { name: 'Sign in', exact: true }).click();
	await page.getByRole('link', { name }).click();
	await expect(page.getByRole('heading', { level: 1, name: 'Home' })).toBeVisible();
	return { page, problems };
}

/** The page of the server has no script and its own style, so these checks run here and not on the built files. */
async function checkServerPage(page: Page, githubHost: string) {
	for (const colorScheme of ['light', 'dark'] as const) {
		await page.emulateMedia({ colorScheme });
		for (const width of [1440, 320]) {
			await page.setViewportSize({ width, height: 800 });
			const state = `the page of the server, ${colorScheme}, ${String(width)} px`;
			await expectNoFailure(page, state);
			await expectNoSideScroll(page, state);
		}
		// The next stop after the text is the button.
		await page.getByRole('heading').click();
		await page.keyboard.press('Tab');
		expect(await nameOfVisibleFocus(page)).toBe(`Continue to ${githubHost}`);
	}
	await page.setViewportSize({ width: 1440, height: 900 });
}

/** The rights that GitHub gets, in the words of the panel, for example `Pull requests: write`. */
async function rightsOfForm(page: Page): Promise<string[]> {
	const manifest = await page.locator('input[name=manifest]').inputValue();
	const { default_permissions: rights } = JSON.parse(manifest) as {
		default_permissions: Record<string, string>;
	};
	const inWords = (name: string) =>
		name.charAt(0).toUpperCase() + name.slice(1).replaceAll('_', ' ');
	return Object.entries(rights)
		.map(([name, right]) => `${inWords(name)}: ${right}`)
		.toSorted();
}

/** Opens Home and the first open step, which leads to its panel. */
async function openStep(page: Page, name: string) {
	await open(page, /^Home/);
	await expect(panel(page).getByRole('listitem')).toHaveCount(3);
	await panel(page).getByRole('link', { name, exact: true }).click();
}

async function connectGithub(page: Page, github: string) {
	const githubHost = new URL(github).host;
	await openStep(page, 'Connect GitHub');
	await panel(page).getByLabel('Address', { exact: true }).fill(github);
	await panel(page).getByLabel('Organisation', { exact: true }).fill('acme');
	const promised = await panel(page).getByRole('term').allTextContents();
	await panel(page).getByRole('button', { name: 'Continue' }).click();
	await expect(page.getByText(`Sign in to ${githubHost} first.`)).toBeVisible();
	await checkServerPage(page, githubHost);
	expect(await rightsOfForm(page)).toEqual(promised.toSorted());
	await page.getByRole('button', { name: `Continue to ${githubHost}` }).click();

	// Now the browser is at GitHub, which sends it back without the session cookie.
	await page.waitForURL((url) => url.origin === github);
	await page.getByRole('button', { name: 'Create GitHub App' }).click();
	await expect(page).toHaveURL('/settings/github');
	await expect(panel(page).getByRole('link', { name: 'Fixes acme' })).toBeVisible();
	await expect(page.getByRole('heading', { level: 2, name: 'GitHub' })).toBeFocused();
	await expect(panel(page).getByText('The connection works.')).toBeVisible();
	await expect(panel(page).getByRole('listitem')).toHaveText(['acme/billing']);

	await page.reload();
	await expect(panel(page).getByRole('link', { name: 'Fixes acme' })).toBeVisible();
	// An alert of the test would come only at its end.
	await expect(panel(page).getByText('The connection works.')).toBeVisible();
	await expect(panel(page).getByRole('alert')).toHaveCount(0);
}

async function changeRole(page: Page, button: string, news: string) {
	await open(page, /^Access/);
	await panel(page)
		.getByRole('button', { name: `${button} (Grace Hopper)` })
		.click();
	await panel(page).getByRole('button', { name: 'Confirm (Grace Hopper)' }).click();
	await expect(panel(page).getByRole('status').filter({ hasText: news })).toHaveCount(1);
}

async function connectModel(page: Page, { model, modelKey }: Omit<StandIns, 'github'>) {
	await openStep(page, 'Connect a model');
	await panel(page).getByLabel('Address', { exact: true }).fill(model);
	await panel(page).getByLabel('Model name', { exact: true }).fill('team-model-high');
	await panel(page).getByLabel('Key', { exact: true }).fill(modelKey);
	await panel(page).getByRole('button', { name: 'Test' }).click();
	await expect(panel(page).getByText('The connection works.')).toBeVisible();
	await panel(page).getByRole('button', { name: 'Save' }).click();
	await expect(panel(page).getByText('Saved.', { exact: true })).toBeVisible();
}

async function addProject(page: Page) {
	await openStep(page, 'Add a Project');
	await panel(page).getByLabel('Name', { exact: true }).fill('Billing');
	// GitHub answers here, so the field suggests what the App reaches.
	await expect(page.locator('datalist option')).toHaveCount(1);
	const repository = panel(page).getByLabel('Repository', { exact: true });
	const button = panel(page).getByRole('button', { name: 'Add Project' });
	await repository.fill('acme/unknown');
	await button.click();
	await expect(panel(page).getByRole('alert')).toContainText('does not reach this repository');
	await repository.fill('ACME/billing');
	await button.click();
	await expect(page).toHaveURL(/\/projects\/[0-9a-f-]{36}\/overview$/);
	await expect(page.getByRole('heading', { level: 2, name: 'Billing' })).toBeFocused();
	await expect(panel(page).getByRole('link', { name: 'acme/billing' })).toBeVisible();
	await expect(panel(page).getByText('The connection works.')).toBeVisible();

	const notice = panel(page).getByText('Set the limits before the first Run.');
	await expect(notice).toBeVisible();
	const [runs, minutes] = ['Runs at one time', 'Minutes for each Run'].map((name) =>
		panel(page).getByLabel(name, { exact: true })
	);
	await runs?.fill('3');
	await minutes?.fill('30');
	await panel(page).getByRole('button', { name: 'Save' }).click();
	await expect(panel(page).getByText('Saved.', { exact: true })).toBeVisible();
	await expect(notice).toHaveCount(0);
	await page.reload();
	await expect(panel(page).getByText('The connection works.')).toBeVisible();
	expect(await minutes?.inputValue()).toBe('30');
	await expect(notice).toHaveCount(0);

	// No step is open any more.
	await open(page, /^Home/);
	await expect(page.getByRole('heading', { level: 2, name: 'Nothing to show yet' })).toBeVisible();
	await open(page, /^Settings/);
	await open(page, /^Audit record/);
	await panel(page).getByRole('combobox', { name: 'Project' }).selectOption('Billing');
	await panel(page).getByRole('button', { name: 'Show', exact: true }).click();
	const entries = panel(page).getByRole('listitem');
	await expect(entries).toHaveCount(2);
	await expect(entries.first()).toContainText('Project limits changed');
	await expect(entries.last()).toContainText('Project added');
	await expect(entries.last()).toContainText('Changed by Ada Lovelace');
}

/** An Admin gives Grace a role, she uses the Project with it, and her open page goes away with the role. */
async function shareProject(ada: Page, grace: Page) {
	await open(ada, /^Projects/);
	await open(ada, /^Billing/);
	await expect(ada).toHaveURL(/\/projects\/[0-9a-f-]{36}\/overview$/);
	const project = ada.url();
	const notFound = grace.getByRole('heading', { name: /^This page does not exist, or/ });
	await grace.goto(project);
	await expect(notFound).toBeVisible();

	await panel(ada).getByRole('link', { name: 'People', exact: true }).click();
	await expect(panel(ada).getByText('Nobody can approve yet.')).toBeVisible();
	const change = async (action: string, news: string) => {
		await panel(ada)
			.getByRole('button', { name: `${action} (Grace Hopper)` })
			.click();
		await panel(ada).getByRole('button', { name: 'Confirm (Grace Hopper)' }).click();
		await expect(panel(ada).getByRole('status').filter({ hasText: news })).toHaveCount(1);
	};
	await panel(ada).getByLabel('Name or email address', { exact: true }).fill('HOPPER');
	await panel(ada).getByRole('button', { name: 'Search', exact: true }).click();
	await change('Add as Maintainer', 'Grace Hopper is now a Maintainer of this Project.');
	await expect(panel(ada).getByText('so the one Maintainer can approve.')).toBeVisible();

	await grace.goto('/projects');
	await grace.getByRole('link', { name: /^Billing/ }).click();
	await expect(panel(grace).getByText('The connection works.')).toBeVisible();
	await expect(panel(grace).getByRole('button', { name: 'Save' })).toBeVisible();
	await panel(grace).getByRole('link', { name: 'People', exact: true }).click();
	await expect(panel(grace).getByRole('listitem')).toHaveText([/^Grace Hopper/]);
	await expect(panel(grace).getByRole('button')).toHaveCount(0);

	// A Viewer reads the same Project, and the open page takes the actions away.
	await panel(grace).getByRole('link', { name: 'Overview', exact: true }).click();
	await expect(panel(grace).getByRole('button', { name: 'Save' })).toBeVisible();
	await change('Make Viewer', 'Grace Hopper is now a Viewer of this Project.');
	await expect(panel(ada).getByText('Nobody can approve yet.')).toBeVisible();
	await grace.evaluate(() => void document.dispatchEvent(new Event('visibilitychange')));
	await expect(panel(grace).getByRole('button')).toHaveCount(0);
	await expect(panel(grace).getByText('Runs at one time')).toBeVisible();
	await expect(panel(grace).getByRole('heading', { name: 'Billing' })).toBeVisible();

	await change('Remove from Project', 'Grace Hopper has no role in this Project any more.');
	// The page asks for the session when its window is visible again, and nobody reloads it.
	await grace.evaluate(() => void document.dispatchEvent(new Event('visibilitychange')));
	await expect(notFound).toBeVisible();
	await expect(grace.getByRole('main')).not.toContainText(/Billing|Hopper/);
	await grace.getByRole('link', { name: 'Projects', exact: true }).click();
	await expect(grace.getByText('You have no role in Fixes yet.', { exact: false })).toBeVisible();
}

async function textOf(file: Download): Promise<string> {
	const decoder = new TextDecoder();
	const chunks: AsyncIterable<Uint8Array> = await file.createReadStream();
	let text = '';
	for await (const chunk of chunks) text += decoder.decode(chunk, { stream: true });
	return text + decoder.decode();
}

async function exportAuditRecord(page: Page, modelKey: string) {
	await open(page, /^Audit record/);
	await expect(panel(page).getByRole('listitem')).toHaveCount(7);
	await expect(panel(page).getByText('GitHub App connected').last()).toBeVisible();
	const saved = page.waitForEvent('download');
	await panel(page).getByRole('button', { name: 'Export' }).click();
	const file = await textOf(await saved);
	// The names of the columns, then the newest entry.
	const actions = file.split('\r\n').map((row) => row.split('","')[2]);
	expect(actions.slice(0, 4)).toEqual([
		'action',
		expect.any(String),
		expect.any(String),
		'role_given'
	]);
	expect(actions.filter((action) => action?.startsWith('github_'))).toHaveLength(3);
	expect(file).not.toContain(modelKey);
}

test('the first Admin sets Fixes up, and a second Admin comes and goes', async ({
	browser,
	github,
	model,
	modelKey
}) => {
	const ada = await signIn(browser, 'Ada Lovelace');
	await connectGithub(ada.page, github);

	const grace = await signIn(browser, 'Grace Hopper');
	await grace.page.goto('/settings/github');
	const notFound = grace.page.getByRole('heading', { name: /^This page does not exist, or/ });
	await expect(notFound).toBeVisible();
	await changeRole(ada.page, 'Make Admin', 'Grace Hopper is now an Admin.');
	await grace.page.reload();
	await expect(panel(grace.page).getByText('Connected on', { exact: false })).toBeVisible();

	await connectModel(ada.page, { model, modelKey });
	await exportAuditRecord(ada.page, modelKey);
	await addProject(ada.page);
	await changeRole(ada.page, 'Remove Admin', 'Grace Hopper is no longer an Admin.');
	await grace.page.reload();
	await expect(notFound).toBeVisible();
	await shareProject(ada.page, grace.page);
	expect([...ada.problems, ...grace.problems]).toEqual([]);
});
