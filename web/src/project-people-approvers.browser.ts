// Browser tests: who can approve in a Project now, for the whole Project and not for the page of the list.
import { expect, test } from './built-interface';
import { billing } from './built-projects';
import type { Person } from './lib/api/client';
import {
	NOBODY_APPROVES,
	type Row,
	ada,
	button,
	effects,
	expectApprovers,
	grace,
	hedy,
	maintainersApprove,
	manyPeople,
	member,
	namedApprove,
	openPeople,
	pager,
	setPeople,
	signInAs
} from './project-people-panel';
import { expectSeen, panel } from './projects-panel';

const now: { name: string; people: Row[]; sentence: string; approvers: Person[] }[] = [
	{ name: 'nobody', people: [], sentence: NOBODY_APPROVES, approvers: [] },
	{ name: 'only Viewers', people: [[grace, 'viewer']], sentence: NOBODY_APPROVES, approvers: [] },
	{
		name: 'one Maintainer',
		people: [
			[ada, 'maintainer'],
			[grace, 'viewer']
		],
		sentence: maintainersApprove(1),
		approvers: [ada]
	},
	{
		name: 'two Maintainers',
		people: [
			[ada, 'maintainer'],
			[hedy, 'maintainer']
		],
		sentence: maintainersApprove(2),
		approvers: [ada, hedy]
	},
	{
		name: 'one named Viewer',
		people: [
			[grace, 'viewer', 'named'],
			[hedy, 'viewer']
		],
		sentence: namedApprove(1),
		approvers: [grace]
	},
	{
		name: 'a named Viewer and the Maintainers of that moment',
		people: [
			[ada, 'maintainer'],
			[grace, 'viewer', 'named']
		],
		sentence: namedApprove(2),
		approvers: [ada, grace]
	}
];

for (const { name, people, sentence, approvers } of now) {
	test(`with ${name}, the tab says who can approve now`, async ({ page, server }) => {
		setPeople(server, people);
		await openPeople(page, people.length);
		await expectApprovers(page, sentence, approvers);
	});
}

test('a Viewer reads who can approve, and that nobody can', async ({ page, server }) => {
	signInAs(server, 'viewer');
	await openPeople(page, 1);
	await expectApprovers(page, NOBODY_APPROVES, []);
	server.projectPeople.change(billing, ada, 'maintainer');
	await page.reload();
	await expectApprovers(page, maintainersApprove(1), [ada]);
});

test('the sentence is about the whole Project and not about the page', async ({ page, server }) => {
	const [oldest, ...others] = manyPeople;
	if (!oldest) throw new Error('the list has nobody');
	// The only Approver is on the second page, and later the two are on two pages.
	setPeople(server, [
		[oldest, 'viewer', 'named'],
		...others.map((one) => [one, 'viewer'] as const)
	]);
	await openPeople(page, 25);
	await expectApprovers(page, namedApprove(1), []);
	server.projectPeople.change(billing, ada, 'viewer');
	server.projectPeople.change(billing, ada, 'maintainer');
	server.projectPeople.name(billing, ada);
	await page.reload();
	await expectApprovers(page, namedApprove(2), [ada]);
	// One name is on this page, and it is not the last one.
	await button(page, 'Remove Approver', ada).click();
	await expect(button(page, 'Confirm', ada)).toHaveAccessibleDescription(effects.notNamed(ada));
	await pager(page).click();
	// The sentence is the same on both pages, so the row shows that the page changed.
	await expect(member(page, oldest)).toHaveCount(1);
	await expectApprovers(page, namedApprove(2), [oldest]);
	await button(page, 'Remove Approver', oldest).click();
	await expect(button(page, 'Confirm', oldest)).toHaveAccessibleDescription(
		effects.notNamed(oldest)
	);
});

test('26 Maintainers approve, also the one on the second page', async ({ page, server }) => {
	setPeople(
		server,
		manyPeople.slice(0, 26).map((one) => [one, 'maintainer'] as const)
	);
	await openPeople(page, 25);
	await expectSeen(panel(page).getByText(maintainersApprove(26), { exact: true }));
});
