// Browser tests: late answers, focus and confirmation in the Access panel.
import type { Page } from '@playwright/test';
import { answers, expect, held, people, signInSettings, test } from './built-interface';
import { asMe } from './built-project-people';

const GRACE = people.withoutRole.name;
const ADA = people.admin.name;
const LIME = 'rgb(200, 241, 105)';
const earlierAdmin = {
	id: '019b4f2b-1c55-7e04-b6a1-3f9d2c7e5a10',
	name: 'Hedy Lamarr',
	email: null,
	is_admin: true
};

const panel = (page: Page) => page.locator('section[aria-labelledby=detail-title]');
const row = (page: Page, name: string) =>
	panel(page).getByRole('listitem').filter({ hasText: name });
const button = (page: Page, name: string) => panel(page).getByRole('button', { name });
const part = (page: Page, name: string) => page.getByRole('heading', { level: 3, name });
const notFound = (page: Page) =>
	page.getByRole('heading', {
		name: 'This page does not exist, or you have no access to its Project. Ask a Maintainer.'
	});
/** A question that is still open when the role or the session goes away would be refused too. */
const expectSettings = (page: Page) =>
	expect(panel(page).getByText(signInSettings.issuer)).toBeVisible();
const oneTurn = (page: Page) =>
	page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 50)));

/** Lime is for the one main action of a page, and this panel has none. */
async function expectNoLimeButton(page: Page, buttons: number) {
	await expect(panel(page).getByRole('button')).toHaveCount(buttons);
	for (const one of await panel(page).getByRole('button').all()) {
		await expect(one).not.toHaveCSS('background-color', LIME);
	}
}

test('an answer to an earlier page does not replace the open page', async ({ page, server }) => {
	const old = held((route) =>
		route.fulfill({ json: { people: [earlierAdmin], next_cursor: null } })
	);
	server.peopleAnswer = old.answer;
	await page.goto('/settings/access?cursor=25%2B%2F%3D');
	await expect.poll(() => server.peopleAsked).toEqual(['25+/=']);
	server.peopleAnswer = undefined;
	// The same document, as Back and Forward do it.
	await page.getByRole('link', { name: /^Access/ }).click();
	await expect(page).toHaveURL('/settings/access');
	await expect(row(page, GRACE)).toBeVisible();
	const answered = page.waitForResponse('**/api/v1/people?cursor=*');
	old.release();
	await (await answered).finished();
	await oneTurn(page);
	await expect(row(page, GRACE)).toBeVisible();
	await expect(row(page, earlierAdmin.name)).toHaveCount(0);
});

test('the confirmation names the person, the address and the effect', async ({ page, server }) => {
	server.everyone = [people.admin, earlierAdmin, people.withoutRole];
	await page.goto('/settings/access');
	await expectNoLimeButton(page, 3);
	for (const [action, name, sentence] of [
		['Make Admin', GRACE, /Grace Hopper \(grace@example\.com\).* can then do everything in Fixes/],
		['Remove Admin', earlierAdmin.name, /Hedy Lamarr \(No email address\) loses the role Admin/],
		['Remove Admin', ADA, /^You, Ada Lovelace \(ada@example\.com\), lose the role Admin/]
	] as const) {
		await button(page, `${action} (${name})`).click();
		// The focus goes to Confirm, so a screen reader must read the sentence with it.
		await expect(button(page, `Confirm (${name})`)).toHaveAccessibleDescription(sentence);
	}
	await expectNoLimeButton(page, 6);
	await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
	// The own row has the action, because an Admin of an earlier provider is in the list too.
	server.changeAnswer = answers.lastAdmin;
	await button(page, `Confirm (${ADA})`).click();
	await expect(row(page, ADA).getByRole('alert')).toContainText('Make another person Admin first.');
	await expect(page).toHaveURL('/settings/access');
});

