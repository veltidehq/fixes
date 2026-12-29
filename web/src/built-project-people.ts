// Answers of a pretend server for the people of a Project and their roles, for the browser tests.
import { type Route, expect } from '@playwright/test';
import type { Question } from './built-model';
import { PROJECTS_PATH, type Project } from './built-projects';
import type { Person } from './lib/api/client';

// TODO: the generated types of the contract take the place of these types.
export type ProjectRole = 'maintainer' | 'viewer';
export type Me = Person & { project_roles: { project_id: string; role: ProjectRole }[] };
export type ProjectPerson = Omit<Person, 'is_admin'> & { role: ProjectRole; is_approver: boolean };
export type ProjectPeoplePage = {
	people: ProjectPerson[];
	are_approvers_named: boolean;
	approver_count: number;
	next_cursor: string | null;
};
export type Change = { role: ProjectRole | null } | { is_approver: boolean };

type Answer = (route: Route) => Promise<void>;
type Refusals = Record<
	'invalidRequest' | 'notFound' | 'unknownPerson' | 'roleNeeded' | 'approverByRole',
	Answer
>;
/** The role of one person in one Project. `isNamed` is only the name, not the right to approve. */
type Member = { project: string; person: string; role: ProjectRole; isNamed: boolean };

const OF_PEOPLE = /^\/api\/v1\/projects\/([^/]+)\/people(?:\/([^/]+))?$/;
const OF_PROJECT = /^\/api\/v1\/projects\/([^/]+)(\/.*)?$/;
const PEOPLE_PATH = '/api/v1/people';
const PAGE_SIZE = 25;
const UUID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;
/** What a person can do in a Project without the role Admin. Each other operation of a Project is hidden. */
const LOWEST_ROLE: Record<string, ProjectRole | undefined> = {
	'GET ': 'viewer',
	'GET /people': 'viewer',
	'PUT /limits': 'maintainer',
	'POST /tests': 'maintainer'
};
/** A cursor has signs that an address must encode, as a real one can have. */
const cursorAfter = (rows: number) => `${String(rows)}+/=`;

/** Who uses the page, as the server says it. */
export const asMe = (person: Person, project_roles: Me['project_roles'] = []): Me => ({
	...person,
	project_roles
});

/** One page of these rows, or nothing for a cursor that the server did not give. */
function pageOf<T>(all: T[], cursor: string | null) {
	const pages = Math.max(1, Math.ceil(all.length / PAGE_SIZE));
	const starts = Array.from({ length: pages }, (_, page) => page * PAGE_SIZE);
	const start = starts.find((rows) => cursor === (rows ? cursorAfter(rows) : null));
	if (start === undefined) return undefined;
	const end = start + PAGE_SIZE;
	return { rows: all.slice(start, end), next_cursor: end < all.length ? cursorAfter(end) : null };
}

/** The change of a body, or nothing when the real server cannot read it. */
function readChange(body: unknown): Change | undefined {
	if (typeof body !== 'object' || body === null || Array.isArray(body)) return undefined;
	const [field, ...others] = Object.entries(body);
	if (!field || others.length > 0) return undefined;
	const [name, value] = field;
	const isRole = name === 'role' && ['maintainer', 'viewer', null].includes(value as string | null);
	const isName = name === 'is_approver' && typeof value === 'boolean';
	return isRole || isName ? (body as Change) : undefined;
}

/** Keeps the roles, refuses by role as the real server does, and has the operations of the people of a Project. */
export class ProjectPeople {
	/** Each call for the people of a Project, in its order, also one that failed. The path has the query. */
	asked: Question[] = [];
	/** The query of each search of an Admin for a person without a role. */
	searches: Record<string, string>[] = [];
	/** Each of these takes the place of the answer for one operation. */
	listAnswer: Answer | undefined;
	changeAnswer: Answer | undefined;
	searchAnswer: Answer | undefined;
	#members: Member[] = [];
	readonly #refusals: Refusals;
	readonly #everyone: () => Person[];
	readonly #projects: () => Project[];

	constructor(refusals: Refusals, everyone: () => Person[], projects: () => Project[]) {
		this.#refusals = refusals;
		this.#everyone = everyone;
		this.#projects = projects;
	}

	/** Another Admin changes a role, or no role with `null`. */
	change({ id: project }: Project, { id: person }: Person, role: ProjectRole | null) {
		const before = this.#find(project, person);
		const others = this.#members.filter((one) => one !== before);
		// The loss of the role Maintainer takes the name too.
		const isDemoted = before?.role === 'maintainer' && role === 'viewer';
		const isNamed = before?.isNamed === true && !isDemoted;
		this.#members = role ? [...others, { project, person, role, isNamed }] : others;
	}

