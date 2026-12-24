import type { Page } from '@playwright/test';
import { type Answer, answers, expect, people, signInSettings, test } from './built-interface';
import type { PeoplePage } from './lib/api/client';

const NOT_FOUND = 'This page does not exist.';
const LAST_ADMIN = 'Fixes needs one Admin who can sign in. Make another person Admin first.';
const GRACE = people.withoutRole.name;
const ADA = people.admin.name;

const hedy = {
	id: '019b4f2b-1c55-7e04-b6a1-3f9d2c7e5a10',
	name: 'Hedy Lamarr',
	email: null,
	is_admin: false
};
const twoAdmins = [people.admin, { ...people.withoutRole, is_admin: true }];
/** 30 people, so that the list has a second page with 5 rows. */
const manyPeople = [
	...twoAdmins,
	...Array.from({ length: 28 }, (_, index) => ({
		id: `019b4f2c-0000-7000-8000-0000000000${String(index + 10)}`,
		name: `Person ${String(index + 10)}`,
		email: `person-${String(index + 10)}@example.com`,
		is_admin: false
	}))
];

const shell = (page: Page) => page.getByRole('navigation', { name: 'Main' });
const title = (page: Page, name: string) => page.getByRole('heading', { level: 1, name });
const panels = (page: Page) =>
	page.locator('section[aria-labelledby=list-title]').getByRole('link');
const accessLink = (page: Page) => page.getByRole('link', { name: /^Access/ });
const panel = (page: Page) => page.locator('section[aria-labelledby=detail-title]');
/** The rows of people, which are list items or table rows. */
const rows = (page: Page, name: string | RegExp) =>
	panel(page).getByRole('listitem').or(panel(page).getByRole('row')).filter({ hasText: name });
const give = (page: Page, name: string) =>
	rows(page, name).getByRole('button', { name: /^Make Admin/ });
const take = (page: Page, name: string) =>
	rows(page, name).getByRole('button', { name: /^Remove Admin/ });
const confirm = (page: Page, name: string) =>
	rows(page, name).getByRole('button', { name: /^Confirm/ });
const cancel = (page: Page, name: string) =>
	rows(page, name).getByRole('button', { name: /^Cancel/ });
const setting = (page: Page, name: keyof typeof signInSettings) =>
	panel(page).getByText(signInSettings[name], { exact: true });
const tryAgain = (page: Page) => panel(page).getByRole('button', { name: 'Try again' });
const cursorOfTheAddress = (page: Page) => new URL(page.url()).searchParams.get('cursor');

/** Does the step, then waits for the answer about the session and for one turn of the page. */
async function afterTheAnswer(page: Page, step: () => Promise<unknown>) {
	const answer = page.waitForResponse('**/api/v1/people/me');
	await step();
	await (await answer).finished();
	await page.evaluate(() => new Promise((resolve) => setTimeout(resolve)));
}

test('the Admin sees each person with the role, and the sign-in settings without a field to change them', async ({
	page,
	server
}) => {
	server.everyone = [people.admin, people.withoutRole, hedy];
	await page.goto('/settings');
	await expect(title(page, 'Settings')).toBeVisible();
	// Settings opens Personal, so that it asks for no data of people.
	expect(server.peopleAsked).toEqual([]);
	await accessLink(page).click();
	await expect(page).toHaveURL('/settings/access');
	await expect(page).toHaveTitle('Access · Fixes');
	await expect(page.getByRole('heading', { level: 2, name: 'Access' })).toBeVisible();
	await expect(panels(page)).toHaveText([/^Access/, /^Personal/]);
	await expect(accessLink(page)).toHaveAttribute('aria-current', 'true');
	await expect(panels(page).last()).not.toHaveAttribute('aria-current');

	await expect(rows(page, /Ada|Grace|Hedy/)).toHaveCount(3);
	await expect(panel(page)).toContainText('Admins come first, then the newest people.');
	await expect(rows(page, ADA)).toContainText('ada@example.com');
	await expect(rows(page, ADA)).toContainText('Admin');
	await expect(rows(page, ADA)).toContainText('You');
	// Only a hint: the server decides if this Admin is the last one.
	await expect(rows(page, ADA).getByRole('button')).toHaveCount(0);
	await expect(rows(page, GRACE)).toContainText('grace@example.com');
	await expect(rows(page, GRACE)).toContainText('No role');
	await expect(rows(page, GRACE)).not.toContainText('You');
	await expect(give(page, GRACE)).toHaveAccessibleName(/^Make Admin.*Grace Hopper/);
	await expect(rows(page, hedy.name)).toContainText('No email address');

	for (const name of ['issuer', 'client_id', 'redirect_url', 'first_admin'] as const) {
		await expect(setting(page, name)).toBeVisible();
	}
	await expect(panel(page)).toContainText('change its setting in the configuration of the install');
	const names = ['OIDC_ISSUER', 'OIDC_CLIENT_ID', 'URL + /sign-in/callback', 'FIRST_ADMIN'];
	await expect(panel(page).getByText(/^FIXES_/)).toHaveText(names.map((name) => `FIXES_${name}`));
	await expect(panel(page).locator('input, select, textarea')).toHaveCount(0);
	await expect(panel(page).getByRole('textbox')).toHaveCount(0);
	expect(server.peopleAsked).toEqual([null]);
	expect(server.settingsAsked).toBe(1);
});

