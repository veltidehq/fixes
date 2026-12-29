// Locators, names and sentences of the tab People of a Project, for its browser tests.
import { type Page, expect } from '@playwright/test';
import { type Server, people } from './built-interface';
import type { Question } from './built-model';
import type { Change, ProjectRole } from './built-project-people';
import { type Project, billing, projectPath, website } from './built-projects';
import type { Person } from './lib/api/client';
import { NOT_FOUND, expectSeen, oneTurn, panel, rows } from './projects-panel';

export const peopleOf = ({ id }: Project) => `/projects/${id}/people`;

/** Who a test is about. The newest person is Hedy, then Grace, then Ada. */
export const ada: Person = people.admin;
export const grace: Person = people.withoutRole;
export const hedy: Person = {
	id: '019b4f2b-1c55-7e04-b6a1-3f9d2c7e5a10',
	name: 'Hedy Lamarr',
	email: null,
	is_admin: false
};
/** More people than one page of the list has, the oldest first. */
export const manyPeople: Person[] = Array.from({ length: 27 }, (_, index) => ({
	id: `019b4f2c-0000-7000-8000-0000000000${String(index + 10)}`,
	name: `Person ${String(index + 10)}`,
	email: `person-${String(index + 10)}@example.com`,
	is_admin: false
}));

// The spec fixes these texts.
export const NOBODY_APPROVES = 'Nobody can approve yet.';
export const APPROVER = 'Approver';
export const ADD = 'Add a person';
export const NO_ROLE = 'You have no role in Fixes yet. Ask an Admin for access.';

// The spec does not fix these sentences. They are only here, so Build can change one in one place.
export const TABS = 'Parts of this Project';
export const OWN_PROJECTS = 'The Projects in which you have a role.';
export const NO_LIMITS_YET = 'Nobody set the limits yet, so no Run starts.';
export const NO_PEOPLE = 'Fixes did not get the people of this Project.';
export const NOT_SEARCHED = 'Fixes did not search for people. Try again.';
export const NOT_CHANGED = 'Fixes did not confirm this change. Try again.';
export const ROLE_NEEDED =
	'Only a person with a role in this Project can be an Approver. Give the role first.';
export const APPROVES_BY_ROLE =
	'Nobody is named as Approver, so this person can approve as a Maintainer.';
export const UNKNOWN_PERSON = 'Fixes does not know this person any more. Reload the page.';
export const ONLY_KNOWN =
	'You find only people who signed in to Fixes at some time and have no role in this Project.';
export const MORE_MATCH = 'More than 25 people match. Enter more of the name or email address.';
export const nobodyMatches = (search: string) => `No people match “${search}”.`;

/** Who can approve now. */
export const maintainersApprove = (count: number) =>
	count === 1
		? 'Nobody is named as Approver, so the one Maintainer can approve.'
		: `Nobody is named as Approver, so the ${String(count)} Maintainers can approve.`;
export const namedApprove = (count: number) =>
	count === 1
		? 'Only the one named Approver can approve.'
		: `Only the ${String(count)} named Approvers can approve.`;

export const who = ({ name, email }: Person) => `${name} (${email ?? 'No email address'})`;
const AGAIN =
	'because nobody is named then, each Maintainer can approve, also one whose name was removed earlier. Without a Maintainer, nobody can approve';
