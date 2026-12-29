// Browser tests: each change that moves the right to approve, with its sentence before Confirm and who approves after it.
import { expect, test } from './built-interface';
import { billing } from './built-projects';
import type { Person } from './lib/api/client';
import {
	type Action,
	type Row,
	ada,
	approves,
	button,
	changeOf,
	changes,
	effects,
	expectApprovers,
	grace,
	hedy,
	NOBODY_APPROVES,
	maintainersApprove,
	member,
	namedApprove,
	openPeople,
	peopleOf,
	said,
	setPeople
} from './project-people-panel';
import { expectSeen, status } from './projects-panel';

const maintainers: Row[] = [
	[ada, 'maintainer'],
	[hedy, 'maintainer']
];
/** Each change of Grace that moves the right to approve, with its sentence. */
const steps: {
	name: string;
	people: Row[];
	/** Whose name an Admin removed before. */
	removed?: Person;
	action: Action;
	effect: string;
	after: string;
	approvers: Person[];
}[] = [
	{
		name: 'the first name also names the Maintainers of this moment',
		people: [...maintainers, [grace, 'viewer']],
		action: 'Name as Approver',
		effect: effects.firstName(grace),
		after: namedApprove(3),
		approvers: [ada, grace, hedy]
	},
	{
		name: 'the first name can be the one of a Maintainer',
		people: [...maintainers, [grace, 'maintainer']],
		action: 'Name as Approver',
		effect: effects.firstName(grace),
		after: namedApprove(3),
		approvers: [ada, grace, hedy]
	},
	{
		name: 'the first name beside the only Maintainer',
		people: [
			[ada, 'maintainer'],
			[grace, 'viewer']
		],
		action: 'Name as Approver',
		effect: effects.firstName(grace),
		after: namedApprove(2),
		approvers: [ada, grace]
	},
	{
		name: 'the first name is the one of the only Maintainer',
		people: [
			[grace, 'maintainer'],
			[hedy, 'viewer']
		],
		action: 'Name as Approver',
		effect: effects.firstNameAlone(grace),
		after: namedApprove(1),
		approvers: [grace]
	},
	{
		name: 'the first name in a Project without a Maintainer',
		people: [
			[grace, 'viewer'],
			[hedy, 'viewer']
		],
		action: 'Name as Approver',
		effect: effects.firstNameAlone(grace),
		after: namedApprove(1),
		approvers: [grace]
	},
	{
		name: 'a second name',
		people: [
			[grace, 'viewer'],
			[hedy, 'viewer', 'named']
		],
		action: 'Name as Approver',
		effect: effects.named(grace),
		after: namedApprove(2),
		approvers: [grace, hedy]
	},
	{
		name: 'one of two names goes away',
		people: [
			[grace, 'viewer', 'named'],
			[hedy, 'viewer', 'named']
		],
		action: 'Remove Approver',
		effect: effects.notNamed(grace),
		after: namedApprove(1),
		approvers: [hedy]
	},
	{
		name: 'the last name goes away, and a removed Maintainer approves again',
		people: [
			[ada, 'maintainer'],
			[grace, 'viewer', 'named']
		],
		removed: ada,
		action: 'Remove Approver',
		effect: effects.notNamedLast(grace),
		after: maintainersApprove(1),
		approvers: [ada]
	},
	{
		name: 'the last name of a Maintainer goes away, who still approves',
		people: [
			[ada, 'maintainer'],
			[grace, 'maintainer', 'named']
		],
		removed: ada,
		action: 'Remove Approver',
		effect: effects.notNamedLastMaintainer(grace),
		after: maintainersApprove(2),
		approvers: [ada, grace]
	},
	{
		name: 'the last name goes away with the role',
		people: [
			[ada, 'maintainer'],
			[grace, 'viewer', 'named']
		],
		removed: ada,
		action: 'Remove from Project',
		effect: effects.takenLast(grace),
		after: maintainersApprove(1),
		approvers: [ada]
	},
	{
		name: 'the last name goes away with the role Maintainer',
		people: [
			[ada, 'maintainer'],
			[grace, 'maintainer', 'named']
		],
		removed: ada,
		action: 'Make Viewer',
		effect: effects.viewerLast(grace),
		after: maintainersApprove(1),
		approvers: [ada]
	},
	{
		name: 'a name goes away with the role, and another one stays',
		people: [
			[grace, 'viewer', 'named'],
			[hedy, 'viewer', 'named']
		],
		action: 'Remove from Project',
		effect: effects.takenNoApprover(grace),
		after: namedApprove(1),
		approvers: [hedy]
	},
	{
		name: 'a Viewer with a name becomes Maintainer and keeps it',
		people: [[grace, 'viewer', 'named']],
		action: 'Make Maintainer',
		effect: effects.maintainerWithName(grace),
		after: namedApprove(1),
		approvers: [grace]
	},
	{
		name: 'a Viewer without a name becomes Maintainer beside a name, and cannot approve',
		people: [
			[grace, 'viewer'],
			[hedy, 'viewer', 'named']
		],
		action: 'Make Maintainer',
		effect: effects.maintainerWithoutName(grace),
		after: namedApprove(1),
		approvers: [hedy]
	},
	{
		name: 'a Maintainer without a name loses only the role',
		people: [
			[grace, 'maintainer'],
			[hedy, 'viewer', 'named']
		],
		removed: grace,
		action: 'Make Viewer',
		effect: effects.viewer(grace),
		after: namedApprove(1),
		approvers: [hedy]
	},
	{
		name: 'the last name goes away in a Project without a Maintainer',
		people: [
			[grace, 'viewer', 'named'],
			[hedy, 'viewer']
		],
		action: 'Remove Approver',
		effect: effects.notNamedLast(grace),
		after: NOBODY_APPROVES,
		approvers: []
	},
	{
		name: 'the only Maintainer becomes a Viewer while nobody is named',
		people: [
			[grace, 'maintainer'],
			[hedy, 'viewer']
		],
		action: 'Make Viewer',
		effect: effects.viewerNobodyLeft(grace),
		after: NOBODY_APPROVES,
		approvers: []
	},
	{
		name: 'the only Maintainer loses the role while nobody is named',
		people: [
			[grace, 'maintainer'],
			[hedy, 'viewer']
		],
		action: 'Remove from Project',
		effect: effects.takenNobodyLeft(grace),
		after: NOBODY_APPROVES,
		approvers: []
	}
];

