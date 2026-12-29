// Browser tests: an Admin looks for a person and adds the person to a Project with a role.
import type { Page } from '@playwright/test';
import { answers, expect, held, test } from './built-interface';
import { billing } from './built-projects';
import {
	ADD,
	MORE_MATCH,
	NOT_CHANGED,
	NOT_SEARCHED,
	ONLY_KNOWN,
	ada,
	button,
	changeOf,
	changes,
	effects,
	found,
	grace,
	hedy,
	manyPeople,
	member,
	members,
	nobodyMatches,
	openPeople,
	openQuestions,
	part,
	peopleOf,
	said,
	searchButton,
	searchField,
	setPeople
} from './project-people-panel';
import { alert, expectSeen, oneTurn, panel, status } from './projects-panel';

async function search(page: Page, words: string) {
	await searchField(page).fill(words);
	await page.keyboard.press('Enter');
}

for (const { action, role, effect, news } of [
	{
		action: 'Add as Maintainer',
		role: 'maintainer',
		effect: effects.maintainer(grace),
		news: said.maintainer(grace)
	},
	{
		action: 'Add as Viewer',
		role: 'viewer',
		effect: effects.viewer(grace),
		news: said.viewer(grace)
	}
] as const) {
	test(`${action} after a search gives the role, and the list has the person`, async ({
		page,
		server
	}) => {
		setPeople(server, [[ada, 'maintainer']]);
		await openPeople(page, 1);
		await expect(part(page, ADD)).toBeVisible();
		await expectSeen(panel(page).getByText(ONLY_KNOWN));
		await expect(found(page)).toHaveCount(0);
		await search(page, 'HOPP');
		await expect(found(page)).toHaveCount(1);
		await expect(status(page, '1 person matches.')).toHaveCount(1);
		await expectSeen(found(page).getByText(grace.name, { exact: true }));
		await expectSeen(found(page).getByText('grace@example.com', { exact: true }));
		expect(server.projectPeople.searches).toEqual([
			{ search: 'HOPP', without_role_in: billing.id }
		]);

		await button(page, action, grace).click();
		await expect(button(page, 'Confirm', grace)).toBeFocused();
		await expect(button(page, 'Confirm', grace)).toHaveAccessibleDescription(effect);
		await expectSeen(found(page).getByText(effect, { exact: true }));
		await page.keyboard.press('Escape');
		await expect(button(page, action, grace)).toBeFocused();
		expect(changes(server)).toEqual([]);

		await page.keyboard.press('Enter');
		await button(page, 'Confirm', grace).click();
		await expect(status(page, news)).toHaveCount(1);
		expect(changes(server)).toEqual([changeOf(grace, { role })]);
		await expect(members(page)).toHaveCount(2);
		await expect(member(page, grace).getByText(new RegExp(`^${role}$`, 'i'))).toBeVisible();
		// The person has a role now, so nobody can add the same person again.
		await expect(found(page)).toHaveCount(0);
		await expect(part(page, 'People')).toBeFocused();
	});
}

test('a new Maintainer in a Project with named Approvers cannot approve, and the sentence says so', async ({
	page,
	server
}) => {
	setPeople(server, [[hedy, 'viewer', 'named']]);
	await openPeople(page, 1);
	await search(page, 'grace');
	await button(page, 'Add as Maintainer', grace).click();
	await expect(button(page, 'Confirm', grace)).toHaveAccessibleDescription(
		effects.maintainerWithoutName(grace)
	);
	await page.keyboard.press('Enter');
	await expect(member(page, grace)).toHaveCount(1);
	await expect(member(page, grace).getByText('Approver', { exact: true })).toHaveCount(0);
});

test('the sentence for a new Maintainer follows a name that an Admin just gave', async ({
	page,
	server
}) => {
	setPeople(server, [[hedy, 'viewer']]);
	await openPeople(page, 1);
	await button(page, 'Name as Approver', hedy).click();
	await page.keyboard.press('Enter');
	await expect(button(page, 'Remove Approver', hedy)).toBeVisible();
	await search(page, 'grace');
	await button(page, 'Add as Maintainer', grace).click();
	await expect(button(page, 'Confirm', grace)).toHaveAccessibleDescription(
		effects.maintainerWithoutName(grace)
	);
});

test('a search finds nobody who has a role here, and says when nobody matches', async ({
	page,
	server
}) => {
	setPeople(server, [[grace, 'viewer']]);
	await openPeople(page, 1);
	await search(page, 'grace');
	await expectSeen(panel(page).getByText(nobodyMatches('grace')));
	// The sentence is about the search that is done, not about the field.
	await searchField(page).fill('hedy');
	await expect(panel(page).getByText(nobodyMatches('hedy'))).toHaveCount(0);
	await panel(page).getByRole('button', { name: 'Clear search' }).click();
	await expect(searchField(page)).toHaveValue('');
	await expect(searchField(page)).toBeFocused();
	await expect(panel(page).getByText(nobodyMatches('grace'))).toHaveCount(0);
});

test('a search with more than 25 matches says so', async ({ page, server }) => {
	setPeople(server, []);
	server.everyone = [ada, ...manyPeople];
	await page.goto(peopleOf(billing));
	await search(page, 'person');
	await expect(found(page)).toHaveCount(25);
	await expectSeen(panel(page).getByText(MORE_MATCH));
	// A screen reader must not hear a number that is too small.
	await expect(panel(page).getByText('25 people match.', { exact: true })).toHaveCount(0);
	await search(page, 'person 3');
	await expect(found(page)).toHaveCount(7);
	await expect(status(page, '7 people match.')).toHaveCount(1);
	await search(page, 'person 12');
	await expect(found(page)).toHaveText([/^Person 12/]);
	await expect(panel(page).getByText(MORE_MATCH)).toHaveCount(0);
});

