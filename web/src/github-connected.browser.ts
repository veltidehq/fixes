// Browser tests: the panel GitHub with an App, the repositories that it can reach, and a key that does not open.
import type { Page } from '@playwright/test';
import { expect, test } from './built-interface';
import {
	ADDRESS,
	INSTALL,
	KEY_NOT_USABLE,
	LIST_ENDS,
	NO_REPOSITORY,
	PASSED,
	PATH,
	address,
	alert,
	appLink,
	connectedByMarta,
	connectedOn,
	continueButton,
	expectSeen,
	installLink,
	limeActions,
	moreButton,
	news,
	oneTurn,
	openConnected,
	organisation,
	panel,
	reachable,
	reaches,
	read,
	registrationOf,
	repositories,
	sent,
	showMore,
	suspended,
	testButton,
	tested
} from './github-panel';

const { app_url } = connectedByMarta;

/** The address of each link in the panel that leaves Fixes. */
const linksOut = (page: Page) =>
	panel(page)
		.locator('a[href]')
		.evaluateAll((all) =>
			all
				.map((one) => (one as HTMLAnchorElement).href)
				.filter((href) => !href.startsWith(`${location.origin}/`))
		);

test.describe('in a time zone that is not UTC', () => {
	test.use({ timezoneId: 'Europe/Berlin' });

	test('with an App, the panel shows its address, its link, its owner, and who connected it and when', async ({
		page,
		server
	}) => {
		const connection = { ...connectedByMarta, connected_at: '2026-12-23T08:12:00.000000Z' };
		server.github.connection = connection;
		await openConnected(page, server);
		// Each value belongs to its label.
		await expect(panel(page).getByRole('term')).toHaveText(['Address', 'App', 'Owner']);
		const values = [ADDRESS, connection.app_name, connection.owner];
		await expect(panel(page).getByRole('definition')).toHaveText(values);
		await expectSeen(panel(page).getByText(ADDRESS, { exact: true }));
		await expect(appLink(page)).toHaveAttribute('href', app_url);
		await expectSeen(appLink(page));
		await expectSeen(panel(page).getByText('acme', { exact: true }));
		// The time is in the time zone of the browser, and the name is the one that Fixes sent.
		const words = connectedOn('23 Dec 2026, 09:12', 'Marta');
		await expectSeen(panel(page).getByText(words, { exact: true }));
		await expect(alert(page)).toHaveCount(0);
		await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
		expect(await linksOut(page)).toEqual([app_url]);
	});
});

test('the panel shows each repository by its name, up to 25 without a button', async ({
	page,
	server
}) => {
	server.github.testResult = reachable(25);
	await openConnected(page, server);
	await expect(repositories(page)).toHaveText(server.github.testResult.repositories);
	await expectSeen(repositories(page).first());
	await expectSeen(repositories(page).last());
	await expectSeen(panel(page).getByText(reaches('25'), { exact: true }));
	await expect(moreButton(page)).toHaveCount(0);
	await expect(installLink(page)).toHaveCount(0);
	await expect(panel(page).getByText(LIST_ENDS)).toHaveCount(0);
});

test('one repository is not in the plural', async ({ page, server }) => {
	server.github.testResult = reachable(1);
	await openConnected(page, server);
	await expect(repositories(page)).toHaveText(['acme/service-0001']);
	await expectSeen(panel(page).getByText(reaches('1'), { exact: true }));
});

test('the repositories after the first 25 are behind one button, which gives the focus to the first new one', async ({
	page,
	server
}) => {
	server.github.testResult = reachable(26);
	const names = server.github.testResult.repositories;
	await openConnected(page, server);
	await expect(repositories(page)).toHaveText(names.slice(0, 25));
	await expect(panel(page).getByText('acme/service-0026')).toHaveCount(0);
	await expectSeen(panel(page).getByText(reaches('26'), { exact: true }));
	await expect(moreButton(page)).toHaveText(showMore('1'));
	await moreButton(page).focus();
	await page.keyboard.press('Enter');
	await expect(repositories(page)).toHaveText(names);
	await expect(moreButton(page)).toHaveCount(0);
	// The button is gone, so the focus must have another place than the start of the page.
	await expect(repositories(page).nth(25)).toBeFocused();
	expect(sent(server)).toEqual([tested]);
});

