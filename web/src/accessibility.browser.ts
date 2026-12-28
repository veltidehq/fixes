// Browser tests: WCAG rules, focus and tab order on each page, in both themes.
import { expectNoFailure, expectNoSideScroll, nameOfVisibleFocus } from './accessibility-checks';
import { asSubject, auditEntries, manyEntries, projectEntries } from './built-audit-record';
import { answers, expect, held, people, signInSettings, test } from './built-interface';
import {
	NOT_PERMITTED,
	NO_SETTINGS,
	PASSED,
	RUNNING,
	SAVED,
	TESTING,
	httpStatus,
	keyOfOtherAddress,
	savedOn
} from './model-panel';

const paths = [
	'/',
	'/problems',
	'/projects',
	'/outcomes',
	'/settings',
	'/settings/personal',
	'/settings/github',
	'/settings/model',
	'/settings/access',
	'/settings/audit-record',
	'/nothing-here'
];
const windows = [
	{ name: 'wide', width: 1440, height: 900 },
	{ name: 'rail', width: 1279, height: 900 },
	{ name: '320px', width: 320, height: 640 }
];

for (const theme of ['light', 'dark']) {
	for (const { name, ...size } of windows) {
		test(`WCAG 2.1 AA: each page, ${theme}, ${name}`, async ({ page, server }) => {
			await page.setViewportSize(size);
			await page.addInitScript((value) => localStorage.setItem('fixes-theme', value), theme);
			for (const path of paths) {
				for (const answer of [answers.ready, answers.networkError]) {
					server.answer = answer;
					await page.goto(path);
					// The window is empty until the server says who the person is.
					await expect(page.getByRole('navigation', { name: 'Main' })).toBeVisible();
					await expect(page.getByRole('alert')).toHaveCount(answer === answers.ready ? 0 : 1);
					await expect(page.locator('html')).toHaveClass(theme === 'dark' ? 'dark' : '');
					await expectNoFailure(page, path);
				}
			}
		});

		test(`the focus is always visible in reading order, ${theme}, ${name}`, async ({
			page,
			server
		}) => {
			await page.setViewportSize(size);
			await page.addInitScript((value) => localStorage.setItem('fixes-theme', value), theme);
			server.answer = answers.networkError;
			await page.goto('/settings/personal');
			await expect(page.getByRole('alert')).toBeVisible();
			const names: string[] = [];
			for (let step = 0; step < 14; step += 1) {
				await page.keyboard.press('Tab');
				const focused = await nameOfVisibleFocus(page);
				if (!focused) break;
				names.push(focused);
			}
			// The second line of the rows GitHub and Model is free.
			const list = [
				expect.stringMatching(/^GitHub /),
				expect.stringMatching(/^Model /),
				'Access People and sign-in',
				'Audit record Who changed what',
				'Personal Theme'
			];
			const fromList = name === '320px' ? ['Back to Settings'] : list;
			expect(names).toEqual([
				'Skip to the content',
				'Home',
				'Problems',
				'Projects',
				'Outcomes',
				'Settings',
				'AL Ada Lovelace Admin',
				'Try again',
				...fromList,
				theme === 'dark' ? 'Dark' : 'Light'
			]);
		});
	}
}

for (const theme of ['light', 'dark']) {
	test(`WCAG 2.1 AA: an open tooltip, ${theme}`, async ({ page }) => {
		await page.setViewportSize({ width: 1279, height: 900 });
		await page.addInitScript((value) => localStorage.setItem('fixes-theme', value), theme);
		await page.goto('/');
		await page.getByRole('link', { name: 'Problems' }).hover();
		await expect(page.locator('[data-slot=tooltip-content]')).toBeVisible();
		await expectNoFailure(page, 'tooltip');
	});
}

