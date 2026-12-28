// Locators and names of the audit record, for its browser tests.
import { type Locator, type Page, expect } from '@playwright/test';
import type { Question } from './built-audit-record';

export const PATH = '/settings/audit-record';
export const GIVEN = 'Role Admin given';
export const TAKEN = 'Role Admin taken';
export const NOT_READABLE = 'Fixes cannot read this filter.';

export const panel = (page: Page) => page.locator('section[aria-labelledby=detail-title]');
/** The entries with this name, which are list items or table rows. */
export const rows = (page: Page, name: string | RegExp) =>
	panel(page).getByRole('listitem').or(panel(page).getByRole('row')).filter({ hasText: name });
export const entryRows = (page: Page) => rows(page, /Lovelace|Hopper|Lamarr|Person \d\d/);
export const changedBy = (page: Page) => panel(page).getByRole('combobox', { name: 'Changed by' });
export const action = (page: Page, name: string) =>
	panel(page).getByRole('group', { name: 'Action' }).getByRole('checkbox', { name });
export const from = (page: Page) => panel(page).getByLabel('From', { exact: true });
export const to = (page: Page) => panel(page).getByLabel('To', { exact: true });
export const show = (page: Page) => panel(page).getByRole('button', { name: 'Show', exact: true });
/** Also while the export runs, when the button says so. */
export const exportButton = (page: Page) => panel(page).getByRole('button', { name: /^Export/ });
export const entriesTitle = (page: Page) => panel(page).getByRole('heading', { name: 'Entries' });
export const nextPage = (page: Page) =>
	panel(page)
		.getByRole('navigation', { name: 'Pages of entries' })
		.getByRole('link', { name: 'Next page' });
export const alert = (page: Page) => panel(page).getByRole('alert');
export const ready = (page: Page) =>
	panel(page).getByRole('status').filter({ hasText: 'The file is ready.' });

/** A question as a test compares it: the actions in any order, and the times as moments. */
export const asked = ({ action, from, until, ...others }: Question) => ({
	...others,
	...(action === undefined ? {} : { action: action.split(',').sort() }),
	...(from === undefined ? {} : { from: new Date(from).toISOString() }),
	...(until === undefined ? {} : { until: new Date(until).toISOString() })
});

export const oneTurn = (page: Page) =>
	page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 50)));

/** Opens the panel as an Admin and waits for the three entries of each test. */
export async function openPanel(page: Page) {
	await page.goto(PATH);
	await expect(entryRows(page)).toHaveCount(3);
}

/** Fails for a text that only a screen reader gets: Playwright calls it visible, but it has a size of 1 px. */
export async function expectSeen(text: Locator) {
	await expect(text).toBeVisible();
	// Playwright also calls a text with the opacity 0 visible, and one inside an element with it.
	await expect(text).toHaveCSS('opacity', '1');
	expect(await text.evaluate((one) => one.checkVisibility({ opacityProperty: true }))).toBe(true);
	expect((await text.boundingBox())?.width ?? 0).toBeGreaterThan(20);
}
