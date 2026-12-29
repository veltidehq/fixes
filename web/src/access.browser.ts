// Browser tests: the people, their role and the sign-in settings in the Access panel.
import type { Locator, Page } from '@playwright/test';
import { type Answer, answers, expect, people, signInSettings, test } from './built-interface';
import type { PeoplePage } from './lib/api/client';
import { ADMIN_SUMMARY } from './github-panel';

const NOT_FOUND =
	'This page does not exist, or you have no access to its Project. Ask a Maintainer.';
const LAST_ADMIN = 'Fixes needs one Admin who can sign in. Make another person Admin first.';
const NOT_CONFIRMED = 'Fixes did not confirm this change. Try again.';
const NO_PEOPLE = 'Fixes did not get the people.';
const NO_SETTINGS = 'Fixes did not get the sign-in settings.';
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
/** A paragraph, so a text that is hidden from a screen reader does not count. */
const adminInWords = (page: Page, name: string) =>
	rows(page, name)
		.getByRole('paragraph')
		.filter({ hasText: /^Admin$/ });
/** A text that only a screen reader gets is visible for Playwright, but has a size of 1 px. */
const sizeOf = async (text: Locator) => (await text.boundingBox()) ?? { width: 0, height: 0 };
const cursorOfTheAddress = (page: Page) => new URL(page.url()).searchParams.get('cursor');

/** Each main title that the page shows, also one that is there only for a moment. */
async function recordTitles(page: Page): Promise<() => Promise<string[]>> {
	await page.addInitScript(() => {
		const titles: string[] = [];
		const record = () => {
			const title = document.querySelector('h1')?.textContent;
			if (!title || title === titles.at(-1)) return;
			titles.push(title);
			sessionStorage.setItem('titles-of-the-test', titles.join('\n'));
		};
		new MutationObserver(record).observe(document, {
			childList: true,
			subtree: true,
			characterData: true
		});
	});
	return () => page.evaluate(() => sessionStorage.getItem('titles-of-the-test')?.split('\n') ?? []);
}

const oneTurn = (page: Page) =>
	page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 50)));

/** Does the step, then waits for the answer about the session and for one turn of the page. */
async function afterTheAnswer(page: Page, step: () => Promise<unknown>) {
	const answer = page.waitForResponse('**/api/v1/people/me');
	await step();
	await (await answer).finished();
	await oneTurn(page);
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
	await expect(page.getByRole('main')).toContainText(ADMIN_SUMMARY);
	await accessLink(page).click();
	await expect(page).toHaveURL('/settings/access');
	await expect(page).toHaveTitle('Access · Fixes');
	await expect(page.getByRole('heading', { level: 2, name: 'Access' })).toBeVisible();
	await expect(panels(page)).toHaveText([
		/^GitHub/,
		/^Model/,
		/^Access/,
		/^Audit record/,
		/^Personal/
	]);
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
	await expect(rows(page, GRACE)).toContainText('Not an Admin');
	await expect(rows(page, GRACE)).not.toContainText('You');
	await expect(give(page, GRACE)).toHaveAccessibleName(/^Make Admin.*Grace Hopper/);
	await expect(rows(page, hedy.name)).toContainText('No email address');

	for (const name of ['issuer', 'client_id', 'redirect_url', 'first_admin'] as const) {
		await expect(setting(page, name)).toBeVisible();
	}
	await expect(panel(page)).toContainText('change its setting in the configuration of the install');
	// The label, the setting to change and the value, which must belong together.
	await expect(panel(page).locator('dl > div')).toHaveText([
		'Issuer of the identity provider FIXES_OIDC_ISSUER https://accounts.example',
		'Client ID FIXES_OIDC_CLIENT_ID fixes-of-the-company',
		'Redirect address FIXES_URL + /sign-in/callback https://fixes.example/sign-in/callback',
		'First Admin FIXES_FIRST_ADMIN subject-of-ada'
	]);
	await expect(panel(page).locator('input, select, textarea')).toHaveCount(0);
	await expect(panel(page).getByRole('textbox')).toHaveCount(0);
	expect(server.peopleAsked).toEqual([null]);
	expect(server.settingsAsked).toBe(1);
});

test('the people keep the order of Fixes, and each one has the role in words', async ({
	page,
	server
}) => {
	// Not the order of the names, in either direction.
	server.everyone = [{ ...hedy, is_admin: true }, people.admin, people.withoutRole];
	await page.goto('/settings/access');
	await expect(rows(page, /Ada|Grace|Hedy/)).toHaveText([/^Hedy/, /^Ada/, /^Grace/]);
	await expect(adminInWords(page, hedy.name)).toBeVisible();
	await expect(adminInWords(page, ADA)).toBeVisible();
	await expect(adminInWords(page, GRACE)).toHaveCount(0);
	const notAdmin = rows(page, GRACE)
		.getByRole('paragraph')
		.filter({ hasText: /^Not an Admin$/ });
	await expect(notAdmin).toBeVisible();
	for (const role of [adminInWords(page, hedy.name), adminInWords(page, ADA), notAdmin]) {
		expect((await sizeOf(role)).width).toBeGreaterThan(20);
	}
	await expect(rows(page, ADA)).toContainText('You');
	await expect(rows(page, hedy.name)).not.toContainText('You');
});