for (const theme of ['light', 'dark']) {
	for (const { name, ...size } of windows) {
		test(`WCAG 2.1 AA: the pages without a session, ${theme}, ${name}`, async ({
			page,
			server
		}) => {
			await page.setViewportSize(size);
			await page.addInitScript((value) => localStorage.setItem('fixes-theme', value), theme);
			server.person = undefined;
			for (const [path, answer, title] of [
				['/projects', answers.signedOut, 'Sign in to Fixes'],
				['/projects', answers.notSetUp, 'Sign-in is not set up'],
				['/sign-in-failed?reason=refused', answers.signedOut, 'Fixes did not sign you in']
			] as const) {
				server.sessionAnswer = answer;
				await page.goto(path);
				await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible();
				await expect(page).toHaveTitle(`${title} · Fixes`);
				await expectNoFailure(page, title);
				await expectNoSideScroll(page, title);
				if (answer === answers.notSetUp) continue;
				await page.keyboard.press('Tab');
				expect(await nameOfVisibleFocus(page)).toMatch(/^(Sign in|Try again)$/);
			}
		});

		test(`WCAG 2.1 AA: the open user menu, ${theme}, ${name}`, async ({ page, server }) => {
			await page.setViewportSize(size);
			await page.addInitScript((value) => localStorage.setItem('fixes-theme', value), theme);
			server.person = { ...people.withoutRole, name: 'Grace Brewster Murray Hopper-Lovelace' };
			await page.goto('/');
			await page.getByRole('button', { name: 'Grace' }).focus();
			await page.keyboard.press('Enter');
			await expect(page.getByRole('menuitem', { name: 'Sign out' })).toBeFocused();
			await expectNoFailure(page, 'user menu');
			expect(await nameOfVisibleFocus(page)).toBe('Sign out');
			await page.keyboard.press('Escape');
			await expect(page.getByRole('menu')).toHaveCount(0);
			await expect(page.getByRole('button', { name: 'Grace' })).toBeFocused();
		});
	}
}

for (const theme of ['light', 'dark']) {
	for (const { name, ...size } of windows) {
		test(`WCAG 2.1 AA: the panel Access, ${theme}, ${name}`, async ({ page, server }) => {
			await page.setViewportSize(size);
			await page.addInitScript((value) => localStorage.setItem('fixes-theme', value), theme);
			const long = {
				...people.withoutRole,
				name: `Grace ${'Brewster-Murray-'.repeat(6)}Hopper`,
				email: `${'grace.brewster.murray.'.repeat(5)}hopper@example.com`,
				is_admin: true
			};
			server.everyone = [people.admin, long];
			server.changeAnswer = answers.lastAdmin;
			const longSettings = { ...signInSettings, client_id: 'a1b2c3d4'.repeat(12) };
			server.settingsAnswer = (route) => route.fulfill({ json: longSettings });
			await page.goto('/settings/access');
			const row = page.getByRole('listitem').filter({ hasText: 'Hopper' });
			await expect(row).toBeVisible();
			await expect(page.getByText('https://accounts.example')).toBeVisible();
			await expectNoFailure(page, 'people');
			await expectNoSideScroll(page, 'people');

			await page.getByRole('button', { name: 'Remove Admin (Ada Lovelace)' }).focus();
			await page.keyboard.press('Tab');
			expect(await nameOfVisibleFocus(page)).toBe(`Remove Admin (${long.name})`);
			await page.keyboard.press('Enter');
			await expect(row.getByRole('button', { name: 'Confirm' })).toBeFocused();
			expect(await nameOfVisibleFocus(page)).toBe(`Confirm (${long.name})`);
			await page.keyboard.press('Enter');
			await expect(row.getByRole('alert')).toBeVisible();
			await expect(row.getByRole('button', { name: 'Confirm' })).toBeFocused();
			await page.keyboard.press('Tab');
			expect(await nameOfVisibleFocus(page)).toBe(`Cancel (${long.name})`);
			await expectNoFailure(page, 'confirmation with an alert');
			await expectNoSideScroll(page, 'confirmation with an alert');

			server.peopleAnswer = answers.invalidRequest;
			server.settingsAnswer = answers.proxyPage;
			await page.goto('/settings/access?cursor=x');
			await expect(page.getByRole('alert')).toHaveCount(2);
			await expectNoFailure(page, 'no data');
			await expectNoSideScroll(page, 'no data');
			await page.getByRole('main').getByRole('button', { name: 'Try again' }).focus();
			expect(await nameOfVisibleFocus(page)).toBe('Try again (Sign-in settings)');
			await page.keyboard.press('Tab');
			expect(await nameOfVisibleFocus(page)).toBe('First page');

			server.peopleAnswer = answers.silence;
			await page.goto('/settings/access');
			await expect(page.getByRole('status').filter({ hasText: 'Loading' })).toBeVisible();
			await expectNoFailure(page, 'loading');
			await expectNoSideScroll(page, 'loading');
			// After 5 s the page shows an alert, and then the checks above would be about that state.
			await expect(page.getByRole('status').filter({ hasText: 'Loading' })).toBeVisible();
		});
	}
}

