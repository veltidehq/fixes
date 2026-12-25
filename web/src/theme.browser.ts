// Browser tests: the Light and the Dark theme.
import type { Page } from '@playwright/test';
import { expect, test } from './built-interface';

const LIGHT = 'rgb(255, 255, 255)';
const DARK = 'rgb(19, 26, 22)';
const notSaved = (page: Page) => page.getByText('This browser did not save your choice.');

test('Dark applies at once and stays after a reload', async ({ page }) => {
	await page.emulateMedia({ colorScheme: 'dark' }); // Light is the default also on a dark system.
	await page.goto('/settings/personal');
	await expect(page.locator('body')).toHaveCSS('background-color', LIGHT);
	await expect(page.getByRole('radio', { name: 'Light' })).toBeChecked();

	await page.getByRole('radio', { name: 'Dark' }).check();
	await expect(page.locator('body')).toHaveCSS('background-color', DARK);
	await expect(notSaved(page)).toBeHidden();

	await page.reload();
	await expect(page.getByRole('radio', { name: 'Dark' })).toBeChecked();
	await expect(page.locator('body')).toHaveCSS('background-color', DARK);

	await page.getByRole('radio', { name: 'Light' }).check();
	await page.reload();
	await expect(page.locator('body')).toHaveCSS('background-color', LIGHT);
});

test('a reload in Dark is dark before the program of the page runs', async ({ page }) => {
	await page.goto('/settings/personal');
	await page.getByRole('radio', { name: 'Dark' }).check();
	await page.route('**/_app/**/*.js', () => undefined);
	await page.reload({ waitUntil: 'commit' });
	await expect(page.locator('body')).toHaveCSS('background-color', DARK);
	await expect(page.locator('html')).toHaveCSS('color-scheme', 'dark');
	await expect(page.getByRole('navigation')).toHaveCount(0);
});

test('without storage the theme changes and the page says that it is not saved', async ({
	page
}) => {
	await page.addInitScript(() => {
		Object.defineProperty(window, 'localStorage', {
			get: () => {
				throw new DOMException('refused', 'SecurityError');
			}
		});
	});
	await page.goto('/settings/personal');
	await page.getByRole('radio', { name: 'Dark' }).check();
	await expect(page.locator('body')).toHaveCSS('background-color', DARK);
	await expect(notSaved(page)).toBeVisible();
});