	/** Another Admin names a person, or takes the name away. The first name also names each Maintainer. */
	name({ id: project }: Project, { id: person }: Person, isNamed = true) {
		const isFirst = isNamed && !this.#isAnyoneNamed(project);
		this.#members = this.#members.map((one) => {
			if (one.project !== project) return one;
			if (one.person === person) return { ...one, isNamed };
			return isFirst && one.role === 'maintainer' ? { ...one, isNamed: true } : one;
		});
	}

	roleIn(project: string, person: string | undefined): ProjectRole | undefined {
		return this.#find(project, person)?.role;
	}

	rolesOf({ id }: Person): Me['project_roles'] {
		return this.#members
			.filter(({ person }) => person === id)
			.map(({ project, role }) => ({ project_id: project, role }))
			.sort((one, other) => one.project_id.localeCompare(other.project_id));
	}

	/** The refusal for a person who is no Admin, before the server looks at anything else of the request. */
	refusalFor({ id }: Person, route: Route): 'forbidden' | 'notFound' | undefined {
		const request = route.request();
		const { pathname } = new URL(request.url());
		if (pathname === PROJECTS_PATH && request.method() === 'GET') return undefined;
		const [, project, rest = ''] = OF_PROJECT.exec(pathname) ?? [];
		if (project === undefined) return 'forbidden';
		const lowest = LOWEST_ROLE[`${request.method()} ${rest}`];
		const role = this.roleIn(project, id);
		return lowest && (role === lowest || role === 'maintainer') ? undefined : 'notFound';
	}

	isAsked(route: Route): boolean {
		const { pathname, search } = new URL(route.request().url());
		const isSearch = pathname === PEOPLE_PATH && /[?&](search|without_role_in)=/.test(search);
		return isSearch || OF_PEOPLE.test(pathname);
	}

	handle(route: Route): Promise<void> {
		const request = route.request();
		const { origin, pathname, search, searchParams } = new URL(request.url());
		const method = request.method();
		if (pathname === PEOPLE_PATH) {
			this.searches.push(Object.fromEntries(searchParams));
			return (this.searchAnswer ?? this.sendMatches)(route);
		}
		const isChange = method === 'PATCH';
		if (isChange) {
			expect(request.headers().origin, 'the real server refuses another origin').toBe(origin);
			expect(request.headers()['content-type']).toBe('application/json');
		}
		const body: unknown = isChange ? request.postDataJSON() : null;
		this.asked.push({ method, path: pathname + search, body });
		if (isChange) return (this.changeAnswer ?? this.sendChange)(route);
		expect(method).toBe('GET');
		return (this.listAnswer ?? this.sendList)(route);
	}

	/** The real answers, for a test that holds one back with `held`. */
	readonly sendList: Answer = (route) => {
		const { pathname, searchParams } = new URL(route.request().url());
		const project = OF_PEOPLE.exec(pathname)?.[1] ?? '';
		if (!this.#isProject(project)) return this.#refusals.notFound(route);
		const areNamed = this.#isAnyoneNamed(project);
		const all = this.#members
			.filter((one) => one.project === project)
			.flatMap(({ person, role, isNamed }) =>
				this.#everyone()
					.filter(({ id }) => id === person)
					.map(({ id, name, email }): ProjectPerson => {
						return {
							id,
							name,
							email,
							role,
							is_approver: areNamed ? isNamed : role === 'maintainer'
						};
					})
			)
			// Maintainers first, then the newest person: an ID starts with its time.
			.sort((one, other) => one.role.localeCompare(other.role) || (one.id < other.id ? 1 : -1));
		const page = pageOf(all, searchParams.get('cursor'));
		if (!page) return this.#refusals.invalidRequest(route);
		return this.#send(route, {
			people: page.rows,
			are_approvers_named: areNamed,
			approver_count: all.filter((one) => one.is_approver).length,
			next_cursor: page.next_cursor
		} satisfies ProjectPeoplePage);
	};
	readonly sendChange: Answer = (route) => {
		const request = route.request();
		const [, projectId = '', personId] = OF_PEOPLE.exec(new URL(request.url()).pathname) ?? [];
		const project = this.#projects().find(({ id }) => id === projectId);
		if (!project) return this.#refusals.notFound(route);
		const change = readChange(request.postDataJSON());
		if (!change) return this.#refusals.invalidRequest(route);
		const person = this.#everyone().find(({ id }) => id === personId);
		if (!person) return this.#refusals.unknownPerson(route);
		const role = this.roleIn(project.id, person.id);
		if ('role' in change) {
			this.change(project, person, change.role);
		} else if (change.is_approver) {
			if (!role) return this.#refusals.roleNeeded(route);
			this.name(project, person);
		} else {
			const isByRole = role === 'maintainer' && !this.#isAnyoneNamed(project.id);
			if (isByRole) return this.#refusals.approverByRole(route);
			this.name(project, person, false);
		}
		return route.fulfill({ status: 204 });
	};
	readonly sendMatches: Answer = (route) => {
		const query = new URL(route.request().url()).searchParams;
		const [search, project] = [query.get('search'), query.get('without_role_in')];
		const isReadable =
			(search === null || (search.length >= 1 && search.length <= 100)) &&
			(project === null || UUID.test(project));
		if (!isReadable) return this.#refusals.invalidRequest(route);
		const isMatch = ({ name, email }: Person) =>
			[name, email ?? ''].some((text) => text.toLowerCase().includes(search?.toLowerCase() ?? ''));
		const matches = this.#everyone().filter(
			(one) => isMatch(one) && (project === null || !this.#find(project, one.id))
		);
		const page = pageOf(matches, query.get('cursor'));
		if (!page) return this.#refusals.invalidRequest(route);
		return this.#send(route, { people: page.rows, next_cursor: page.next_cursor });
	};

	#find(project: string, person: string | undefined): Member | undefined {
		return this.#members.find((one) => one.project === project && one.person === person);
	}

	#isAnyoneNamed = (project: string) =>
		this.#members.some((one) => one.project === project && one.isNamed);

	#isProject = (id: string) => this.#projects().some((one) => one.id === id);

	#send(route: Route, json: unknown): Promise<void> {
		return route.fulfill({ json, headers: { 'cache-control': 'no-store' } });
	}
}