for (const theme of ['light', 'dark']) {
	for (const { name, ...size } of windows) {
		test(`WCAG 2.1 AA: the panel Audit record, ${theme}, ${name}`, async ({ page, server }) => {
			await page.setViewportSize(size);
			await page.addInitScript((value) => localStorage.setItem('fixes-theme', value), theme);
			const long = {
				id: people.withoutRole.id,
				name: `Grace ${'Brewster-Murray-'.repeat(6)}Hopper`,
				email: `${'grace.brewster.murray.'.repeat(5)}hopper@example.com`
			};
			// The long person is in a row two times, and in the options of Changed by.
			server.audit.entries = [
				auditEntries.firstAdmin,
				{ ...auditEntries.given, subject: asSubject(long) },
				{ ...auditEntries.taken, person: long },
				{
					...projectEntries.byRun,
					project: { ...projectEntries.byRun.project, name: 'x'.repeat(100) }
				}
			];
			server.audit.exportAnswer = answers.networkError;
			await page.goto('/settings/audit-record');
			const main = page.getByRole('main');
			const rows = main.getByRole('listitem').or(main.getByRole('row'));
			await expect(rows.filter({ hasText: 'Lamarr' })).toBeVisible();
			await expectNoFailure(page, 'entries');
			await expectNoSideScroll(page, 'entries');

			await main.getByRole('combobox', { name: 'Changed by' }).focus();
			expect(await nameOfVisibleFocus(page)).toBe('Changed by');
			await page.keyboard.press('Tab');
			expect(await nameOfVisibleFocus(page)).toBe('Project');
			for (const action of ['First Admin named', 'Role Admin given', 'Role Admin taken']) {
				await page.keyboard.press('Tab');
				expect(await nameOfVisibleFocus(page)).toBe(action);
			}
			// NOTE: not with Tab, because a date field has a stop for each of its parts.
			for (const field of ['From', 'To']) {
				await main.getByLabel(field, { exact: true }).focus();
				expect(await nameOfVisibleFocus(page)).toBe(field);
			}
			await main.getByRole('button', { name: 'Show', exact: true }).focus();
			expect(await nameOfVisibleFocus(page)).toBe('Show');
			await page.keyboard.press('Tab');
			expect(await nameOfVisibleFocus(page)).toBe('Export');
			await page.keyboard.press('Enter');
			await expect(main.getByRole('alert')).toHaveText('Fixes did not make the file. Try again.');
			expect(await nameOfVisibleFocus(page)).toBe('Export');
			await expectNoFailure(page, 'export alert');
			await expectNoSideScroll(page, 'export alert');

			server.audit.listAnswer = answers.invalidRequest;
			await page.goto('/settings/audit-record');
			await expect(main.getByRole('alert')).toContainText('Fixes cannot read this filter.');
			await main.getByRole('link', { name: 'Clear filter' }).focus();
			expect(await nameOfVisibleFocus(page)).toBe('Clear filter');
			await expectNoFailure(page, 'refused filter');
			await expectNoSideScroll(page, 'refused filter');

			server.audit.listAnswer = undefined;
			await page.goto('/settings/audit-record?from=2027-01-01');
			await expect(main.getByText('No entry matches this filter.')).toBeVisible();
			await expectNoFailure(page, 'no match');
			await expectNoSideScroll(page, 'no match');

			server.audit.entries = [];
			await page.goto('/settings/audit-record');
			await expect(main.getByText('There are no entries yet.')).toBeVisible();
			await expectNoFailure(page, 'no entries');
			await expectNoSideScroll(page, 'no entries');

			server.audit.entries = manyEntries;
			server.audit.exportAnswer = undefined;
			await page.goto('/settings/audit-record');
			await expect(main.getByRole('link', { name: 'Next page' })).toBeVisible();
			await main.getByRole('button', { name: 'Export' }).click();
			await expect(main.getByText('The file is ready.')).toBeVisible();
			await expectNoFailure(page, 'pages and a saved file');
			await expectNoSideScroll(page, 'pages and a saved file');

			server.audit.listAnswer = answers.silence;
			await page.goto('/settings/audit-record');
			await expect(main.getByRole('status').filter({ hasText: 'Loading' })).toBeVisible();
			await expectNoFailure(page, 'loading');
			await expectNoSideScroll(page, 'loading');
			// After 5 s the page shows an alert, and then the checks above would be about that state.
			await expect(page.getByRole('status').filter({ hasText: 'Loading' })).toBeVisible();
		});
	}
}