test('a change that is on its way is sent one time, and Cancel does not hide it', async ({
	page,
	server
}) => {
	const change = held((route) =>
		route.fulfill({ json: { ...people.withoutRole, is_admin: true } })
	);
	server.changeAnswer = change.answer;
	await page.goto('/settings/access');
	await button(page, `Make Admin (${GRACE})`).click();
	await page.keyboard.press('Enter');
	const sending = button(page, `Changing… (${GRACE})`);
	await expect(sending).toBeFocused();
	await page.keyboard.press('Enter');
	await page.keyboard.press('Escape');
	await button(page, `Cancel (${GRACE})`).focus();
	await page.keyboard.press('Enter');
	await expect(sending).toBeVisible();
	change.release();
	await expect(button(page, `Remove Admin (${GRACE})`)).toBeFocused();
	expect(server.roleChanges).toHaveLength(1);
});

test('an answer about an earlier change does not take the focus from another row', async ({
	page,
	server
}) => {
	server.everyone = [people.admin, earlierAdmin, people.withoutRole];
	const change = held((route) =>
		route.fulfill({ json: { ...people.withoutRole, is_admin: true } })
	);
	server.changeAnswer = change.answer;
	await page.goto('/settings/access');
	await button(page, `Make Admin (${GRACE})`).click();
	await page.keyboard.press('Enter');
	await button(page, `Remove Admin (${earlierAdmin.name})`).click();
	const other = button(page, `Confirm (${earlierAdmin.name})`);
	await expect(other).toBeFocused();
	change.release();
	await expect(button(page, `Remove Admin (${GRACE})`)).toBeVisible();
	await oneTurn(page);
	await expect(other).toBeFocused();
});

test('an answer about a change does not take the focus from a link', async ({ page, server }) => {
	const change = held((route) =>
		route.fulfill({ json: { ...people.withoutRole, is_admin: true } })
	);
	server.changeAnswer = change.answer;
	await page.goto('/settings/access');
	await button(page, `Make Admin (${GRACE})`).click();
	await page.keyboard.press('Enter');
	const problems = page.getByRole('link', { name: 'Problems' });
	await problems.focus();
	change.release();
	await expect(button(page, `Remove Admin (${GRACE})`)).toBeVisible();
	await oneTurn(page);
	await expect(problems).toBeFocused();
});

test('a question that closes because of another change gives the focus to that row', async ({
	page,
	server
}) => {
	server.everyone = [people.admin, { ...people.withoutRole, is_admin: true }];
	const change = held((route) => route.fulfill({ json: people.withoutRole }));
	server.changeAnswer = change.answer;
	await page.goto('/settings/access');
	await button(page, `Remove Admin (${GRACE})`).click();
	await page.keyboard.press('Enter');
	await button(page, `Remove Admin (${ADA})`).click();
	await expect(button(page, `Confirm (${ADA})`)).toBeFocused();
	change.release();
	await expect(button(page, `Make Admin (${GRACE})`)).toBeFocused();
	await expect(row(page, ADA).getByRole('button')).toHaveCount(0);
});

for (const { name, answer } of [
	{ name: 'an answer of another program', answer: answers.otherProgram },
	{ name: 'no answer in 5 s', answer: answers.silence }
]) {
	test(`${name} to a change shows an alert, which is gone when the question opens again`, async ({
		page,
		server
	}) => {
		server.changeAnswer = answer;
		await page.goto('/settings/access');
		await button(page, `Make Admin (${GRACE})`).click();
		await button(page, `Confirm (${GRACE})`).click();
		const alert = row(page, GRACE).getByRole('alert');
		await expect(alert).toBeVisible({ timeout: 15_000 });
		await expect(row(page, GRACE)).toContainText('Not an Admin');
		await expect(panel(page).getByRole('status')).toHaveText('');
		await button(page, `Cancel (${GRACE})`).focus();
		await page.keyboard.press('Escape');
		await expect(button(page, `Make Admin (${GRACE})`)).toBeFocused();
		await page.keyboard.press('Enter');
		await expect(button(page, `Confirm (${GRACE})`)).toBeFocused();
		await expect(alert).toHaveCount(0);
	});
}

