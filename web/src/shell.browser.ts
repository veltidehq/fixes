// Browser tests: sidebar, columns and navigation at each window width.
import type { Locator, Page } from '@playwright/test';
import { expect, test } from './built-interface';

const pages = [
	{ path: '/', name: 'Home' },
	{ path: '/problems', name: 'Problems' },
	{ path: '/projects', name: 'Projects' },
	{ path: '/outcomes', name: 'Outcomes' },
	{ path: '/settings', name: 'Settings' }
];

const width = async (page: Page, selector: string) =>
	(await page.locator(selector).boundingBox())?.width;
const sidebar = 'nav';
const list = 'section[aria-labelledby=list-title]';
const detail = 'section[aria-labelledby=detail-title]';
const backLink = (page: Page) => page.getByRole('link', { name: 'Back to Settings' });

test('the sidebar opens each page, with its name as the title', async ({ page }) => {
	await page.goto('/');
	for (const { path, name } of pages) {
		const link = page.getByRole('navigation').getByRole('link', { name });
		await link.click();
		await expect(page).toHaveURL(path);
		await expect(page).toHaveTitle(`${name} · Fixes`);
		await expect(page.getByRole('heading', { level: 1, name })).toBeVisible();
		await expect(page.locator(detail)).toBeVisible();
		await expect(link).toHaveAttribute('aria-current', 'page');
	}
});

test('a wide window shows three columns with the Light theme and IBM Plex', async ({ page }) => {
	await page.goto('/');
	await expect(page.locator(list)).toHaveCSS('background-color', 'rgb(245, 246, 243)');
	await expect(page.locator(detail)).toHaveCSS('background-color', 'rgb(255, 255, 255)');
	expect(await width(page, sidebar)).toBe(252);
	expect(await width(page, list)).toBe(376);
	expect(await width(page, detail)).toBe(1440 - 252 - 376);
	const fonts = await page.evaluate(async () => {
		await document.fonts.ready;
		return [...document.fonts]
			.filter((font) => font.status === 'loaded')
			.map((font) => font.family);
	});
	expect(fonts.map((name) => name.replaceAll('"', '')).sort()).toEqual([
		'IBM Plex Sans',
		'IBM Plex Sans Variable'
	]);
	const mono = await page.evaluate(() => document.fonts.load('13px "IBM Plex Mono"'));
	expect(mono).not.toEqual([]);
	await page.goto('/problems');
	expect(await width(page, list)).toBe(500);
});

test('below 1280px the sidebar is an icon rail with tooltips', async ({ page }) => {
	await page.setViewportSize({ width: 1279, height: 900 });
	await page.goto('/');
	expect(await width(page, sidebar)).toBe(72);
	await expect(page.locator(list)).toBeVisible();
	await expect(page.locator(detail)).toBeVisible();

	const tooltip = page.locator('[data-slot=tooltip-content]', { hasText: 'Problems' });
	const link = page.getByRole('link', { name: 'Problems', exact: true });
	await link.hover();
	await expect(tooltip).toBeVisible();
	await page.keyboard.press('Escape');
	await expect(tooltip).toHaveCount(0);
	await page.keyboard.press('Tab');
	await page.keyboard.press('Tab');
	await page.keyboard.press('Tab');
	await expect(link).toBeFocused();
	await expect(tooltip).toBeVisible();
});

test('from 1280px the sidebar shows its words and no tooltip', async ({ page }) => {
	await page.setViewportSize({ width: 1280, height: 900 });
	await page.goto('/');
	expect(await width(page, sidebar)).toBe(252);
	await page.getByRole('link', { name: 'Problems' }).hover();
	await expect(page.locator('[data-slot=tooltip-content]')).toBeHidden();
});

