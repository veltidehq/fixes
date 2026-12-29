// Browser tests: the people of a Project and their roles, for an Admin and for a person who can only read them.
import { type Answer, answers, expect, held, test } from './built-interface';
import { billing, manyProjects, projectPath, website } from './built-projects';
import {
	APPROVER,
	NO_PEOPLE,
	ada,
	button,
	grace,
	hedy,
	manyPeople,
	member,
	members,
	openPeople,
	pager,
	part,
	peopleOf,
	read,
	searchField,
	setPeople,
	signInAs,
	tabs,
	tryAgain
} from './project-people-panel';
import {
	LIST,
	alert,
	expectSeen,
	limeActions,
	overviewOf,
	panel,
	rows,
	title
} from './projects-panel';

test('the tabs Overview and People are links, and the open one is marked', async ({
	page,
	server
}) => {
	setPeople(server, [[grace, 'viewer']]);
	await page.goto(overviewOf(billing));
	await expect(tabs(page)).toHaveText(['Overview', 'People']);
	await expect(tabs(page).nth(0)).toHaveAttribute('aria-current', 'page');
	await expect(tabs(page).nth(1)).not.toHaveAttribute('aria-current');
	await tabs(page).nth(1).click();
	await expect(page).toHaveURL(peopleOf(billing));
	await expect(members(page)).toHaveCount(1);
	await expect(title(page, 'Billing')).toBeVisible();
	await expect(page).toHaveTitle('Billing: People · Fixes');
	await expect(tabs(page).nth(1)).toHaveAttribute('aria-current', 'page');
	await expect(tabs(page).nth(0)).not.toHaveAttribute('aria-current');
	// The open Project stays selected in the list.
	await expect(rows(page).filter({ hasText: 'Billing' })).toHaveAttribute('aria-current', 'true');
	await tabs(page).nth(0).click();
	await expect(page).toHaveURL(overviewOf(billing));
});

for (const { name, answer } of [
	{ name: 'at once', answer: undefined },
	{ name: 'also after one failed answer', answer: answers.databaseDown }
]) {
	test(`the tab names a Project that is not on the open page of the list, ${name}`, async ({
		page,
		server
	}) => {
		const last = manyProjects.at(-1) ?? billing;
		server.projects.all = manyProjects;
		server.projects.readAnswer = answer;
		// The people come only after the answer about the Project.
		const people = held(server.projectPeople.sendList);
		server.projectPeople.listAnswer = people.answer;
		const answered = page.waitForResponse(`**${projectPath(last.id)}`);
		await page.goto(peopleOf(last));
		await (await answered).finished();
		await expect(rows(page)).toHaveCount(25);
		await expect(rows(page).filter({ hasText: last.name })).toHaveCount(0);
		server.projects.readAnswer = undefined;
		people.release();
		await expect(title(page, last.name)).toBeVisible();
		await expect(page).toHaveTitle(`${last.name}: People · Fixes`);
	});
}

test('an Admin sees each person with the role, Approver and the actions, in the order of Fixes', async ({
	page,
	server
}) => {
	setPeople(server, [
		[ada, 'maintainer'],
		[grace, 'viewer', 'named'],
		[hedy, 'viewer']
	]);
	await openPeople(page, 3);
	expect(server.projectPeople.asked).toEqual([read()]);
	await expect(members(page)).toHaveText([/^Ada Lovelace/, /^Hedy Lamarr/, /^Grace Hopper/]);
	for (const [one, role, email, approves, actions] of [
		[ada, 'Maintainer', 'ada@example.com', 1, ['Make Viewer', 'Remove Approver']],
		[grace, 'Viewer', 'grace@example.com', 1, ['Make Maintainer', 'Remove Approver']],
		[hedy, 'Viewer', 'No email address', 0, ['Make Maintainer', 'Name as Approver']]
	] as const) {
		const row = member(page, one);
		await expectSeen(row.getByText(role, { exact: true }));
		await expectSeen(row.getByText(email, { exact: true }));
		await expect(row.getByText(APPROVER, { exact: true })).toHaveCount(approves);
		await expect(row.getByRole('button')).toHaveCount(3);
		for (const action of [...actions, 'Remove from Project'] as const) {
			await expect(button(page, action, one)).toBeVisible();
		}
	}
	await expect(searchField(page)).toBeVisible();
	expect((await limeActions(page)).length).toBeLessThanOrEqual(1);
	await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
});

for (const role of ['maintainer', 'viewer'] as const) {
	test(`a ${role} sees the same list, and no action is there`, async ({ page, server }) => {
		setPeople(server, [
			[ada, 'maintainer'],
			[hedy, 'viewer', 'named']
		]);
		signInAs(server, role);
		await openPeople(page, 3);
		await expectSeen(member(page, ada).getByText('ada@example.com', { exact: true }));
		await expectSeen(member(page, ada).getByText('Maintainer', { exact: true }));
		await expectSeen(member(page, hedy).getByText('No email address', { exact: true }));
		await expectSeen(member(page, hedy).getByText(APPROVER, { exact: true }));
		await expect(member(page, grace).getByText(APPROVER, { exact: true })).toHaveCount(0);
		await expect(panel(page).getByRole('button')).toHaveCount(0);
		await expect(panel(page).getByRole('textbox').or(searchField(page))).toHaveCount(0);
		await expect(page.getByText('Add a person')).toHaveCount(0);
		expect(await limeActions(page)).toEqual([]);
		expect(server.refused).toBe(0);
	});
}