test('Confirm says a second equal failure again', async ({ page, server }) => {
	server.changeAnswer = answers.networkError;
	await page.goto('/settings/access');
	await button(page, `Make Admin (${GRACE})`).click();
	await page.keyboard.press('Enter');
	const alert = row(page, GRACE).getByRole('alert');
	await expect(alert).toBeVisible();
	const announced = await alert.elementHandle();
	await page.keyboard.press('Enter');
	// A screen reader says an alert again only when it is a new element.
	await expect.poll(() => announced?.evaluate((element) => element.isConnected)).toBe(false);
	await expect(alert).toBeVisible();
	expect(server.roleChanges).toHaveLength(2);
});

test('a list or settings without one field are not from Fixes', async ({ page, server }) => {
	const without = (whole: Record<string, unknown>, field: string) =>
		Object.fromEntries(Object.entries(whole).filter(([name]) => name !== field));
	const list = { people: [people.admin], next_cursor: null };
	const lists = [
		without(list, 'next_cursor'),
		...['id', 'email', 'is_admin'].map((field) => ({
			...list,
			people: [people.admin, without(people.withoutRole, field)]
		}))
	];
	for (const json of lists) {
		server.peopleAnswer = (route) => route.fulfill({ json });
		await page.goto('/settings/access');
		await expect(panel(page).getByRole('alert'), JSON.stringify(json)).toBeVisible();
		await expect(panel(page).getByRole('listitem')).toHaveCount(0);
	}
	server.peopleAnswer = undefined;
	for (const field of Object.keys(signInSettings)) {
		server.settingsAnswer = (route) => route.fulfill({ json: without(signInSettings, field) });
		await page.goto('/settings/access');
		await expect(panel(page).getByRole('alert'), field).toBeVisible();
		await expect(row(page, GRACE)).toBeVisible();
	}
});

test('while only the sign-in settings are on their way, a status says Loading', async ({
	page,
	server
}) => {
	const settings = held((route) => route.fulfill({ json: signInSettings }));
	server.settingsAnswer = settings.answer;
	await page.goto('/settings/access');
	await expect(row(page, GRACE)).toBeVisible();
	await expect(panel(page).getByRole('status')).toHaveText('Loading');
	settings.release();
	await expectSettings(page);
	await expect(panel(page).getByRole('status')).toHaveText('');
});

test('the skeleton is hidden from a screen reader', async ({ page, server }) => {
	server.peopleAnswer = answers.silence;
	server.settingsAnswer = answers.silence;
	await page.goto('/settings/access');
	await expect(panel(page).getByRole('status')).toHaveText('Loading');
	const skeletons = panel(page).locator('div[aria-hidden=true]');
	await expect(skeletons).toHaveCount(2);
	for (const skeleton of await skeletons.all()) {
		await expect(skeleton).toHaveText('');
		expect((await skeleton.boundingBox())?.height).toBeGreaterThan(100);
	}
	const animations = await page.evaluate(() => document.getAnimations().length);
	expect(animations, 'the skeleton is still').toBe(0);
});

test('Try again says a second failure again, and then moves the focus to the part', async ({
	page,
	server
}) => {
	server.peopleAnswer = answers.databaseDown;
	await page.goto('/settings/access');
	const alert = panel(page).getByRole('alert');
	const announced = await alert.elementHandle();
	await button(page, 'Try again').focus();
	await page.keyboard.press('Enter');
	// A screen reader says an alert again only when it is a new element.
	await expect.poll(() => announced?.evaluate((element) => element.isConnected)).toBe(false);
	await expect(alert).toBeVisible();
	await expect(button(page, 'Try again')).toBeFocused();
	server.peopleAnswer = undefined;
	await page.keyboard.press('Enter');
	await expect(row(page, GRACE)).toBeVisible();
	await expect(part(page, 'People')).toBeFocused();
});

test('a role that is lost moves the focus to the title that takes the place of the panel', async ({
	page,
	server
}) => {
	await page.goto('/settings/access');
	await expectSettings(page);
	await button(page, `Make Admin (${GRACE})`).click();
	server.person = { ...people.admin, is_admin: false };
	await page.keyboard.press('Enter');
	await expect(notFound(page)).toBeFocused();
});

