// The text of the Projects. `text.ts` includes it.
import type { ProjectRole } from '#lib/api/client.js';

const number = new Intl.NumberFormat('en-GB');
const AFTER_THE_LAST_NAME =
	'because nobody is named then, each Maintainer can approve, also one whose name was removed earlier. Without a Maintainer, nobody can approve';

export const projectsText = {
	title: 'Projects',
	summary: 'There are no Projects yet.',
	allSummary: 'Each repository that Fixes works for.',
	ownSummary: 'The Projects in which you have a role.',
	detailTitle: 'No Project to show',
	detail:
		'A Project links a repository to its settings. In this version of Fixes, it has a connection test, limits and people. It has no Sources yet.',
	choose: 'Choose a Project from the list to see its connection, its limits and its people.',
	loading: 'Loading',
	failed: 'Fixes did not get the Projects.',
	noSuchPage: 'This address is not a page of the list.',
	pages: 'Pages of Projects',
	firstPage: 'First page',
	nextPage: 'Next page',
	/** The state of a connection in the list and in the Overview. */
	worked: (moment: string) => `GitHub worked on ${moment}`,
	didNotWork: (moment: string) => `GitHub failed on ${moment}`,
	openGithub: 'Open the GitHub settings',
	notConnected: 'Fixes has no GitHub App that it can use.',
	add: {
		title: 'Add Project',
		detail:
			'Fixes looks for the repository at GitHub first. It saves the Project only when its App reaches the repository.',
		name: 'Name',
		repository: 'Repository',
		repositoryHint: 'The owner and the name, for example acme/billing.',
		submit: 'Add Project',
		adding: 'Adding…',
		running: 'Fixes looks for the repository at GitHub. It can take up to 40 seconds.',
		failed: 'Fixes did not confirm the new Project. Try again.',
		refusals: {
			invalid_request:
				'Fixes cannot use these values. A name has at most 100 signs. Write the repository as owner/name, for example acme/billing.',
			repository_taken: 'This repository has a Project already. Look for it in the list.'
		} as Record<string, string>
	},
	tabs: { name: 'Parts of this Project', overview: 'Overview', people: 'People' },
	overview: {
		/** The title until Fixes knows the name. */
		title: 'Project',
		loading: 'Loading',
		failed: 'Fixes did not get this Project.',
		noLimits: 'Set the limits before the first Run. No Run starts until you save them.',
		/** For a person who cannot save them. */
		noLimitsYet: 'Nobody set the limits yet, so no Run starts.'
	},
	connection: {
		title: 'Connection',
		detail: 'Fixes finds the repository again after a new name or a move.',
		again: 'Test again',
		testing: 'Testing…',
		running: 'Fixes tests the connection. It can take up to 40 seconds.',
		passed: 'The connection works.',
		failed: 'Fixes did not test the connection. Try again.'
	},
	limits: {
		title: 'Limits',
		detail: 'They apply to Runs that start after you save.',
		runs: 'Runs at one time',
		runsHint: 'From 1 to 100.',
		minutes: 'Minutes for each Run',
		minutesHint: 'From 1 to 1,440, which is one day.',
		save: 'Save',
		saving: 'Saving…',
		saved: 'Saved.',
		notSaved: 'Fixes did not confirm this change. Try again.',
		invalid: 'Fixes cannot use these values. Check each field.'
	},
	people: {
		title: 'People',
		detail:
			'Everybody with a role in this Project. Maintainers come first, then the newest people. A page has 25 people.',
		list: 'People of this Project',
		loading: 'Loading',
		failed: 'Fixes did not get the people of this Project.',
		noSuchPage: 'This address is not a page of the list.',
		pages: 'Pages of people',
		firstPage: 'First page',
		nextPage: 'Next page',
		noEmail: 'No email address',
		roles: { maintainer: 'Maintainer', viewer: 'Viewer' } satisfies Record<ProjectRole, string>,
		approver: 'Approver',
		/** Who can approve now. */
		nobodyApproves: 'Nobody can approve yet.',
		maintainersApprove: (count: number) =>
			count === 1
				? 'Nobody is named as Approver, so the one Maintainer can approve.'
				: `Nobody is named as Approver, so the ${number.format(count)} Maintainers can approve.`,
		namedApprove: (count: number) =>
			count === 1
				? 'Only the one named Approver can approve.'
				: `Only the ${number.format(count)} named Approvers can approve.`,
		makeMaintainer: 'Make Maintainer',
		makeViewer: 'Make Viewer',
		remove: 'Remove from Project',
		name: 'Name as Approver',
		removeName: 'Remove Approver',
		/** The sentence before Confirm. */
		effects: {
			maintainer: (who: string) =>
				`${who} gets the role Maintainer, so this person can change the limits, test the connection and approve.`,
			maintainerWithoutName: (who: string) =>
				`${who} gets the role Maintainer, so this person can change the limits and test the connection, but not approve without a name.`,
			maintainerWithName: (who: string) =>
				`${who} gets the role Maintainer, so this person can change the limits and test the connection, and still approve.`,
			viewer: (who: string) =>
				`${who} gets the role Viewer, so this person can only read this Project.`,
			viewerNoApprover: (who: string) =>
				`${who} gets the role Viewer, so this person can only read this Project and no longer approve.`,
			viewerNobodyLeft: (who: string) =>
				`${who} gets the role Viewer, so this person can only read this Project. Then nobody can approve.`,
			viewerLast: (who: string) =>
				`${who} gets the role Viewer, so this person can only read this Project, and ${AFTER_THE_LAST_NAME}.`,
			taken: (who: string) =>
				`${who} loses the role in this Project, and sees it then only with the role Admin.`,
			takenNoApprover: (who: string) =>
				`${who} loses the role in this Project, can no longer approve, and sees it then only with the role Admin.`,
			takenNobodyLeft: (who: string) =>
				`${who} loses the role in this Project, and sees it then only with the role Admin. Then nobody can approve.`,
			takenLast: (who: string) =>
				`${who} loses the role in this Project, and ${AFTER_THE_LAST_NAME}.`,
			firstName: (who: string) =>
				`After this, only named people can approve: ${who} and each person who is a Maintainer now.`,
			firstNameAlone: (who: string) => `After this, only ${who} can approve.`,
			named: (who: string) => `${who} can then approve too.`,
			notNamed: (who: string) => `${who} can no longer approve.`,
			notNamedLast: (who: string) => `${who} can no longer approve, and ${AFTER_THE_LAST_NAME}.`,
			notNamedLastMaintainer: (who: string) =>
				`${who} loses the name but can still approve, because nobody is named then and each Maintainer can approve, also one whose name was removed earlier.`
		},
		/** What a screen reader hears after a change. */
		done: {
			maintainer: (name: string) => `${name} is now a Maintainer of this Project.`,
			viewer: (name: string) => `${name} is now a Viewer of this Project.`,
			taken: (name: string) => `${name} has no role in this Project any more.`,
			named: (name: string) => `${name} is now named as Approver.`,
			notNamed: (name: string) => `${name} is no longer named as Approver.`
		},
		notChanged: 'Fixes did not confirm this change. Try again.',
		unknownPerson: 'Fixes does not know this person any more. Reload the page.',
		refusals: {
			role_needed:
				'Only a person with a role in this Project can be an Approver. Give the role first.',
			approver_by_role: 'Nobody is named as Approver, so this person can approve as a Maintainer.'
		} as Record<string, string>,
		add: {
			title: 'Add a person',
			detail:
				'You find only people who signed in to Fixes at some time and have no role in this Project.',
			field: 'Name or email address',
			search: 'Search',
			searching: 'Searching…',
			clear: 'Clear search',
			list: 'People without a role here',
			found: (count: number) => (count === 1 ? '1 person matches.' : `${count} people match.`),
			nobody: (search: string) => `No people match “${search}”.`,
			more: 'More than 25 people match. Enter more of the name or email address.',
			failed: 'Fixes did not search for people. Try again.',
			asMaintainer: 'Add as Maintainer',
			asViewer: 'Add as Viewer'
		}
	}
};