test('more than 25 people are on pages that are addresses, so Back and a reload work', async ({
	page,
	server
}) => {
	setPeople(server, [[ada, 'maintainer'], ...manyPeople.map((one) => [one, 'viewer'] as const)]);
	await openPeople(page, 25);
	await expect(members(page).first()).toContainText(ada.name);
	// The newest Viewer comes directly after the Maintainers.
	await expect(members(page).nth(1)).toContainText('Person 36');
	await expect(pager(page)).toHaveText(['Next page']);
	await pager(page).click();
	await expect(members(page)).toHaveText([/^Person 12/, /^Person 11/, /^Person 10/]);
	await expect(part(page, 'People')).toBeFocused();
	await expect(pager(page)).toHaveText(['First page']);
	expect(new URL(page.url()).searchParams.get('cursor')).toBe('25+/=');
	await page.reload();
	await expect(members(page)).toHaveCount(3);
	await page.goBack();
	await expect(members(page)).toHaveCount(25);
	await page.goForward();
	await pager(page).click();
	await expect(members(page).first()).toContainText(ada.name);
});

test('an address that is no page of the people leads to the first one', async ({
	page,
	server
}) => {
	setPeople(server, [[grace, 'viewer']]);
	await page.goto(`${peopleOf(billing)}?cursor=x`);
	await expect(alert(page)).toHaveText('This address is not a page of the list.');
	await expect(members(page)).toHaveCount(0);
	await panel(page).getByRole('link', { name: 'First page' }).click();
	await expect(members(page)).toHaveCount(1);
	await expect(alert(page)).toHaveCount(0);
});

const oneRow = (fields: Record<string, unknown>, ofPage: Record<string, unknown> = {}): Answer => {
	const { id, name, email } = grace;
	const people = [{ id, name, email, role: 'viewer', is_approver: false, ...fields }];
	const about = { are_approvers_named: false, approver_count: 0, next_cursor: null };
	const page = { people, ...about, ...ofPage };
	return (route) => route.fulfill({ json: page });
};

for (const { name, answer } of [
	{ name: 'a database that does not answer', answer: answers.databaseDown },
	{ name: 'no connection to Fixes', answer: answers.networkError },
	{ name: 'a page of a proxy', answer: answers.proxyPage },
	{ name: 'an answer of another program', answer: answers.otherProgram },
	{ name: 'a person without a name', answer: oneRow({ name: undefined }) },
	{ name: 'a person without the right to approve', answer: oneRow({ is_approver: undefined }) },
	{ name: 'a person with an unknown role', answer: oneRow({ role: 'owner' }) },
	{ name: 'no word about names', answer: oneRow({}, { are_approvers_named: undefined }) },
	{ name: 'no number of Approvers', answer: oneRow({}, { approver_count: undefined }) },
	{ name: 'no word about the next page', answer: oneRow({}, { next_cursor: undefined }) }
]) {
	test(`${name} for the people shows an alert, and Try again helps`, async ({ page, server }) => {
		setPeople(server, [[grace, 'viewer']]);
		server.projectPeople.listAnswer = answer;
		await page.goto(peopleOf(billing));
		await expect(alert(page)).toHaveText(NO_PEOPLE);
		await expectSeen(alert(page));
		await expect(members(page)).toHaveCount(0);
		server.projectPeople.listAnswer = undefined;
		await tryAgain(page).click();
		await expect(members(page)).toHaveCount(1);
		await expect(alert(page)).toHaveCount(0);
		await expect(part(page, 'People')).toBeFocused();
	});
}

test('the people of one Project do not come into the page of another one', async ({
	page,
	server
}) => {
	setPeople(server, [[grace, 'viewer']]);
	server.projectPeople.change(website, hedy, 'maintainer');
	await openPeople(page, 1);
	await rows(page).filter({ hasText: 'Website' }).click();
	await expect(title(page, 'Website')).toBeVisible();
	await tabs(page).nth(1).click();
	await expect(members(page)).toHaveText([/^Hedy Lamarr/]);
});

test('a person whom an Admin adds sees that Project and no other one', async ({ page, server }) => {
	setPeople(server, []);
	await page.goto(peopleOf(billing));
	await searchField(page).fill('grace');
	await page.keyboard.press('Enter');
	await button(page, 'Add as Viewer', grace).click();
	await button(page, 'Confirm', grace).click();
	await expect(member(page, grace)).toContainText('Viewer');
	server.person = grace;
	await page.goto(LIST);
	await expect(rows(page)).toHaveCount(1);
	await rows(page).click();
	await expect(title(page, 'Billing')).toBeVisible();
	await expect(page.getByRole('main')).not.toContainText('Website');
	expect(server.refused).toBe(0);
});