test('a role that is lost takes no focus from a control outside the panel', async ({
	page,
	server
}) => {
	await page.goto('/settings/access');
	await expectSettings(page);
	await button(page, `Make Admin (${GRACE})`).click();
	const withoutRole = { ...people.admin, is_admin: false };
	server.person = withoutRole;
	const session = held((route) => route.fulfill({ json: asMe(withoutRole) }));
	server.sessionAnswer = session.answer;
	await page.keyboard.press('Enter');
	const problems = page.getByRole('link', { name: 'Problems' });
	await problems.focus();
	session.release();
	await expect(notFound(page)).toBeVisible();
	await oneTurn(page);
	await expect(problems).toBeFocused();
});

for (const address of ['/nothing-here', '/settings/access']) {
	test(`the first load of ${address} without the role leaves the focus at the start`, async ({
		page,
		server
	}) => {
		server.person = people.withoutRole;
		await page.goto(address);
		await expect(notFound(page)).toBeVisible();
		await oneTurn(page);
		await expect(notFound(page)).not.toBeFocused();
		await page.keyboard.press('Tab');
		await expect(page.getByRole('link', { name: 'Skip to the content' })).toBeFocused();
	});
}

test('the panel asks for nothing until Fixes knows who the person is', async ({ page, server }) => {
	// In a window with one column, the panel must take the place of the list of Settings.
	await page.setViewportSize({ width: 1023, height: 768 });
	server.answer = answers.networkError;
	server.sessionAnswer = answers.networkError;
	await page.goto('/settings/access');
	await expect(page.getByText('Fixes does not know yet who you are')).toBeVisible();
	await expect(page.getByRole('link', { name: 'Back to Settings' })).toBeVisible();
	await expect(notFound(page)).toHaveCount(0);
	await expect(page.getByRole('link', { name: /^Access/ })).toHaveCount(0);
	expect(server.peopleAsked).toEqual([]);
	expect(server.settingsAsked).toBe(0);
	server.answer = answers.ready;
	server.sessionAnswer = undefined;
	await page.getByRole('button', { name: 'Try again' }).click();
	await expect(row(page, GRACE)).toBeVisible();
});

for (const { path, name } of [
	{ path: '/settings/audit-record', name: /^Audit record/ },
	{ path: '/settings/model', name: /^Model/ },
	{ path: '/settings/github', name: /^GitHub/ }
]) {
	test(`${path} asks for nothing until Fixes knows who the person is`, async ({ page, server }) => {
		server.sessionAnswer = answers.networkError;
		await page.goto(path);
		await expect(page.getByText('Fixes does not know yet who you are')).toBeVisible();
		await expect(notFound(page)).toHaveCount(0);
		await expect(page.getByRole('link', { name })).toHaveCount(0);
		await oneTurn(page);
		expect(server.audit.listAsked).toEqual([]);
		expect(server.model.asked).toEqual([]);
		expect(server.github.asked).toEqual([]);
		server.sessionAnswer = undefined;
		await page.getByRole('button', { name: 'Try again' }).click();
		await expect(page.getByRole('link', { name })).toHaveAttribute('aria-current', 'true');
	});
}

test('an answer about the session from before the own change does not bring Access back', async ({
	page,
	server
}) => {
	server.everyone = [people.admin, { ...people.withoutRole, is_admin: true }];
	await page.goto('/settings/personal');
	const old = held((route) => route.fulfill({ json: asMe(people.admin) }));
	await expect(page.getByRole('link', { name: /^Access/ })).toBeVisible();
	server.sessionAnswer = old.answer;
	await page.getByRole('link', { name: /^Access/ }).click();
	await expectSettings(page);
	await button(page, `Remove Admin (${ADA})`).click();
	await button(page, `Confirm (${ADA})`).click();
	await expect(page).toHaveURL('/settings');
	await expect(page.getByRole('link', { name: /^Access/ })).toHaveCount(0);
	const answered = page.waitForResponse('**/api/v1/people/me');
	old.release();
	await (await answered).finished();
	await oneTurn(page);
	await expect(page.getByRole('link', { name: /^Access/ })).toHaveCount(0);
});

