import { AxeBuilder } from '@axe-core/playwright';
import type { Page } from '@playwright/test';
import { answers, expect, people, test } from './built-interface';

const paths = [
	'/',
	'/problems',
	'/projects',
	'/outcomes',
	'/settings',
	'/settings/personal',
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
			for (let step = 0; step < 11; step += 1) {
				await page.keyboard.press('Tab');
				const focus = await describeFocus(page);
				if (!focus) break;
				expect(focus.contrast, `focus ring of ${focus.name}`).toBeGreaterThanOrEqual(3);
				names.push(focus.name);
			}
			const fromList = name === '320px' ? 'Back to Settings' : 'Personal Theme';
			expect(names).toEqual([
				'Skip to the content',
				'Home',
				'Problems',
				'Projects',
				'Outcomes',
				'Settings',
				'AL Ada Lovelace Admin',
				'Try again',
				fromList,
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
				const [content, visible] = await page.evaluate(() => {
					const root = document.documentElement;
					return [root.scrollWidth, root.clientWidth];
				});
				expect(content, title).toBeLessThanOrEqual(visible ?? 0);
				if (answer === answers.notSetUp) continue;
				await page.keyboard.press('Tab');
				expect((await describeFocus(page))?.name).toMatch(/^(Sign in|Try again)$/);
				// The colour of the ring changes for some moments, as each colour of a button does.
				await expect
					.poll(async () => (await describeFocus(page))?.contrast)
					.toBeGreaterThanOrEqual(3);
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
			expect((await describeFocus(page))?.contrast).toBeGreaterThanOrEqual(3);
			await page.keyboard.press('Escape');
			await expect(page.getByRole('menu')).toHaveCount(0);
			await expect(page.getByRole('button', { name: 'Grace' })).toBeFocused();
		});
	}
}

test('the focus is visible on a list row and on the link of the error page', async ({ page }) => {
	await page.setViewportSize({ width: 320, height: 640 });
	for (const [path, name] of [
		['/settings', 'Personal'],
		['/nothing-here', 'Go to Home']
	] as const) {
		await page.goto(path);
		await expect(page.getByRole('main').getByRole('link', { name })).toBeVisible();
		await page.getByRole('main').focus();
		await page.keyboard.press('Tab');
		const focus = await describeFocus(page);
		expect(focus?.name).toContain(name);
		expect(focus?.contrast).toBeGreaterThanOrEqual(3);
	}
});

test('the skip link moves the focus past the sidebar', async ({ page }) => {
	await page.goto('/settings');
	await expect(page.getByRole('navigation')).toBeVisible();
	await page.keyboard.press('Tab');
	await page.keyboard.press('Enter');
	await expect(page.getByRole('main')).toBeFocused();
	await page.keyboard.press('Tab');
	await expect(page.getByRole('link', { name: 'Personal' })).toBeFocused();
});

async function expectNoFailure(page: Page, state: string) {
	const { violations, passes } = await new AxeBuilder({ page })
		.withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
		.analyze();
	expect(violations, state).toEqual([]);
	expect(passes.map((rule) => rule.id)).toContain('color-contrast');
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