test('an Admin gives the role after a confirmation in place, and Cancel or Escape changes nothing', async ({
	page,
	server
}) => {
	await page.goto('/settings/access');
	await give(page, GRACE).click();
	await expect(confirm(page, GRACE)).toBeFocused();
	await expect(give(page, GRACE)).toHaveCount(0);
	await cancel(page, GRACE).click();
	await expect(give(page, GRACE)).toBeFocused();
	await expect(confirm(page, GRACE)).toHaveCount(0);

	await give(page, GRACE).click();
	await expect(confirm(page, GRACE)).toBeFocused();
	await page.keyboard.press('Escape');
	await expect(give(page, GRACE)).toBeFocused();
	expect(server.roleChanges).toEqual([]);

	await give(page, GRACE).click();
	await confirm(page, GRACE).click();
	await expect(take(page, GRACE)).toBeFocused();
	await expect(take(page, GRACE)).toHaveAccessibleName(/^Remove Admin.*Grace Hopper/);
	await expect(rows(page, GRACE)).not.toContainText('No role');
	await expect(panel(page).getByRole('status')).toHaveText('Grace Hopper is now an Admin.');
	expect(server.roleChanges).toEqual([{ id: people.withoutRole.id, is_admin: true }]);
	// With a second Admin, the own row has the action too.
	await expect(take(page, ADA)).toBeVisible();
	await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('a change that fails shows an alert in the row, and Confirm tries again', async ({
	page,
	server
}) => {
	server.everyone = twoAdmins;
	await page.goto('/settings/access');
	server.changeAnswer = answers.networkError;
	await take(page, GRACE).click();
	await confirm(page, GRACE).click();
	const alert = rows(page, GRACE).getByRole('alert');
	await expect(alert).toBeVisible();
	await expect(alert).not.toHaveText(LAST_ADMIN);
	await expect(confirm(page, GRACE)).toBeVisible();
	expect(server.roleChanges).toHaveLength(1);

	server.changeAnswer = answers.lastAdmin;
	await confirm(page, GRACE).click();
	await expect(alert).toHaveText(LAST_ADMIN);
	await expect(confirm(page, GRACE)).toBeVisible();
	await expect(rows(page, GRACE)).not.toContainText('No role');

	server.changeAnswer = undefined;
	await confirm(page, GRACE).click();
	await expect(give(page, GRACE)).toBeFocused();
	await expect(rows(page, GRACE)).toContainText('No role');
	await expect(page.getByRole('alert')).toHaveCount(0);
	await expect(panel(page).getByRole('status')).toHaveText('Grace Hopper is no longer an Admin.');
	const change = { id: people.withoutRole.id, is_admin: false };
	expect(server.roleChanges).toEqual([change, change, change]);
});

test('an Admin who takes the own role away goes to Settings without Access', async ({
	page,
	server
}) => {
	server.everyone = twoAdmins;
	await page.goto('/problems');
	await shell(page).getByRole('link', { name: 'Settings' }).click();
	await accessLink(page).click();
	await take(page, ADA).click();
	await confirm(page, ADA).click();
	await expect(page).toHaveURL('/settings');
	await expect(title(page, 'Settings')).toBeVisible();
	await expect(panels(page)).toHaveText([/^Personal/]);
	expect(server.roleChanges).toEqual([{ id: people.admin.id, is_admin: false }]);
	expect(server.refused).toBe(0);
	// The address of Access is not in the history, because it does not exist for this person now.
	await page.goBack();
	await expect(title(page, 'Settings')).toBeVisible();
	await page.goBack();
	await expect(title(page, 'Problems')).toBeVisible();
});

test('a person without the role sees no Access on any page, and the page asks for nothing that is refused', async ({
	page,
	server
}) => {
	// With the role, the row is there: so the search below can find one.
	await page.goto('/settings');
	await expect(accessLink(page)).toBeVisible();
	expect(server.peopleAsked).toEqual([]);

	server.person = people.withoutRole;
	const addresses = ['/', '/problems', '/projects', '/outcomes', '/settings', '/settings/personal'];
	const ofAccess = ['/settings/access', '/settings/access?cursor=25%2B%2F%3D'];
	for (const path of [...addresses, ...ofAccess]) {
		await afterTheAnswer(page, () => page.goto(path));
		await expect(shell(page)).toBeVisible();
		await expect(accessLink(page), path).toHaveCount(0);
		const notFound = page.getByRole('heading', { name: NOT_FOUND });
		await expect(notFound, path).toHaveCount(ofAccess.includes(path) ? 1 : 0);
	}
	await afterTheAnswer(page, () => page.goto('/settings'));
	await expect(panels(page)).toHaveText([/^Personal/]);
	await expect(page.getByRole('main')).toContainText('Your own settings are here.');
	expect(server.refused).toBe(0);
	expect(server.peopleAsked).toEqual([]);
	expect(server.settingsAsked).toBe(0);
});

test('a role that is lost while the panel is open closes the panel at the next answer', async ({
	page,
	server
}) => {
	await page.goto('/settings/access');
	await give(page, GRACE).click();
	const asked = server.sessionAsked;
	server.person = { ...people.admin, is_admin: false };
	await confirm(page, GRACE).click();
	await expect(page.getByRole('heading', { name: NOT_FOUND })).toBeVisible();
	await expect(page).toHaveURL('/settings/access');
	await expect(accessLink(page)).toHaveCount(0);
	await expect(rows(page, GRACE)).toHaveCount(0);
	// Fixes asked again who the person is, and asked for no data after that.
	expect(server.sessionAsked).toBe(asked + 1);
	expect(server.refused).toBe(1);
});

test('a session that ends while the panel is open leads to the sign-in page and back', async ({
	page,
	server
}) => {
	server.everyone = manyPeople;
	await page.goto('/settings/access');
	await expect(rows(page, GRACE)).toBeVisible();
	server.person = undefined;
	await panel(page).getByRole('link', { name: 'Next page' }).click();
	await expect(page.getByText('Your session ended.')).toBeVisible();
	await expect(shell(page)).toHaveCount(0);
	await page.getByRole('link', { name: 'Sign in' }).click();
	await expect(rows(page, 'Person 37')).toBeVisible();
	expect(server.signIns).toEqual(['/settings/access?cursor=25%2B%2F%3D#people']);
});

test('while the people are on their way, a status says Loading and no row shows', async ({
	page,
	server
}) => {
	let release = () => {};
	const released = new Promise<void>((resolve) => (release = resolve));
	const answer: PeoplePage = { people: server.everyone, next_cursor: null };
	server.peopleAnswer = async (route) => {
		await released;
		await route.fulfill({ json: answer });
	};
	await page.goto('/settings/access');
	const loading = panel(page).getByRole('status').filter({ hasText: 'Loading' });
	await expect(loading).toBeVisible();
	await expect(setting(page, 'issuer')).toBeVisible();
	await expect(rows(page, /Ada|Grace/)).toHaveCount(0);
	await expect(panel(page).getByRole('alert')).toHaveCount(0);
	release();
	await expect(rows(page, GRACE)).toBeVisible();
	await expect(loading).toHaveCount(0);
});

const { id, email, is_admin } = people.admin;
const listWithoutName: Answer = (route) =>
	route.fulfill({ json: { people: [{ id, email, is_admin }], next_cursor: null } });

const notFromFixes = [
	{ name: 'a page of a proxy', answer: answers.proxyPage },
	{ name: 'an answer of another program', answer: answers.otherProgram },
	{ name: 'a list with a person without a name', answer: listWithoutName },
	{ name: 'no answer in 5 s', answer: answers.silence }
];

for (const { name, answer } of notFromFixes) {
	test(`${name} for the people shows an alert with Try again, and the sign-in settings still show`, async ({
		page,
		server
	}) => {
		server.peopleAnswer = answer;
		await page.goto('/settings/access');
		await expect(panel(page).getByRole('alert')).toBeVisible({ timeout: 15_000 });
		await expect(setting(page, 'issuer')).toBeVisible();
		await expect(rows(page, /Ada|Grace/)).toHaveCount(0);
		server.peopleAnswer = undefined;
		await tryAgain(page).click();
		await expect(rows(page, GRACE)).toBeVisible();
		await expect(panel(page).getByRole('alert')).toHaveCount(0);
		expect(server.peopleAsked).toEqual([null, null]);
	});

	test(`${name} for the sign-in settings shows an alert with Try again, and the people still show`, async ({
		page,
		server
	}) => {
		server.settingsAnswer = answer;
		await page.goto('/settings/access');
		await expect(panel(page).getByRole('alert')).toBeVisible({ timeout: 15_000 });
		await expect(rows(page, GRACE)).toBeVisible();
		await expect(setting(page, 'issuer')).toHaveCount(0);
		server.settingsAnswer = undefined;
		await tryAgain(page).click();
		await expect(setting(page, 'issuer')).toBeVisible();
		await expect(panel(page).getByRole('alert')).toHaveCount(0);
		expect(server.settingsAsked).toBe(2);
	});
}

test('a cursor that Fixes refuses shows an alert with the link First page', async ({
	page,
	server
}) => {
	await page.goto('/settings/access?cursor=not-a-cursor');
	await expect(panel(page).getByRole('alert')).toBeVisible();
	await expect(rows(page, /Ada|Grace/)).toHaveCount(0);
	await panel(page).getByRole('link', { name: 'First page' }).click();
	await expect(page).toHaveURL('/settings/access#people');
	await expect(rows(page, GRACE)).toBeVisible();
	await expect(panel(page).getByRole('alert')).toHaveCount(0);
	expect(server.peopleAsked).toEqual(['not-a-cursor', null]);
});

test('more than 25 people are on pages that are addresses, so Back works', async ({
	page,
	server
}) => {
	server.everyone = manyPeople;
	const next = panel(page).getByRole('link', { name: 'Next page' });
	const first = panel(page).getByRole('link', { name: 'First page' });
	const part = panel(page).getByRole('heading', { name: 'People' });
	await page.goto('/settings/access');
	await expect(rows(page, /Person \d\d/)).toHaveCount(23);
	await expect(rows(page, ADA)).toBeVisible();

	await next.click();
	await expect(rows(page, /Person \d\d/)).toHaveCount(5);
	// The reader stays at the people, and does not start again at the top of Fixes.
	await expect(part).toBeFocused();
	await expect(part).toBeInViewport();
	await expect(rows(page, 'Person 37')).toBeVisible();
	await expect(rows(page, ADA)).toHaveCount(0);
	await expect(next).toHaveCount(0);
	// The cursor has the signs `+`, `/` and `=`, which the address and the request must keep.
	expect(cursorOfTheAddress(page)).toBe('25+/=');
	expect(server.peopleAsked).toEqual([null, '25+/=']);

	await page.goBack();
	await expect(rows(page, /Person \d\d/)).toHaveCount(23);
	await expect(page).toHaveURL('/settings/access');
	await page.goForward();
	await expect(rows(page, 'Person 37')).toBeVisible();
	await first.click();
	await expect(page).toHaveURL('/settings/access#people');
	await expect(part).toBeFocused();
	await expect(rows(page, /Person \d\d/)).toHaveCount(23);
	await expect(rows(page, 'Person 37')).toHaveCount(0);
});

test('on a later page, a new Admin can lose the role again, and the next page starts without that news', async ({
	page,
	server
}) => {
	server.everyone = manyPeople;
	const news = panel(page).getByRole('status');
	await page.goto('/settings/access');
	await panel(page).getByRole('link', { name: 'Next page' }).click();
	await give(page, 'Person 37').click();
	await confirm(page, 'Person 37').click();
	// No other Admin is on this page, but the first page has two.
	await expect(take(page, 'Person 37')).toBeFocused();
	await expect(news).toHaveText('Person 37 is now an Admin.');
	await panel(page).getByRole('link', { name: 'First page' }).click();
	await expect(rows(page, ADA)).toBeVisible();
	await expect(news).toHaveText('');
});

test('with the server away, the band gives the time when the people were loaded', async ({
	page,
	server
}) => {
	await page.clock.install({ time: new Date('2026-12-23T09:12:00Z') });
	const afterReadyz = async (step: () => Promise<unknown>) => {
		const answered = page.waitForResponse('**/readyz');
		await step();
		await (await answered).finished();
		// One turn, because a question joins an earlier one that is still open.
		await page.evaluate(() => new Promise((resolve) => setTimeout(resolve)));
	};
	await afterReadyz(() => page.goto('/settings/access'));
	await expect(rows(page, GRACE)).toBeVisible();
	// Two more answers of the server, at 09:12:30 and at 09:13:00: the people are still from 09:12.
	for (const asked of [2, 3]) {
		await afterReadyz(() => page.clock.fastForward(30_000));
		expect(server.asked).toBe(asked);
	}
	server.answer = answers.networkError;
	await page.clock.fastForward(30_000);
	await expect(page.getByRole('alert')).toHaveText(
		"Fixes can't be reached. What you see is from 09:12."
	);
	await expect(rows(page, GRACE)).toBeVisible();

	// Another page shows nothing of 09:12, so the band gives the last answer of the server again.
	await shell(page).getByRole('link', { name: 'Problems' }).click();
	await expect(title(page, 'Problems')).toBeVisible();
	await expect(page.getByRole('alert')).toHaveText(
		"Fixes can't be reached. What you see is from 09:13."
	);
});