for (const { name, person, expected, refused } of [
	{
		name: 'role',
		person: people.withoutRole,
		expected: 'This page does not exist, or you have no access to its Project. Ask a Maintainer.',
		refused: 1
	},
	{ name: 'session', person: undefined, expected: 'Your session ended.', refused: 0 }
]) {
	test(`Try again without the ${name} closes the panel`, async ({ page, server }) => {
		server.peopleAnswer = answers.databaseDown;
		await page.goto('/settings/access');
		await expect(panel(page).getByRole('alert')).toBeVisible();
		await expectSettings(page);
		server.peopleAnswer = undefined;
		server.person = person;
		const asked = server.sessionAsked;
		await button(page, 'Try again').click();
		await expect(page.getByText(expected)).toBeVisible();
		await expect(panel(page)).toHaveCount(0);
		// One question about the session, and no second one for the data.
		// NOTE: without a session, only the first count proves it, because `refused` counts only a person without the role.
		await oneTurn(page);
		expect(server.sessionAsked).toBe(asked + 1);
		expect(server.refused).toBe(refused);
	});
}

test('Confirm without a session leads to the sign-in page', async ({ page, server }) => {
	await page.goto('/settings/access');
	await expectSettings(page);
	await button(page, `Make Admin (${GRACE})`).click();
	server.person = undefined;
	await button(page, `Confirm (${GRACE})`).click();
	await expect(page.getByText('Your session ended.')).toBeVisible();
	await expect(panel(page)).toHaveCount(0);
});

test('Try again asks one time while the answer is on its way', async ({ page, server }) => {
	server.peopleAnswer = answers.databaseDown;
	server.settingsAnswer = answers.databaseDown;
	await page.goto('/settings/access');
	await expect(panel(page).getByRole('alert')).toHaveCount(2);
	await expect(button(page, 'Try again (Sign-in settings)')).toBeVisible();
	await expectNoLimeButton(page, 2);
	const list = held((route) =>
		route.fulfill({ json: { people: server.everyone, next_cursor: null } })
	);
	server.peopleAnswer = list.answer;
	await button(page, 'Try again (People)').focus();
	await page.keyboard.press('Enter');
	await expect(button(page, 'Trying… (People)')).toBeFocused();
	await page.keyboard.press('Enter');
	await oneTurn(page);
	list.release();
	await expect(row(page, GRACE)).toBeVisible();
	expect(server.peopleAsked).toEqual([null, null]);
});

test('an open confirmation closes when another change leaves only this Admin', async ({
	page,
	server
}) => {
	server.everyone = [people.admin, { ...people.withoutRole, is_admin: true }];
	await page.goto('/settings/access');
	await button(page, `Remove Admin (${ADA})`).click();
	await button(page, `Remove Admin (${GRACE})`).click();
	await button(page, `Confirm (${GRACE})`).click();
	await expect(button(page, `Make Admin (${GRACE})`)).toBeFocused();
	await expect(row(page, ADA).getByRole('button')).toHaveCount(0);
});

test('a person who leaves the panel while the own role goes away stays on the new page', async ({
	page,
	server
}) => {
	server.everyone = [people.admin, { ...people.withoutRole, is_admin: true }];
	const change = held((route) => route.fulfill({ json: { ...people.admin, is_admin: false } }));
	server.changeAnswer = change.answer;
	await page.goto('/settings/access');
	await expectSettings(page);
	await button(page, `Remove Admin (${ADA})`).click();
	await button(page, `Confirm (${ADA})`).click();
	const menu = page.getByRole('button', { name: 'Ada Lovelace' });
	const answered = page.waitForResponse('**/api/v1/people/me');
	await page.getByRole('link', { name: 'Problems' }).click();
	await (await answered).finished();
	await expect(menu).toContainText('Admin');
	change.release();
	await expect(menu).toContainText('No role');
	await oneTurn(page);
	await expect(page).toHaveURL('/problems');
});
