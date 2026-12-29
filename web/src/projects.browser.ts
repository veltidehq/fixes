// Browser tests: the list of the Projects with its pages, its failures, and who can see it.
import { type Answer, answers, expect, held, people, test } from './built-interface';
import { billing, manyProjects, website } from './built-projects';
import {
	LIST,
	NEW,
	NOT_FOUND,
	NO_LIST,
	NO_PROJECTS,
	NO_SUCH_PAGE,
	addLinks,
	expectSeen,
	failedOn,
	limeActions,
	list,
	listed,
	oneTurn,
	openOverview,
	overviewOf,
	panel,
	rows,
	title,
	workedOn
} from './projects-panel';

test('an install without a Project says so, and its one lime action is Add Project', async ({
	page,
	server
}) => {
	await page.goto(LIST);
	await expect(page.getByText(NO_PROJECTS)).toBeVisible();
	await expect(rows(page)).toHaveCount(0);
	await expect(addLinks(page)).toHaveCount(1);
	// A Project has people now, so the page does not say the opposite.
	await expect(panel(page)).not.toContainText('no people yet');
	expect(await limeActions(page)).toEqual(['Add Project']);
	await addLinks(page).click();
	await expect(page).toHaveURL(NEW);
	// The list stays from one page to the other.
	expect(server.projects.asked).toEqual([listed]);
});

test('the list has each Project with its repository and when GitHub worked or failed', async ({
	page,
	server
}) => {
	const connection = {
		tested_at: '2026-12-23T18:40:00.000000Z',
		reason: 'app_suspended',
		status: null
	} as const;
	server.projects.all = [billing, { ...website, connection }];
	await page.goto(LIST);
	await expect(rows(page)).toHaveCount(2);
	for (const [number, lines] of [
		[0, ['Billing', 'acme/billing', workedOn('24 Dec 2026, 09:12')]],
		[1, ['Website', 'acme/website', failedOn('23 Dec 2026, 18:40')]]
	] as const) {
		const texts = rows(page).nth(number).locator('span');
		await expect(texts).toHaveText([...lines]);
		for (const text of await texts.all()) await expectSeen(text);
	}
	expect(await limeActions(page)).toEqual(['Add Project']);
	await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
	await rows(page).nth(1).click();
	await expect(page).toHaveURL(overviewOf(website));
	await expect(title(page, 'Website')).toBeVisible();
	await expect(rows(page).nth(1)).toHaveAttribute('aria-current', 'true');
	await expect(rows(page).nth(0)).not.toHaveAttribute('aria-current', 'true');
});

test('the list has pages of 25, which the address and an open Project keep', async ({
	page,
	server
}) => {
	server.projects.all = manyProjects;
	await page.goto(LIST);
	const pager = list(page).getByRole('navigation', { name: 'Pages of Projects' });
	await expect(rows(page)).toHaveCount(25);
	await expect(pager.getByRole('link')).toHaveText(['Next page']);
	await pager.getByRole('link', { name: 'Next page' }).click();
	await expect(rows(page).first()).toContainText('Service 26');
	await expect(page.getByRole('heading', { level: 1, name: 'Projects' })).toBeFocused();
	await expect(pager.getByRole('link')).toHaveText(['First page', 'Next page']);
	await page.reload();
	await expect(rows(page).first()).toContainText('Service 26');

	// An open Project leaves the list at its place, also with the way back in a narrow window.
	const asked = server.projects.asked.filter(({ path }) => path.includes('cursor')).length;
	await rows(page).first().click();
	await expect(title(page, 'Service 26')).toBeVisible();
	await expect(rows(page).first()).toContainText('Service 26');
	await page.setViewportSize({ width: 800, height: 900 });
	await page.getByRole('link', { name: 'Back to Projects' }).click();
	await expect(page).toHaveURL(/cursor=/);
	await expect(rows(page).first()).toContainText('Service 26');
	const later = server.projects.asked.filter(({ path }) => path.includes('cursor')).length;
	expect(later).toBe(asked);

	await pager.getByRole('link', { name: 'Next page' }).click();
	await expect(rows(page)).toHaveCount(5);
	await expect(pager.getByRole('link')).toHaveText(['First page']);
	await pager.getByRole('link', { name: 'First page' }).click();
	await expect(rows(page).first()).toContainText('Service 01');
});

test('an answer for an earlier page does not replace the open one', async ({ page, server }) => {
	server.projects.all = manyProjects;
	await page.goto(LIST);
	await expect(rows(page)).toHaveCount(25);
	const old = held(server.projects.sendPage);
	server.projects.listAnswer = old.answer;
	await page.getByRole('link', { name: 'Next page' }).click();
	await expect.poll(() => server.projects.asked).toHaveLength(2);
	server.projects.listAnswer = undefined;
	await page.goBack();
	await expect(rows(page).first()).toContainText('Service 01');
	const answered = page.waitForResponse('**/api/v1/projects?*');
	old.release();
	await (await answered).finished();
	await oneTurn(page);
	await expect(rows(page).first()).toContainText('Service 01');
});

const withoutTime: Answer = (route) => {
	const project = { ...billing, connection: { reason: null, status: null } };
	return route.fulfill({ json: { projects: [project], next_cursor: null } });
};

