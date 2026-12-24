import { AxeBuilder } from '@axe-core/playwright';
import type { Page } from '@playwright/test';
import { answers, expect, people, signInSettings, test } from './built-interface';

const paths = [
	'/',
	'/problems',
	'/projects',
	'/outcomes',
	'/settings',
	'/settings/personal',
	'/settings/access',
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
			for (let step = 0; step < 12; step += 1) {
				await page.keyboard.press('Tab');
				const focused = await nameOfVisibleFocus(page);
				if (!focused) break;
				names.push(focused);
			}
			const list = ['Access People and sign-in', 'Personal Theme'];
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
		});
	}
}

test('the focus is visible on a list row and on the link of the error page', async ({ page }) => {
	await page.setViewportSize({ width: 320, height: 640 });
	for (const [path, name] of [
		['/settings', 'Access'],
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
	await expect(page.getByRole('link', { name: 'Access' })).toBeFocused();
});

async function expectNoFailure(page: Page, state: string) {
	const { violations, passes } = await new AxeBuilder({ page })
		.withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
		.analyze();
	expect(violations, state).toEqual([]);
	expect(passes.map((rule) => rule.id)).toContain('color-contrast');
}

async function expectNoSideScroll(page: Page, state: string) {
	const [content, visible] = await page.evaluate(() => {
		const root = document.documentElement;
		return [root.scrollWidth, root.clientWidth];
	});
	expect(content, state).toBeLessThanOrEqual(visible ?? 0);
}

/** The name of the focused element. Fails when its ring is not visible. */
async function nameOfVisibleFocus(page: Page) {
	const focused = await describeFocus(page);
	if (!focused) return undefined;
	// The colour of the ring changes for some moments, as each colour of a button does.
	const contrast = async () => (await describeFocus(page))?.contrast;
	await expect.poll(contrast, `focus ring of ${focused.name}`).toBeGreaterThanOrEqual(3);
	return focused.name;
}

/** The name of the focused element, and the contrast of its ring with the colour that the ring is on. */
async function describeFocus(page: Page) {
	return page.evaluate(() => {
		const focused = document.activeElement;
		if (!(focused instanceof HTMLElement) || focused === document.body) return undefined;
		// A radio button is invisible: its label shows the ring.
		const ringed = focused instanceof HTMLInputElement ? focused.closest('label') : focused;
		if (!ringed) throw new Error('no element shows the focus');
		const style = getComputedStyle(ringed);
		const isInside = parseFloat(style.outlineOffset) < 0;
		let behind = isInside ? ringed : ringed.parentElement;
		const isClear = (element: Element) =>
			getComputedStyle(element).backgroundColor === 'rgba(0, 0, 0, 0)';
		while (behind && isClear(behind)) behind = behind.parentElement;

		const canvas = new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true });
		if (!canvas) throw new Error('no canvas');
		const luminance = (colour: string) => {
			canvas.fillStyle = colour;
			canvas.fillRect(0, 0, 1, 1);
			const [red = 0, green = 0, blue = 0] = [...canvas.getImageData(0, 0, 1, 1).data].map(
				(value) => {
					const part = value / 255;
					return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
				}
			);
			return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
		};
		const ring = luminance(style.outlineColor);
		const under = luminance(getComputedStyle(behind ?? document.body).backgroundColor);
		const box = ringed.getBoundingClientRect();
		const isDrawn =
			style.outlineStyle !== 'none' &&
			parseFloat(style.outlineWidth) >= 2 &&
			box.width > 1 &&
			box.left >= 0 &&
			box.right <= innerWidth;
		const name = (ringed.textContent ?? '').replace(/\s+/g, ' ').trim();
		const contrast = (Math.max(ring, under) + 0.05) / (Math.min(ring, under) + 0.05);
		return { name, contrast: isDrawn ? contrast : 0 };
	});
}
