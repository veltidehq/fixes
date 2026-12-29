// Browser tests: an Admin changes or takes a role in a Project, with the question, the focus and each failure.
import { answers, expect, held, test } from './built-interface';
import type { Change, ProjectRole } from './built-project-people';
import {
	APPROVES_BY_ROLE,
	type Action,
	NOT_CHANGED,
	NO_PEOPLE,
	ROLE_NEEDED,
	UNKNOWN_PERSON,
	ada,
	button,
	changeOf,
	changes,
	effects,
	grace,
	hedy,
	manyPeople,
	member,
	members,
	openPeople,
	openQuestions,
	pager,
	part,
	read,
	said,
	searchField,
	setPeople,
	tryAgain
} from './project-people-panel';
import { alert, expectSeen, oneTurn, panel, status, title } from './projects-panel';

const cases: {
	action: Action;
	before: ProjectRole;
	effect: string;
	body: Change;
	news: string;
	after: RegExp | null;
}[] = [
	{
		action: 'Make Maintainer',
		before: 'viewer',
		effect: effects.maintainer(grace),
		body: { role: 'maintainer' },
		news: said.maintainer(grace),
		after: /Maintainer/
	},
	{
		action: 'Make Viewer',
		before: 'maintainer',
		effect: effects.viewerNoApprover(grace),
		body: { role: 'viewer' },
		news: said.viewer(grace),
		after: /Viewer/
	},
	{
		action: 'Remove from Project',
		before: 'viewer',
		effect: effects.taken(grace),
		body: { role: null },
		news: said.taken(grace),
		after: null
	}
];

for (const { action, before, effect, body, news, after } of cases) {
	test(`${action} says its effect first, then changes the role and loads the list again`, async ({
		page,
		server
	}) => {
		setPeople(server, [
			[ada, 'maintainer'],
			[grace, before]
		]);
		await openPeople(page, 2);
		await button(page, action, grace).click();
		const confirm = button(page, 'Confirm', grace);
		await expect(confirm).toBeFocused();
		// The focus goes to Confirm, so a screen reader must read the sentence with it.
		await expect(confirm).toHaveAccessibleDescription(effect);
		await expectSeen(member(page, grace).getByText(effect, { exact: true }));
		await expect(member(page, grace).getByRole('button')).toHaveText([/^Confirm/, /^Cancel/]);
		await expect(member(page, ada).getByRole('button')).toHaveCount(3);
		await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
		expect(changes(server)).toEqual([]);

		await page.keyboard.press('Enter');
		await expect(status(page, news)).toHaveCount(1);
		await expect
			.poll(() => server.projectPeople.asked)
			.toEqual([read(), changeOf(grace, body), read()]);
		await expect(member(page, grace)).toHaveCount(after ? 1 : 0);
		await expect(members(page).last()).toHaveText(after ?? /^Ada Lovelace/);
		await expect(openQuestions(page)).toHaveCount(0);
		// The row can be at another place now, or gone.
		await expect(part(page, 'People')).toBeFocused();
	});
}

test('Cancel and Escape change nothing, and give the focus back to the action', async ({
	page,
	server
}) => {
	setPeople(server, [[grace, 'viewer']]);
	await openPeople(page, 1);
	for (const action of ['Make Maintainer', 'Name as Approver', 'Remove from Project'] as const) {
		await button(page, action, grace).click();
		await button(page, 'Cancel', grace).click();
		await expect(button(page, action, grace)).toBeFocused();
		await expect(openQuestions(page)).toHaveCount(0);
		await page.keyboard.press('Enter');
		await expect(button(page, 'Confirm', grace)).toBeFocused();
		await page.keyboard.press('Escape');
		await expect(button(page, action, grace)).toBeFocused();
	}
	await expect(member(page, grace).getByRole('button')).toHaveCount(3);
	expect(server.projectPeople.asked).toEqual([read()]);
});