const withOddId: Answer = (route) =>
	route.fulfill({ json: { projects: [{ ...billing, id: 'x/../y' }], next_cursor: null } });

for (const { name, answer } of [
	{ name: 'a database that does not answer', answer: answers.databaseDown },
	{ name: 'no connection to Fixes', answer: answers.networkError },
	{ name: 'a page of a proxy', answer: answers.proxyPage },
	{ name: 'an answer of another program', answer: answers.otherProgram },
	{ name: 'a Project without the time of its test', answer: withoutTime },
	{ name: 'an ID that changes an address', answer: withOddId }
]) {
	test(`${name} for the list shows an alert, and Try again helps`, async ({ page, server }) => {
		server.projects.all = [billing];
		server.projects.listAnswer = answer;
		await page.goto(LIST);
		await expect(list(page).getByRole('alert')).toHaveText(NO_LIST);
		await expectSeen(list(page).getByRole('alert'));
		// Nobody knows whether there is a Project, so the page does not say that there is none.
		await expect(page.getByText(NO_PROJECTS)).toHaveCount(0);
		server.projects.listAnswer = undefined;
		await list(page).getByRole('button', { name: 'Try again' }).click();
		await expect(rows(page)).toHaveCount(1);
		await expect(list(page).getByRole('alert')).toHaveCount(0);
		await expect(page.getByRole('heading', { level: 1 })).toBeFocused();
	});
}

test('an address that is no page of the list leads to the first one', async ({ page, server }) => {
	server.projects.all = [billing];
	await page.goto(`${LIST}?cursor=x`);
	await expect(list(page).getByRole('alert')).toHaveText(NO_SUCH_PAGE);
	const answer = held(server.projects.sendPage);
	server.projects.listAnswer = answer.answer;
	await list(page).getByRole('link', { name: 'First page' }).click();
	// The alert is about the earlier address, so it goes away before the answer.
	await expect(page).toHaveURL(/projects#/);
	await expect(list(page).getByRole('alert')).toHaveCount(0);
	answer.release();
	await expect(rows(page)).toHaveCount(1);
});

test('a reason that the page does not know keeps the list, and is a failure', async ({
	page,
	server
}) => {
	const connection = { ...billing.connection, reason: 'bad_weather', status: null };
	server.projects.listAnswer = (route) =>
		route.fulfill({ json: { projects: [{ ...billing, connection }, website], next_cursor: null } });
	await page.goto(LIST);
	await expect(rows(page)).toHaveCount(2);
	await expect(rows(page).nth(0)).toContainText(failedOn('24 Dec 2026, 09:12'));
});

test('a list from before a test does not bring its earlier result back', async ({
	page,
	server
}) => {
	server.projects.all = [billing];
	const old = held((route) => route.fulfill({ json: { projects: [billing], next_cursor: null } }));
	server.projects.listAnswer = old.answer;
	server.projects.renamed = 'acme/payments';
	await openOverview(page, server);
	old.release();
	await expect(rows(page)).toHaveCount(1);
	await expect(rows(page)).toContainText('acme/payments');
	await expect(rows(page)).toContainText(workedOn('24 Dec 2026, 10:30'));
});

test('a person without the role sees no Project, and each address of one does not exist', async ({
	page,
	server
}) => {
	await openOverview(page, server);
	server.person = people.withoutRole;
	const before = server.projects.asked.length;
	await page.goto(LIST);
	await expect(page.getByText('You have no role in Fixes yet.')).toBeVisible();
	await expect(addLinks(page)).toHaveCount(0);
	await expect(rows(page)).toHaveCount(0);
	for (const path of [NEW, overviewOf(billing), overviewOf(website)]) {
		await page.goto(path);
		await expect(page.getByRole('heading', { level: 1, name: NOT_FOUND })).toBeVisible();
		await expect(page.getByRole('main')).not.toContainText('Billing');
	}
	await oneTurn(page);
	expect(server.refused).toBe(0);
	expect(server.projects.asked).toHaveLength(before);
});

test('an unknown address and a Project that nobody has give the same page', async ({ page }) => {
	const texts: string[] = [];
	for (const path of [
		'/nothing-here',
		'/projects/x/overview',
		'/projects/x',
		overviewOf(website)
	]) {
		await page.goto(path);
		await expect(page.getByRole('heading', { level: 1, name: NOT_FOUND })).toBeVisible();
		await expect(panel(page)).toHaveCount(0);
		await expect(page).toHaveTitle(`${NOT_FOUND} · Fixes`);
		texts.push(await page.getByRole('main').innerText());
	}
	expect(new Set(texts).size).toBe(1);
});

test('the pages of the Projects show nothing while Fixes does not know the person', async ({
	page,
	server
}) => {
	server.sessionAnswer = answers.databaseDown;
	for (const path of [LIST, NEW, overviewOf(billing)]) {
		await page.goto(path);
		await expect(panel(page)).toContainText('Fixes does not know yet who you are');
		await expect(addLinks(page)).toHaveCount(0);
		await expect(page.getByText(NO_PROJECTS)).toHaveCount(0);
	}
	expect(server.projects.asked).toEqual([]);
});