for (const theme of ['light', 'dark']) {
	for (const { name, ...size } of windows) {
		test(`WCAG 2.1 AA: the panel Model, ${theme}, ${name}`, async ({ page, server }) => {
			await page.setViewportSize(size);
			await page.addInitScript((value) => localStorage.setItem('fixes-theme', value), theme);
			const main = page.getByRole('main');
			const field = (label: string) => main.getByLabel(label, { exact: true });
			const check = async (state: string) => {
				await expectNoFailure(page, state);
				await expectNoSideScroll(page, state);
			};
			await page.goto('/settings/model');
			await expect(field('Address')).toHaveValue('');
			await check('no connection');
			// The fields and the buttons come directly after the rows of Settings.
			const before = name === '320px' ? 'Back to Settings' : /^Personal/;
			await page.getByRole('link', { name: before }).focus();
			for (const control of ['Address', 'Model name', 'Key', 'Save', 'Test']) {
				await page.keyboard.press('Tab');
				expect(await nameOfVisibleFocus(page)).toBe(control);
			}

			const long = {
				address: `https://models.example/${'a-long-part-of-the-path/'.repeat(8)}v1`,
				model: `team-model-${'with-a-long-name-'.repeat(6)}high`,
				key_saved_at: '2026-12-23T09:12:00.000000Z',
				key_saved_by: `Marta ${'Brewster-Murray-'.repeat(6)}Hopper`,
				is_key_usable: true
			};
			server.model.connection = long;
			await page.goto('/settings/model');
			const saved = savedOn('23 Dec 2026, 09:12', long.key_saved_by);
			await expect(main.getByText(saved, { exact: true })).toBeVisible();
			await check('a saved key');

			// The sentence about the other address names the long saved one.
			await field('Address').fill('https://models.example/v2');
			await expect(main.getByText(keyOfOtherAddress(long.address), { exact: true })).toBeVisible();
			await check('a new address');

			await field('Key').fill('sk-the-key-of-the-test');
			const answer = held(server.model.sendTest);
			server.model.testAnswer = answer.answer;
			// With the keyboard, because a click shows no focus ring.
			await main.getByRole('button', { name: 'Test', exact: true }).focus();
			await page.keyboard.press('Enter');
			await expect(main.getByRole('status').filter({ hasText: RUNNING })).toBeVisible();
			expect(await nameOfVisibleFocus(page)).toBe(TESTING);
			await check('the test runs');
			answer.release();
			await expect(main.getByRole('status').filter({ hasText: PASSED })).toBeVisible();
			expect(await nameOfVisibleFocus(page)).toBe('Test');
			await check('pass');

			server.model.testAnswer = undefined;
			server.model.testResult = { reason: 'no_tool_call', status: 200 };
			await page.keyboard.press('Enter');
			await expect(main.getByRole('alert')).toContainText(httpStatus(200));
			expect(await nameOfVisibleFocus(page)).toBe('Test');
			await check('the test failed');

			// A change of a field removes the result of the test, so the panel has one alert.
			await field('Model name').fill('team-model-low');
			await expect(main.getByRole('alert')).toHaveCount(0);
			server.model.saveAnswer = answers.addressNotPermitted;
			await main.getByRole('button', { name: 'Save', exact: true }).focus();
			await page.keyboard.press('Enter');
			await expect(main.getByRole('alert')).toHaveText(NOT_PERMITTED);
			expect(await nameOfVisibleFocus(page)).toBe('Save');
			await check('the save failed');
			server.model.saveAnswer = undefined;
			await page.keyboard.press('Enter');
			await expect(main.getByRole('status').filter({ hasText: SAVED })).toBeVisible();
			await check('saved');

			server.model.settingsAnswer = answers.databaseDown;
			await page.goto('/settings/model');
			await expect(main.getByRole('alert')).toHaveText(NO_SETTINGS);
			await main.getByRole('button', { name: /^Try again/ }).focus();
			expect(await nameOfVisibleFocus(page)).toMatch(/^Try again/);
			await check('no settings');

			server.model.settingsAnswer = answers.silence;
			await page.goto('/settings/model');
			await expect(main.getByRole('status').filter({ hasText: 'Loading' })).toBeVisible();
			await check('loading');
			// After 5 s the page shows an alert, and then the checks above would be about that state.
			await expect(main.getByRole('status').filter({ hasText: 'Loading' })).toBeVisible();
		});
	}
}

test('the focus is visible on a list row and on the link of the error page', async ({ page }) => {
	await page.setViewportSize({ width: 320, height: 640 });
	for (const [path, name] of [
		['/settings', 'GitHub'],
		['/nothing-here', 'Go to Home']
	] as const) {
		await page.goto(path);
		await expect(page.getByRole('main').getByRole('link', { name })).toBeVisible();
		await page.getByRole('main').focus();
		await page.keyboard.press('Tab');
		expect(await nameOfVisibleFocus(page)).toContain(name);
	}
});

test('the skip link moves the focus past the sidebar', async ({ page }) => {
	await page.goto('/settings');
	await expect(page.getByRole('navigation')).toBeVisible();
	await page.keyboard.press('Tab');
	await page.keyboard.press('Enter');
	await expect(page.getByRole('main')).toBeFocused();
	await page.keyboard.press('Tab');
	await expect(page.getByRole('link', { name: /^GitHub/ })).toBeFocused();
});
