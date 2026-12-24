import type { Page } from '@playwright/test';
import { expect, people, test } from './built-interface';

const NO_ROLE = 'You have no role in Fixes yet. Ask an Admin for access.';
const SESSION_ENDED = 'Your session ended.';

const title = (page: Page, name?: string) => page.getByRole('heading', { level: 1, name });
const shell = (page: Page) => page.getByRole('navigation', { name: 'Main' });
const signIn = (page: Page) => page.getByRole('link', { name: 'Sign in' });

/** Opens the user menu, whose button has the name of the person. */
async function openUserMenu(page: Page, name: string) {
	const button = page.getByRole('button', { name });
	await expect(button).toBeVisible();
	await button.click();
}

test('without a session, the first load shows only the sign-in page', async ({ page, server }) => {
	server.person = undefined;
	await page.goto('/projects?tab=people#top');
	await expect(signIn(page)).toBeVisible();
	await expect(shell(page)).toHaveCount(0);
	await expect(title(page, 'Projects')).toHaveCount(0);
	await expect(page.getByText(SESSION_ENDED)).toHaveCount(0);

	await signIn(page).click();
	await expect(title(page, 'Projects')).toBeVisible();
	await expect(page).toHaveURL('/projects?tab=people#top');
	expect(server.signIns).toEqual(['/projects?tab=people#top']);
});

test('a person without a role sees no Project and reads why', async ({ page, server }) => {
	server.person = people.withoutRole;
	await page.goto('/');
	await expect(title(page, 'Home')).toBeVisible();
	await expect(page.getByText(NO_ROLE)).toBeVisible();
	await shell(page).getByRole('link', { name: 'Projects' }).click();
	await expect(title(page, 'Projects')).toBeVisible();
	await expect(page.getByText(NO_ROLE)).toBeVisible();
	await expect(page.getByText('There are no Projects yet.')).toHaveCount(0);

	await openUserMenu(page, 'Grace Hopper');
	await expect(page.getByRole('menu')).toContainText('No role');
});

test('an Admin has the pages, and the user menu names the role', async ({ page }) => {
	await page.goto('/projects');
	await expect(page.getByText('There are no Projects yet.')).toBeVisible();
	await expect(page.getByText(NO_ROLE)).toHaveCount(0);

	await openUserMenu(page, 'Ada Lovelace');
	await expect(page.getByRole('menu')).toContainText('Admin');
	await expect(page.getByRole('menu')).not.toContainText('No role');
	await expect(page.getByRole('menuitem', { name: 'Sign out' })).toBeVisible();
});

test('a session that ended asks for sign-in, then returns to the same page', async ({
	page,
	server
}) => {
	await page.goto('/outcomes?period=30#top');
	await shell(page).getByRole('link', { name: 'Problems' }).click();
	await expect(title(page, 'Problems')).toBeVisible();

	server.person = undefined;
	await page.goBack();
	await expect(page.getByText(SESSION_ENDED)).toBeVisible();
	await expect(title(page)).toBeFocused();
	await expect(title(page, 'Outcomes')).toHaveCount(0);
	await expect(shell(page)).toHaveCount(0);

	await signIn(page).click();
	await expect(title(page, 'Outcomes')).toBeVisible();
	await expect(page).toHaveURL('/outcomes?period=30#top');
	expect(server.signIns).toEqual(['/outcomes?period=30#top']);
	await expect(page.getByText(SESSION_ENDED)).toHaveCount(0);
});

test('Sign out ends the session and shows the sign-in page', async ({ page, server }) => {
	await page.goto('/problems');
	await openUserMenu(page, 'Ada Lovelace');
	await page.getByRole('menuitem', { name: 'Sign out' }).click();
	await expect(signIn(page)).toBeVisible();
	expect(server.signOuts).toBe(1);
	await expect(shell(page)).toHaveCount(0);
	await expect(page.getByText(SESSION_ENDED)).toHaveCount(0);
});