/** The sentence before Confirm. `last` is for the last name, which goes away with the change. */
export const effects = {
	maintainer: (one: Person) =>
		`${who(one)} gets the role Maintainer, so this person can change the limits, test the connection and approve.`,
	maintainerWithoutName: (one: Person) =>
		`${who(one)} gets the role Maintainer, so this person can change the limits and test the connection, but not approve without a name.`,
	maintainerWithName: (one: Person) =>
		`${who(one)} gets the role Maintainer, so this person can change the limits and test the connection, and still approve.`,
	viewer: (one: Person) =>
		`${who(one)} gets the role Viewer, so this person can only read this Project.`,
	viewerNoApprover: (one: Person) =>
		`${who(one)} gets the role Viewer, so this person can only read this Project and no longer approve.`,
	viewerNobodyLeft: (one: Person) =>
		`${who(one)} gets the role Viewer, so this person can only read this Project. Then nobody can approve.`,
	viewerLast: (one: Person) =>
		`${who(one)} gets the role Viewer, so this person can only read this Project, and ${AGAIN}.`,
	taken: (one: Person) =>
		`${who(one)} loses the role in this Project, and sees it then only with the role Admin.`,
	takenNoApprover: (one: Person) =>
		`${who(one)} loses the role in this Project, can no longer approve, and sees it then only with the role Admin.`,
	takenNobodyLeft: (one: Person) =>
		`${who(one)} loses the role in this Project, and sees it then only with the role Admin. Then nobody can approve.`,
	takenLast: (one: Person) => `${who(one)} loses the role in this Project, and ${AGAIN}.`,
	firstName: (one: Person) =>
		`After this, only named people can approve: ${who(one)} and each person who is a Maintainer now.`,
	firstNameAlone: (one: Person) => `After this, only ${who(one)} can approve.`,
	named: (one: Person) => `${who(one)} can then approve too.`,
	notNamed: (one: Person) => `${who(one)} can no longer approve.`,
	notNamedLast: (one: Person) => `${who(one)} can no longer approve, and ${AGAIN}.`,
	notNamedLastMaintainer: (one: Person) =>
		`${who(one)} loses the name but can still approve, because nobody is named then and each Maintainer can approve, also one whose name was removed earlier.`
};
/** What a screen reader hears after a change. */
export const said = {
	maintainer: ({ name }: Person) => `${name} is now a Maintainer of this Project.`,
	viewer: ({ name }: Person) => `${name} is now a Viewer of this Project.`,
	taken: ({ name }: Person) => `${name} has no role in this Project any more.`,
	named: ({ name }: Person) => `${name} is now named as Approver.`,
	notNamed: ({ name }: Person) => `${name} is no longer named as Approver.`
};

/** The words on each button of a person, before the name for a screen reader. */
export type Action =
	| 'Make Maintainer'
	| 'Make Viewer'
	| 'Remove from Project'
	| 'Name as Approver'
	| 'Remove Approver'
	| 'Add as Maintainer'
	| 'Add as Viewer'
	| 'Confirm'
	| 'Changing…'
	| 'Cancel';

export const tabs = (page: Page) =>
	panel(page).getByRole('navigation', { name: TABS }).getByRole('link');
export const part = (page: Page, name: string) =>
	panel(page).getByRole('heading', { level: 3, name, exact: true });
/** The people with a role, without the ones that the search found. */
export const members = (page: Page) =>
	panel(page).getByRole('list', { name: 'People of this Project' }).getByRole('listitem');
export const member = (page: Page, { name }: Person) => members(page).filter({ hasText: name });
export const found = (page: Page) =>
	panel(page).getByRole('list', { name: 'People without a role here' }).getByRole('listitem');
export const button = (page: Page, action: Action, { name }: Person) =>
	panel(page).getByRole('button', { name: `${action} (${name})`, exact: true });
/** Confirm of each open question, also while its change is on its way. */
export const openQuestions = (page: Page) =>
	panel(page).getByRole('button', { name: /^(Confirm|Changing…) / });
export const searchField = (page: Page) =>
	panel(page).getByLabel('Name or email address', { exact: true });
/** Also while the search is on its way, when the button says so. */
export const searchButton = (page: Page) => panel(page).getByRole('button', { name: /^Search/ });
export const tryAgain = (page: Page) => page.getByRole('button', { name: /^Try/ });
export const pager = (page: Page) =>
	panel(page).getByRole('navigation', { name: 'Pages of people' }).getByRole('link');