test('the only Admin has no action, also when the list has more than one page', async ({
	page,
	server
}) => {
	server.everyone = [people.admin, ...manyPeople.slice(2)];
	await page.goto('/settings/access');
	await expect(give(page, 'Person 10')).toBeVisible();
	await expect(rows(page, ADA).getByRole('button')).toHaveCount(0);
});

test('an Admin gives the role after a confirmation in place, and Cancel or Escape changes nothing', async ({
	page,
	server
}) => {
	await page.goto('/settings/access');
	await give(page, GRACE).click();
	await expect(confirm(page, GRACE)).toBeFocused();
	await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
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
	await expect(adminInWords(page, GRACE)).toBeVisible();
	await expect(panel(page).getByRole('status')).toHaveText('Grace Hopper is now an Admin.');
	expect(server.roleChanges).toEqual([{ id: people.withoutRole.id, is_admin: true }]);
	// With a second Admin, the own row has the action too.
	await expect(take(page, ADA)).toBeVisible();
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
	await expect(alert).toHaveText(NOT_CONFIRMED);
	const effect = /^Grace Hopper \(grace@example\.com\) loses the role Admin/;
	await expect(confirm(page, GRACE)).toHaveAccessibleDescription(effect);
	const sentence = rows(page, GRACE).getByText(effect);
	await expect(sentence).toBeVisible();
	expect((await sizeOf(sentence)).height).toBeGreaterThan(10);
	expect(server.roleChanges).toHaveLength(1);

	server.changeAnswer = answers.lastAdmin;
	await confirm(page, GRACE).click();
	await expect(alert).toHaveText(LAST_ADMIN);
	await expect(confirm(page, GRACE)).toBeVisible();
	await expect(adminInWords(page, GRACE)).toBeVisible();
	// The sentence of the last Admin is only for that refusal.
	server.changeAnswer = answers.databaseDown;
	await confirm(page, GRACE).click();
	await expect(alert).toHaveText(NOT_CONFIRMED);

	server.changeAnswer = undefined;
	await confirm(page, GRACE).click();
	await expect(give(page, GRACE)).toBeFocused();
	await expect(rows(page, GRACE)).toContainText('Not an Admin');
	await expect(page.getByRole('alert')).toHaveCount(0);
	await expect(panel(page).getByRole('status')).toHaveText('Grace Hopper is no longer an Admin.');
	const change = { id: people.withoutRole.id, is_admin: false };
	expect(server.roleChanges).toEqual([change, change, change, change]);
});

test('an Admin who takes the own role away goes to Settings without Access', async ({
	page,
	server
}) => {
	server.everyone = twoAdmins;
	const titles = await recordTitles(page);
	await page.goto('/problems');
	await shell(page).getByRole('link', { name: 'Settings' }).click();
	await accessLink(page).click();
	await expect(setting(page, 'issuer')).toBeVisible();
	await take(page, ADA).click();
	await confirm(page, ADA).click();
	await expect(page).toHaveURL('/settings');
	await expect(title(page, 'Settings')).toBeVisible();
	await expect(panels(page)).toHaveText([/^Personal/]);
	// The address changes before the role, so the page that does not exist never shows.
	expect(await titles()).toEqual(['Problems', 'Settings']);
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
		await expect(page.getByRole('main'), path).not.toContainText('Access');
		const notFound = page.getByRole('heading', { name: NOT_FOUND });
		await expect(notFound, path).toHaveCount(ofAccess.includes(path) ? 1 : 0);
	}
	await afterTheAnswer(page, () => page.goto('/settings'));
	await expect(panels(page)).toHaveText([/^Personal/]);
	await expect(page.getByRole('main')).toContainText('Your own settings are here.');
	// NOTE: the proof is `refused`, because the fake server refuses a person without the role before it counts.
	expect(server.refused).toBe(0);
});

test('a role that is lost while the panel is open closes the panel at the next answer', async ({
	page,
	server
}) => {
	await page.goto('/settings/access');
	// The sign-in settings too, because a question that is still open would be refused as well.
	await expect(setting(page, 'issuer')).toBeVisible();
	await give(page, GRACE).click();
	const asked = server.sessionAsked;
	server.person = { ...people.admin, is_admin: false };
	await confirm(page, GRACE).click();
	await expect(page.getByRole('heading', { name: NOT_FOUND })).toBeVisible();
	await expect(page).toHaveURL('/settings/access');
	await expect(accessLink(page)).toHaveCount(0);
	await expect(rows(page, GRACE)).toHaveCount(0);
	// Fixes asked again who the person is, and asked for no data after that.
	await oneTurn(page);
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
	await expect(setting(page, 'issuer')).toBeVisible();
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
		await expect(panel(page).getByRole('alert')).toHaveText(NO_PEOPLE, { timeout: 15_000 });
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
		await expect(panel(page).getByRole('alert')).toHaveText(NO_SETTINGS, { timeout: 15_000 });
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
	const alert = panel(page).getByRole('alert');
	await expect(alert).toHaveText('This address is not a page of the list.');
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
	// So low that the title People is in the window only after a scroll.
	await page.setViewportSize({ width: 1440, height: 400 });
	await page.goto('/settings/access');
	await expect(rows(page, /Person \d\d/)).toHaveCount(23);
	await expect(rows(page, ADA)).toBeVisible();
	await expect(first).toHaveCount(0);
	await expect(part).not.toBeInViewport();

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