test('below 1024px list and detail are one column with a Back link', async ({ page }) => {
	await page.setViewportSize({ width: 1024, height: 900 });
	await page.goto('/settings/personal');
	await expect(page).toHaveTitle('Personal · Fixes');
	await expect(page.getByRole('link', { name: 'Settings', exact: true })).toHaveAttribute(
		'aria-current',
		'true'
	);
	await expect(page.locator(list)).toBeVisible();
	await expect(page.locator(detail)).toBeVisible();
	await expect(backLink(page)).toBeHidden();

	await page.setViewportSize({ width: 1023, height: 900 });
	await expect(page.locator(list)).toBeHidden();
	await backLink(page).click();
	await expect(page).toHaveURL('/settings');
	await expect(page.locator(list)).toBeVisible();
	await expect(page.locator(detail)).toBeHidden();
	await page.getByRole('link', { name: 'Personal' }).click();
	await expect(page).toHaveURL('/settings/personal');
	await expect(page.locator(detail)).toBeVisible();
});

test('a narrow window shows the explanation of a page without rows', async ({ page }) => {
	await page.setViewportSize({ width: 1023, height: 900 });
	for (const { path } of pages.filter((entry) => entry.path !== '/settings')) {
		await page.goto(path);
		await expect(page.locator(detail).getByRole('paragraph').first()).toBeVisible();
		const [above, below] = [
			await page.locator(list).boundingBox(),
			await page.locator(detail).boundingBox()
		];
		expect(below?.y).toBeGreaterThanOrEqual((above?.y ?? 0) + (above?.height ?? Infinity));
	}
});

test('high contrast mode still shows what is selected', async ({ page }) => {
	await page.emulateMedia({ forcedColors: 'active' });
	await page.goto('/settings/personal');
	const background = (locator: Locator) =>
		locator.evaluate((element) => getComputedStyle(element).backgroundColor);
	const canvas = await background(page.locator('body'));
	const settings = page.getByRole('link', { name: 'Settings', exact: true });
	expect(await background(settings)).not.toBe(canvas);
	expect(await background(page.locator('label', { hasText: 'Light' }))).not.toBe(canvas);
});

test('high contrast mode marks only what is selected, with words that contrast', async ({
	page
}) => {
	await page.emulateMedia({ forcedColors: 'active' });
	await page.goto('/settings/audit-record');
	const style = (locator: Locator, name: 'backgroundColor' | 'color') =>
		locator.evaluate((element, name) => getComputedStyle(element)[name], name);
	const person = page.getByLabel('Changed by');
	await expect(person).toBeVisible();
	const [changedBy, from] = ['Changed by', 'From'].map((hasText) =>
		page.locator('label', { hasText })
	);
	expect(await style(changedBy, 'backgroundColor')).toBe(await style(from, 'backgroundColor'));
	expect(await style(person, 'color')).not.toBe(await style(person, 'backgroundColor'));

	// Both lines of the selected row are on the same background.
	const row = page.getByRole('link', { name: /^Audit record/ });
	const [title, secondLine] = [row.locator('span').first(), row.locator('span').last()];
	await expect(secondLine).toHaveText('Who changed what');
	expect(await style(secondLine, 'color')).toBe(await style(title, 'color'));
	expect(await style(title, 'color')).not.toBe(await style(row, 'backgroundColor'));
});

// 1280px at 400% zoom is a window of 320px.
test('at 400% zoom no page scrolls horizontally', async ({ page, server }) => {
	await page.setViewportSize({ width: 320, height: 256 });
	server.answer = (route) => route.abort();
	for (const path of [
		...pages.map((entry) => entry.path),
		'/settings/personal',
		'/settings/access',
		'/nothing-here'
	]) {
		await page.goto(path);
		await expect(page.getByRole('alert')).toBeVisible();
		const [content, visible] = await page.evaluate(() => {
			const root = document.documentElement;
			return [root.scrollWidth, root.clientWidth];
		});
		expect(content, path).toBeLessThanOrEqual(visible ?? 0);
	}
});

test('an unknown address says so in the shell and links to Home', async ({ page }) => {
	await page.goto('/nothing-here');
	await expect(
		page.getByRole('heading', {
			name: 'This page does not exist, or you have no access to its Project. Ask a Maintainer.'
		})
	).toBeVisible();
	await expect(page.locator(sidebar)).toBeVisible();
	await page.getByRole('main').getByRole('link', { name: 'Go to Home' }).click();
	await expect(page.getByRole('heading', { level: 1, name: 'Home' })).toBeVisible();
});
