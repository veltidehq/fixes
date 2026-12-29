// What an Admin can change for a person of a Project, and the sentence about who can approve after it.
import type { Person } from '#lib/api/client.js';
import type {
	ProjectPeoplePage,
	ProjectPerson,
	ProjectPersonChange
} from '#lib/api/project-people.js';
import { text } from '#lib/text.js';

export interface PersonAction {
	label: string;
	/** The sentence before Confirm. */
	effect: string;
	change: ProjectPersonChange;
	/** The sentence after it. */
	done: string;
}

const { effects, done, add, noEmail, ...words } = text.projects.people;

const inWords = ({ name, email }: Pick<Person, 'name' | 'email'>) =>
	`${name} (${email ?? noEmail})`;

type Approvers = Pick<ProjectPeoplePage, 'are_approvers_named' | 'approver_count'>;

/** Each change of a person who has a role, in the order of the buttons. */
export function actionsOf(
	person: ProjectPerson,
	{ are_approvers_named, approver_count }: Approvers
): PersonAction[] {
	const isMaintainer = person.role === 'maintainer';
	const isNamed = are_approvers_named && person.is_approver;
	const isLastName = isNamed && approver_count === 1;
	const isOnlyMaintainer = !are_approvers_named && isMaintainer && approver_count === 1;
	/** With the last name, the Maintainers approve again, and perhaps the Admin does not expect it. */
	const withLoss = <T>(last: T, approver: T, only: T, other: T): T => {
		if (isOnlyMaintainer) return only;
		if (isLastName) return last;
		return person.is_approver ? approver : other;
	};
	const role = isMaintainer
		? viewer(
				person,
				withLoss(
					effects.viewerLast,
					effects.viewerNoApprover,
					effects.viewerNobodyLeft,
					effects.viewer
				)
			)
		: maintainer(person, are_approvers_named, isNamed);
	const name = isNamed
		? removeName(person, isLastName, isMaintainer)
		: nameAsApprover(person, are_approvers_named, approver_count > (isMaintainer ? 1 : 0));
	const effect = withLoss(
		effects.takenLast,
		effects.takenNoApprover,
		effects.takenNobodyLeft,
		effects.taken
	);
	return [
		role,
		name,
		{
			label: words.remove,
			effect: effect(inWords(person)),
			change: { role: null },
			done: done.taken(person.name)
		}
	];
}

/** Both roles for a person who has none in this Project. */
export function waysToAdd(person: Person, areApproversNamed: boolean): PersonAction[] {
	return [
		{ ...maintainer(person, areApproversNamed, false), label: add.asMaintainer },
		{ ...viewer(person, effects.viewer), label: add.asViewer }
	];
}

type Named = Pick<Person, 'name' | 'email'>;

function maintainer(person: Named, areNamed: boolean, isNamed: boolean): PersonAction {
	const withNames = isNamed ? effects.maintainerWithName : effects.maintainerWithoutName;
	return {
		label: words.makeMaintainer,
		effect: (areNamed ? withNames : effects.maintainer)(inWords(person)),
		change: { role: 'maintainer' },
		done: done.maintainer(person.name)
	};
}

const viewer = (person: Named, effect: (who: string) => string): PersonAction => ({
	label: words.makeViewer,
	effect: effect(inWords(person)),
	change: { role: 'viewer' },
	done: done.viewer(person.name)
});

function nameAsApprover(person: Named, areNamed: boolean, hasMaintainers: boolean): PersonAction {
	const first = hasMaintainers ? effects.firstName : effects.firstNameAlone;
	return {
		label: words.name,
		effect: (areNamed ? effects.named : first)(inWords(person)),
		change: { is_approver: true },
		done: done.named(person.name)
	};
}

function removeName(person: Named, isLast: boolean, isMaintainer: boolean): PersonAction {
	const last = isMaintainer ? effects.notNamedLastMaintainer : effects.notNamedLast;
	return {
		label: words.removeName,
		effect: (isLast ? last : effects.notNamed)(inWords(person)),
		change: { is_approver: false },
		done: done.notNamed(person.name)
	};
}