for (const { name, answer, words } of [
	{ name: 'no database', answer: answers.databaseDown, words: NOT_CHANGED },
	{ name: 'no connection', answer: answers.networkError, words: NOT_CHANGED },
	{ name: 'a page of a proxy', answer: answers.proxyPage, words: NOT_CHANGED },
	{ name: 'an answer of another program', answer: answers.otherProgram, words: NOT_CHANGED },
	{ name: 'a refused body', answer: answers.invalidRequest, words: NOT_CHANGED },
	{ name: 'a person without a role', answer: answers.roleNeeded, words: ROLE_NEEDED },
	{ name: 'an Approver by role', answer: answers.approverByRole, words: APPROVES_BY_ROLE },
	{ name: 'a person who is gone', answer: answers.unknownPerson, words: UNKNOWN_PERSON }
]) {
	test(`${name} at a change is an alert, the question stays, and Confirm tries again`, async ({
		page,
		server
	}) => {
		setPeople(server, [[grace, 'viewer']]);
		await openPeople(page, 1);
		server.projectPeople.changeAnswer = answer;
		await button(page, 'Name as Approver', grace).click();
		await button(page, 'Confirm', grace).click();
		await expect(alert(page)).toHaveText(words);
		await expectSeen(member(page, grace).getByRole('alert'));
		await expect(button(page, 'Confirm', grace)).toBeFocused();
		await expect(button(page, 'Confirm', grace)).toHaveAccessibleDescription(
			effects.firstNameAlone(grace)
		);
		await expect(title(page, 'Billing')).toBeVisible();
		server.projectPeople.changeAnswer = undefined;
		await button(page, 'Confirm', grace).click();
		await expect(member(page, grace).getByText('Approver', { exact: true })).toHaveCount(1);
		await expect(alert(page)).toHaveCount(0);
		expect(changes(server)).toHaveLength(2);
	});
}

test('a second equal failure is said again, and a new question starts without it', async ({
	page,
	server
}) => {
	setPeople(server, [[grace, 'viewer']]);
	await openPeople(page, 1);
	server.projectPeople.changeAnswer = answers.databaseDown;
	await button(page, 'Make Maintainer', grace).click();
	await page.keyboard.press('Enter');
	await expect(alert(page)).toBeVisible();
	const announced = await alert(page).elementHandle();
	await page.keyboard.press('Enter');
	// A screen reader says an alert again only when it is a new element.
	await expect.poll(() => announced?.evaluate((element) => element.isConnected)).toBe(false);
	await expect(alert(page)).toHaveText(NOT_CHANGED);
	await page.keyboard.press('Escape');
	await button(page, 'Remove from Project', grace).click();
	await expect(button(page, 'Confirm', grace)).toBeFocused();
	await expect(alert(page)).toHaveCount(0);
});

test('a change on its way is sent one time, and Cancel does not hide it', async ({
	page,
	server
}) => {
	setPeople(server, [[grace, 'viewer']]);
	const answer = held(server.projectPeople.sendChange);
	server.projectPeople.changeAnswer = answer.answer;
	await openPeople(page, 1);
	await button(page, 'Make Maintainer', grace).click();
	await page.keyboard.press('Enter');
	const sending = button(page, 'Changing…', grace);
	await expect(sending).toBeFocused();
	await page.keyboard.press('Enter');
	await page.keyboard.press('Escape');
	await button(page, 'Cancel', grace).focus();
	await page.keyboard.press('Enter');
	await oneTurn(page);
	await expect(sending).toBeVisible();
	answer.release();
	await expect(status(page, said.maintainer(grace))).toHaveCount(1);
	expect(changes(server)).toHaveLength(1);
});

test('the end of a change does not take the focus from a person who went on', async ({
	page,
	server
}) => {
	setPeople(server, [[grace, 'viewer']]);
	const answer = held(server.projectPeople.sendChange);
	server.projectPeople.changeAnswer = answer.answer;
	await openPeople(page, 1);
	await button(page, 'Make Maintainer', grace).click();
	await page.keyboard.press('Enter');
	const problems = page.getByRole('link', { name: 'Problems' });
	await problems.focus();
	answer.release();
	await expect(member(page, grace).getByText('Maintainer', { exact: true })).toBeVisible();
	await oneTurn(page);
	await expect(problems).toBeFocused();
});