/** The questions of the tab as a test compares them. */
export const read = (project = billing): Question => ({
	method: 'GET',
	path: `${projectPath(project.id)}/people`,
	body: null
});
export const changeOf = (person: Person, body: Change, project = billing): Question => ({
	method: 'PATCH',
	path: `${projectPath(project.id)}/people/${person.id}`,
	body
});
export const changes = (server: Server) =>
	server.projectPeople.asked.filter(({ method }) => method === 'PATCH');

/** The right to approve of one person, in words. */
export const approves = (page: Page, one: Person) =>
	member(page, one).getByText(APPROVER, { exact: true });

/** The sentence about the whole Project, and "Approver" at each of these people and at nobody else. */
export async function expectApprovers(page: Page, sentence: string, approvers: Person[]) {
	await expectSeen(panel(page).getByText(sentence, { exact: true }));
	await expect(members(page).getByText(APPROVER, { exact: true })).toHaveCount(approvers.length);
	for (const one of approvers) await expectSeen(approves(page, one));
}

/** A person with the role in Billing, who can have a name as Approver. */
export type Row = readonly [Person, ProjectRole, 'named'?];

/** Gives Billing its people. */
export function setPeople(server: Server, roles: readonly Row[]) {
	server.projects.all = [billing, website];
	server.everyone = [...new Set([ada, grace, hedy, ...roles.map(([person]) => person)])];
	for (const [person, role] of roles) server.projectPeople.change(billing, person, role);
	for (const [person, , isNamed] of roles) {
		if (isNamed) server.projectPeople.name(billing, person);
	}
}

/** Grace uses the page with this role in Billing. Website is there too, and hidden from her. */
export function signInAs(server: Server, role: ProjectRole | null, project = billing) {
	if (server.projects.all.length === 0) server.projects.all = [billing, website];
	server.projectPeople.change(project, grace, role);
	server.person = grace;
}

export async function openPeople(page: Page, count: number, project = billing) {
	await page.goto(peopleOf(project));
	await expect(members(page)).toHaveCount(count);
}

/** Lets 30 s pass, and waits for the answers that come then and for one turn of the page after them. */
export async function afterThirtySeconds(page: Page, paths = ['**/readyz', '**/api/v1/people/me']) {
	const questions = paths.map((path) => page.waitForRequest(path, { timeout: 5000 }));
	await Promise.all([...questions, page.clock.fastForward(30_000)]);
	for (const question of questions) {
		// Without a connection, there is no response.
		const response = await (await question).response();
		await response?.finished();
	}
	await oneTurn(page);
}

export const notFound = (page: Page) => page.getByRole('heading', { level: 1, name: NOT_FOUND });

/** Grace has a role in Website and another one in Billing. Ada and Hedy are there too. */
export function startWithTwo(server: Server, role: ProjectRole = 'maintainer') {
	setPeople(server, [
		[ada, 'maintainer'],
		[hedy, 'viewer']
	]);
	signInAs(server, role);
	server.projectPeople.change(website, grace, 'viewer');
}

/** The page of an unknown address, and nothing of the Project or its people on the screen. */
export async function expectGone(page: Page) {
	await expect(notFound(page)).toBeVisible();
	await expect(page).toHaveTitle(`${NOT_FOUND} · Fixes`);
	await expect(panel(page)).toHaveCount(0);
	await expect(tryAgain(page)).toHaveCount(0);
	// NOTE: not the whole body, because SvelteKit keeps the title of the last page change there for a screen reader.
	await expect(page.getByRole('main')).not.toContainText(/Billing|acme|Lovelace|Lamarr/);
}

/** The list of the Projects has only Website, also after the way there in the same document. */
export async function expectNotInTheList(page: Page) {
	await page
		.getByRole('navigation', { name: 'Main' })
		.getByRole('link', { name: 'Projects' })
		.click();
	await expect(rows(page)).toHaveText([/^Website/]);
	await expect(page.getByRole('main')).not.toContainText('Billing');
}