test('the browser asks for an empty field, and the field takes at most 100 signs', async ({
	page,
	server
}) => {
	setPeople(server, []);
	await page.goto(peopleOf(billing));
	await searchButton(page).click();
	await expect(searchField(page)).toBeFocused();
	expect(server.projectPeople.searches).toEqual([]);
	await searchField(page).pressSequentially('x'.repeat(101));
	await expect(searchField(page)).toHaveValue('x'.repeat(100));
	await page.keyboard.press('Enter');
	await expect(panel(page).getByText(nobodyMatches('x'.repeat(100)))).toBeVisible();
	await expect(alert(page)).toHaveCount(0);
});

for (const { name, answer } of [
	{ name: 'no database', answer: answers.databaseDown },
	{ name: 'a refusal', answer: answers.invalidRequest },
	{ name: 'a page of a proxy', answer: answers.proxyPage },
	{ name: 'an answer of another program', answer: answers.otherProgram }
]) {
	test(`${name} at the search is an alert, and the words stay`, async ({ page, server }) => {
		setPeople(server, [[ada, 'maintainer']]);
		await openPeople(page, 1);
		server.projectPeople.searchAnswer = answer;
		await search(page, 'grace');
		await expect(alert(page)).toHaveText(NOT_SEARCHED);
		await expectSeen(alert(page));
		await expect(searchField(page)).toHaveValue('grace');
		await expect(members(page)).toHaveCount(1);
		await expect(panel(page).getByText(nobodyMatches('grace'))).toHaveCount(0);
		server.projectPeople.searchAnswer = undefined;
		await searchButton(page).click();
		await expect(found(page)).toHaveCount(1);
		await expect(alert(page)).toHaveCount(0);
	});
}

test('a failed add is an alert, and the search and the question stay', async ({ page, server }) => {
	setPeople(server, [[ada, 'maintainer']]);
	await openPeople(page, 1);
	await search(page, 'grace');
	server.projectPeople.changeAnswer = answers.databaseDown;
	await button(page, 'Add as Viewer', grace).click();
	await page.keyboard.press('Enter');
	await expect(alert(page)).toHaveText(NOT_CHANGED);
	await expectSeen(found(page).getByRole('alert'));
	await expect(searchField(page)).toHaveValue('grace');
	await expect(button(page, 'Confirm', grace)).toBeFocused();
	await expect(button(page, 'Confirm', grace)).toHaveAccessibleDescription(effects.viewer(grace));
	await expect(member(page, grace)).toHaveCount(0);
	server.projectPeople.changeAnswer = undefined;
	await page.keyboard.press('Enter');
	await expect(member(page, grace)).toHaveCount(1);
	await expect(openQuestions(page)).toHaveCount(0);
});

test('an answer to an earlier search does not replace a newer one', async ({ page, server }) => {
	setPeople(server, []);
	await page.goto(peopleOf(billing));
	const old = held((route) => route.fulfill({ json: { people: [hedy], next_cursor: null } }));
	server.projectPeople.searchAnswer = old.answer;
	await search(page, 'hedy');
	await expect.poll(() => server.projectPeople.searches).toHaveLength(1);
	server.projectPeople.searchAnswer = undefined;
	await search(page, 'grace');
	await expect(found(page)).toHaveText([/^Grace Hopper/]);
	const answered = page.waitForResponse(/search=hedy/);
	old.release();
	await (await answered).finished();
	await oneTurn(page);
	await expect(found(page)).toHaveText([/^Grace Hopper/]);
});

test('spaces around a pasted address do not count', async ({ page, server }) => {
	setPeople(server, []);
	await page.goto(peopleOf(billing));
	await search(page, '  grace@example.com ');
	await expect(found(page)).toHaveText([/^Grace Hopper/]);
	expect(server.projectPeople.searches).toEqual([
		{ search: 'grace@example.com', without_role_in: billing.id }
	]);
});

for (const { name, isSent, after } of [
	{ name: 'words that nobody sent yet', isSent: false, after: [] },
	{ name: 'a newer search', isSent: true, after: [/^Hedy Lamarr/] }
]) {
	test(`the end of an add does not take away ${name}`, async ({ page, server }) => {
		setPeople(server, []);
		await page.goto(peopleOf(billing));
		await search(page, 'grace');
		const answer = held(server.projectPeople.sendChange);
		server.projectPeople.changeAnswer = answer.answer;
		await button(page, 'Add as Viewer', grace).click();
		await page.keyboard.press('Enter');
		await expect(button(page, 'Changing…', grace)).toBeFocused();
		await searchField(page).fill('hedy');
		if (isSent) {
			await page.keyboard.press('Enter');
			await expect(found(page)).toHaveText([/^Hedy Lamarr/]);
		}
		answer.release();
		await expect(member(page, grace)).toHaveCount(1);
		await oneTurn(page);
		await expect(searchField(page)).toHaveValue('hedy');
		await expect(searchField(page)).toBeFocused();
		await expect(found(page)).toHaveText(after);
	});
}