test('a person who went on to the search keeps the focus there', async ({ page, server }) => {
	setPeople(server, [[grace, 'viewer']]);
	const answer = held(server.projectPeople.sendChange);
	server.projectPeople.changeAnswer = answer.answer;
	await openPeople(page, 1);
	await button(page, 'Make Maintainer', grace).click();
	await page.keyboard.press('Enter');
	await searchField(page).focus();
	answer.release();
	await expect(member(page, grace).getByText('Maintainer', { exact: true })).toBeVisible();
	await oneTurn(page);
	await expect(searchField(page)).toBeFocused();
});

test('the title gets a focus that the new list took from another row', async ({ page, server }) => {
	setPeople(server, [
		[grace, 'viewer'],
		[hedy, 'viewer']
	]);
	const answer = held(server.projectPeople.sendChange);
	server.projectPeople.changeAnswer = answer.answer;
	await openPeople(page, 2);
	await button(page, 'Make Maintainer', grace).click();
	await page.keyboard.press('Enter');
	await button(page, 'Make Maintainer', hedy).focus();
	answer.release();
	await expect(member(page, grace).getByText('Maintainer', { exact: true })).toBeVisible();
	await expect(part(page, 'People')).toBeFocused();
});

test('a change that is "not found" while Fixes cannot say why does not blame the person', async ({
	page,
	server
}) => {
	setPeople(server, [[grace, 'viewer']]);
	await openPeople(page, 1);
	server.projectPeople.changeAnswer = answers.notFound;
	server.projects.readAnswer = server.sessionAnswer = answers.databaseDown;
	await button(page, 'Make Maintainer', grace).click();
	await button(page, 'Confirm', grace).click();
	await expect(alert(page)).toHaveText(NOT_CHANGED);
	await expect(title(page, 'Billing')).toBeVisible();
});

test('a list that does not load again after a change is an alert, and nothing is sent twice', async ({
	page,
	server
}) => {
	setPeople(server, [[grace, 'viewer']]);
	await openPeople(page, 1);
	server.projectPeople.listAnswer = answers.databaseDown;
	await button(page, 'Make Maintainer', grace).click();
	await button(page, 'Confirm', grace).click();
	await expect(alert(page)).toHaveText(NO_PEOPLE);
	// The old role is not on the screen beside the news.
	await expect(member(page, grace).getByText('Viewer', { exact: true })).toHaveCount(0);
	server.projectPeople.listAnswer = undefined;
	await tryAgain(page).click();
	await expect(member(page, grace).getByText('Maintainer', { exact: true })).toBeVisible();
	expect(changes(server)).toHaveLength(1);
});

test('a change on a later page loads that page again', async ({ page, server }) => {
	setPeople(
		server,
		manyPeople.map((one) => [one, 'viewer'] as const)
	);
	const [first] = manyPeople;
	if (!first) throw new Error('the list has nobody');
	await openPeople(page, 25);
	await pager(page).click();
	await expect(members(page)).toHaveCount(2);
	await button(page, 'Remove from Project', first).click();
	await button(page, 'Confirm', first).click();
	await expect(members(page)).toHaveText([/^Person 11/]);
	expect(new URL(page.url()).searchParams.get('cursor')).toBe('25+/=');
});

test('Confirm without a session leads to the sign-in page', async ({ page, server }) => {
	setPeople(server, [[hedy, 'viewer']]);
	await openPeople(page, 1);
	await button(page, 'Make Maintainer', hedy).click();
	server.person = undefined;
	await button(page, 'Confirm', hedy).click();
	await expect(page.getByText('Your session ended.')).toBeVisible();
	await expect(panel(page)).toHaveCount(0);
});