test('with more repositories than the list has, the panel says the number and where the list ends', async ({
	page,
	server
}) => {
	server.github.testResult = reachable(1000, 1234);
	await openConnected(page, server);
	await expectSeen(panel(page).getByText(reaches('1,234'), { exact: true }));
	await expectSeen(panel(page).getByText(LIST_ENDS, { exact: true }));
	// Not 1,209: the page does not have the others.
	await expect(moreButton(page)).toHaveText(showMore('975'));
	await moreButton(page).click();
	await expect(repositories(page)).toHaveCount(1000);
	await expectSeen(panel(page).getByText(LIST_ENDS, { exact: true }));
});

test('without a repository, the one lime action is the link that installs the App', async ({
	page,
	server
}) => {
	server.github.testResult = reachable(0);
	await openConnected(page, server);
	await expectSeen(panel(page).getByText(NO_REPOSITORY, { exact: true }));
	await expect(installLink(page)).toHaveAttribute('href', `${app_url}/installations/new`);
	await expect.poll(() => limeActions(page)).toEqual([INSTALL]);
	await expect(repositories(page)).toHaveCount(0);
	await expect(alert(page)).toHaveCount(0);
	expect((await linksOut(page)).sort()).toEqual([app_url, `${app_url}/installations/new`]);

	// After the installation at GitHub, Test again shows the repositories.
	server.github.testResult = reachable(2);
	await testButton(page).click();
	await expect(repositories(page)).toHaveCount(2);
	await expect(installLink(page)).toHaveCount(0);
	await expect(panel(page).getByText(NO_REPOSITORY)).toHaveCount(0);
});

test('the panel names each account for which GitHub suspended the App', async ({
	page,
	server
}) => {
	server.github.testResult = { ...reachable(2), suspended_accounts: ['old-acme', 'ada-l'] };
	await openConnected(page, server);
	await expectSeen(panel(page).getByText(suspended('old-acme'), { exact: true }));
	await expectSeen(panel(page).getByText(suspended('ada-l'), { exact: true }));
	await expect(repositories(page)).toHaveCount(2);
});

test('the panel names a suspended account also when the App can reach no repository', async ({
	page,
	server
}) => {
	// The usual case, because only one account can install the App.
	server.github.testResult = { ...reachable(0), suspended_accounts: ['acme'] };
	await openConnected(page, server);
	await expectSeen(panel(page).getByText(suspended('acme'), { exact: true }));
	await expect(installLink(page)).toBeVisible();
});

test('with a key that Fixes cannot open, the panel sends no test, and the Admin can connect a new App', async ({
	page,
	server
}) => {
	server.github.connection = { ...connectedByMarta, is_key_usable: false };
	await page.goto(PATH);
	await expectSeen(panel(page).getByText(KEY_NOT_USABLE, { exact: true }));
	await expect(appLink(page)).toHaveAttribute('href', app_url);
	await expect(testButton(page)).toHaveCount(0);
	await expect(news(page, PASSED)).toHaveCount(0);
	await oneTurn(page);
	expect(server.github.asked).toEqual([read]);

	await expect.poll(() => limeActions(page)).toEqual(['Continue']);
	await address(page).fill(ADDRESS);
	await organisation(page).fill('acme');
	await continueButton(page).click();
	await expect(page.getByRole('heading', { name: 'Continue to github.com' })).toBeVisible();
	expect(sent(server)).toEqual([registrationOf({ address: ADDRESS, organization: 'acme' })]);
});

test('a text of GitHub with HTML shows as text, and a link goes only to the address that Fixes gave', async ({
	page,
	server
}) => {
	const html = (name: string) => `<img src=x onerror="window.hasRun=1"><b>${name}</b>`;
	const link = '<a href="https://evil.example/x">acme/link</a>';
	const app_name = html('App');
	const owner = html('owner');
	server.github.connection = { ...connectedByMarta, app_name, owner };
	server.github.testResult = {
		...reachable(0),
		repositories: [html('acme/billing'), link, 'https://evil.example/acme'],
		repository_count: 3,
		suspended_accounts: [html('account')],
		// The real server sends no such field.
		message: 'the-text-of-GitHub'
	};
	await openConnected(page, server);
	await expect(repositories(page)).toHaveText(server.github.testResult.repositories);
	await expect(appLink(page, app_name)).toHaveAttribute('href', app_url);
	await expectSeen(panel(page).getByText(owner, { exact: true }));
	await expectSeen(panel(page).getByText(suspended(html('account')), { exact: true }));
	await expect(panel(page).locator('img, b')).toHaveCount(0);
	expect(await linksOut(page)).toEqual([app_url]);
	expect(await page.content()).not.toContain('the-text-of-GitHub');
	expect(await page.evaluate(() => 'hasRun' in window)).toBe(false);
});