for (const { name, people, removed, action, effect, after, approvers } of steps) {
	test(`${name}: the page says it before Confirm, and then who can approve`, async ({
		page,
		server
	}) => {
		setPeople(server, people);
		if (removed) server.projectPeople.name(billing, removed, false);
		await openPeople(page, people.length);
		await button(page, action, grace).click();
		await expect(button(page, 'Confirm', grace)).toHaveAccessibleDescription(effect);
		await expectSeen(member(page, grace).getByText(effect, { exact: true }));
		await page.keyboard.press('Enter');
		// The list, the change and the list again: some sentences are the same before and after it.
		await expect.poll(() => server.projectPeople.asked).toHaveLength(3);
		await expect(status(page, 'Loading')).toHaveCount(0);
		await expectApprovers(page, after, approvers);
	});
}

test('while nobody is named, a Maintainer has no Remove Approver', async ({ page, server }) => {
	setPeople(server, [
		[ada, 'maintainer'],
		[grace, 'viewer']
	]);
	await openPeople(page, 2);
	await expectSeen(approves(page, ada));
	await expect(member(page, ada).getByRole('button')).toHaveText([
		/^Make Viewer/,
		/^Name as Approver/,
		/^Remove from Project/
	]);
	await button(page, 'Name as Approver', grace).click();
	await page.keyboard.press('Enter');
	await expect(status(page, said.named(grace))).toHaveCount(1);
	// The first name named Ada too, so an Admin can take the right from her now.
	await expect(button(page, 'Name as Approver', ada)).toHaveCount(0);
	await button(page, 'Remove Approver', ada).click();
	await page.keyboard.press('Enter');
	await expect(status(page, said.notNamed(ada))).toHaveCount(1);
	await expectApprovers(page, namedApprove(1), [grace]);
	expect(changes(server)).toEqual([
		changeOf(grace, { is_approver: true }),
		changeOf(ada, { is_approver: false })
	]);
	await page.goto(peopleOf(billing));
	await expect(member(page, ada).getByText('Maintainer', { exact: true })).toBeVisible();
});
