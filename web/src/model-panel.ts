// Locators, names and sentences of the panel Model, for its browser tests.
import { type Locator, type Page, expect } from '@playwright/test';
import {
	type Connection,
	type ModelChange,
	type Question,
	SETTINGS_PATH,
	TESTS_PATH
} from './built-model';

export const PATH = '/settings/model';
export const LIME = 'rgb(200, 241, 105)';
export const ADDRESS = 'https://models.example/v1';
/** Only the path is different, and that is another address for a saved key. */
export const OTHER_ADDRESS = 'https://models.example/v2';
export const MODEL = 'team-model-high';
export const KEY = 'sk-the-key-of-the-test-4711';

// The spec fixes these texts.
export const SAVED = 'Saved.';
export const savedOn = (moment: string, person: string) => `Saved on ${moment} by ${person}`;

// The spec does not fix these sentences. They are only here, so Build can change one in one place.
export const NO_SETTINGS = 'Fixes did not get the model settings.';
export const NOT_SAVED = 'Fixes did not confirm this change. Try again.';
export const NOT_TESTED = 'Fixes did not test the connection. Try again.';
export const NOT_READABLE = 'Fixes cannot use these values. Check each field.';
export const NOT_PERMITTED =
	'Fixes does not permit this address. Use an https address without a user name, a query or a fragment.';
export const KEY_NEEDED = 'Fixes has no key for this address. Enter the key.';
export const RUNNING = 'The test runs. It can take up to 50 seconds.';
export const TESTING = 'Testing…';
export const PASSED = 'The connection works. The model called the tool of the test.';
export const KEY_NOT_USABLE =
	'Fixes cannot open the saved key, because its encryption key is another one now. Enter the key again.';
export const keyOfOtherAddress = (saved: string) =>
	`The saved key belongs to ${saved}. Enter the key for the new address.`;
/** After the words of a reason, when the endpoint answered. */
export const httpStatus = (status: number) => `HTTP status ${String(status)}.`;

/** A connection that Marta saved. The time is 09:12 in London, and 10:12 in Berlin. */
export const savedByMarta: Connection = {
	address: ADDRESS,
	model: MODEL,
	key_saved_at: '2026-12-23T09:12:00.000000Z',
	key_saved_by: 'Marta',
	is_key_usable: true
};

export const panel = (page: Page) => page.locator('section[aria-labelledby=detail-title]');
export const modelLink = (page: Page) => page.getByRole('link', { name: /^Model/ });
export const address = (page: Page) => panel(page).getByLabel('Address', { exact: true });
export const modelName = (page: Page) => panel(page).getByLabel('Model name', { exact: true });
export const key = (page: Page) => panel(page).getByLabel('Key', { exact: true });
/** Also while the save is on its way, when the button can say so. */
export const save = (page: Page) => panel(page).getByRole('button', { name: /^Sav/ });
/** Also while the test runs, when the button says so. */
export const testButton = (page: Page) => panel(page).getByRole('button', { name: /^Test/ });
export const alert = (page: Page) => panel(page).getByRole('alert');
/** The place of a sentence that a screen reader says without a move of the focus. */
export const status = (page: Page, words: string) =>
	panel(page).getByRole('status').filter({ hasText: words });
/** The sentence itself, because it can be only for a screen reader in a place that a person sees. */
export const news = (page: Page, words: string) =>
	status(page, words).getByRole('paragraph').filter({ hasText: words });
export const keySavedOn = (page: Page) => panel(page).getByText(/^Saved on /);
export const loading = (page: Page) => status(page, 'Loading');

/** The questions of the page as a test compares them, in their order. */
export const read: Question = { method: 'GET', path: SETTINGS_PATH, body: null };
export const saveOf = (body: ModelChange): Question => ({
	method: 'PUT',
	path: SETTINGS_PATH,
	body
});
export const testOf = (body: ModelChange): Question => ({ method: 'POST', path: TESTS_PATH, body });

export const oneTurn = (page: Page) =>
	page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 50)));

/** Opens the panel as an Admin and waits for the fields, which come with the settings. */
export async function openPanel(page: Page) {
	await page.goto(PATH);
	await expect(address(page)).toBeVisible();
}

export async function fill(page: Page, values: ModelChange) {
	await address(page).fill(values.address);
	await modelName(page).fill(values.model);
	await key(page).fill(values.key ?? '');
}

export async function expectValues(page: Page, values: Required<ModelChange>) {
	await expect(address(page)).toHaveValue(values.address);
	await expect(modelName(page)).toHaveValue(values.model);
	await expect(key(page)).toHaveValue(values.key);
}

/** Fails for a text that only a screen reader gets: Playwright calls it visible, but it has a size of 1 px. */
export async function expectSeen(text: Locator) {
	await expect(text).toBeVisible();
	// Playwright also calls a text with the opacity 0 visible, and one inside an element with it.
	await expect(text).toHaveCSS('opacity', '1');
	expect(await text.evaluate((one) => one.checkVisibility({ opacityProperty: true }))).toBe(true);
	expect((await text.boundingBox())?.width ?? 0).toBeGreaterThan(20);
}

/** Fails when the text is in the page, an attribute, a field, the address or the storage of the browser. */
export async function expectNowhere(page: Page, secret: string) {
	const kept = await page.evaluate(() => ({
		fields: [...document.querySelectorAll('input, textarea')].map(
			(field) => (field as HTMLInputElement).value
		),
		storage: [{ ...localStorage }, { ...sessionStorage }]
	}));
	expect(JSON.stringify(kept)).not.toContain(secret);
	expect(await page.content()).not.toContain(secret);
	expect(page.url()).not.toContain(secret);
}

/** Starts the fake clock of Playwright, which also moves the limit that the page gives to an answer. */
export const useFakeClock = (page: Page) =>
	page.clock.install({ time: new Date('2026-12-24T10:00:00Z') });

/** The same clock, which moves only with `fastForward`. So a test can stand 1 ms before a limit. NOTE: `oneTurn` waits for ever. */
export async function useStoppedClock(page: Page) {
	await useFakeClock(page);
	await page.clock.pauseAt(new Date('2026-12-24T10:01:00Z'));
}
