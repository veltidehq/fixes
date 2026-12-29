// Answers of a pretend server for the Projects, for the browser tests.
import { type Route, expect } from '@playwright/test';
import type { Question } from './built-model';
import type {
	Project,
	ProjectConnection,
	ProjectLimits,
	ProjectPage,
	ProjectResult
} from './lib/api/projects';

type Answer = (route: Route) => Promise<void>;
export type { Project, ProjectLimits };
export type Failure = Pick<ProjectConnection, 'reason' | 'status'>;

export const PROJECTS_PATH = '/api/v1/projects';
export const projectPath = (id: string) => `${PROJECTS_PATH}/${id}`;
const OF_ONE = /^\/api\/v1\/projects\/([^/]+)(\/limits|\/tests)?$/;
const PAGE_SIZE = 25;
const NAME = /^[\w.-]+\/[\w.-]+$/;
const PASS: Failure = { reason: null, status: null };
/** A cursor has signs that an address must encode, as a real one can have. */
const cursorAfter = (rows: number) => `${String(rows)}+/=`;
const idOf = (number: number) => `019b7000-0000-7000-8000-${String(number).padStart(12, '0')}`;

/** A Project whose last test was at 09:12 in London. The GitHub ID is what the fake finds it by. */
export function projectOf(number: number, name: string, repository: string): Project {
	return {
		id: idOf(number),
		name,
		repository,
		repository_url: `https://github.com/${repository}`,
		connection: { tested_at: '2026-12-24T09:12:00.000000Z', ...PASS },
		limits: null
	};
}

export const billing = projectOf(1, 'Billing', 'acme/billing');
export const website = projectOf(2, 'Website', 'acme/website');
/** As many as fill two pages and a part of a third one, in the order of the list. */
export const manyProjects = Array.from({ length: 55 }, (_, index) => {
	const number = String(index + 1).padStart(2, '0');
	return projectOf(index + 100, `Service ${number}`, `acme/service-${number}`);
});

/** A whole number in the range. */
const isIn = (value: unknown, least: number, most: number): value is number =>
	Number.isInteger(value) && Number(value) >= least && Number(value) <= most;

/** The Project operations of the real server for a person who may use them. It never calls GitHub. */
export class Projects {
	/** Each Project, in the order of the list. */
	all: Project[] = [];
	/** Each call, in its order, also one that was refused. The path has the query. */
	asked: Question[] = [];
	/** Each of these takes the place of the answer for one operation. */
	listAnswer: Answer | undefined;
	addAnswer: Answer | undefined;
	readAnswer: Answer | undefined;
	limitsAnswer: Answer | undefined;
	testAnswer: Answer | undefined;
	/** What GitHub does in each lookup. */
	lookup: Failure = PASS;
	/** The name that the repository has at GitHub, when it is another one now. */
	renamed: string | undefined;
	/** The time of each test and of each add. */
	now = '2026-12-24T10:30:00.000000Z';
	/** Says which Projects the person of the session sees in the list. */
	isVisible: (id: string) => boolean = () => true;
	readonly #refusals: Record<'invalidRequest' | 'notFound' | 'repositoryTaken', Answer>;

	constructor(refusals: Record<'invalidRequest' | 'notFound' | 'repositoryTaken', Answer>) {
		this.#refusals = refusals;
	}

	/** The real answers, for a test that holds one back with `held`. */
	readonly sendPage: Answer = (route) => {
		const cursor = new URL(route.request().url()).searchParams.get('cursor');
		const visible = this.all.filter(({ id }) => this.isVisible(id));
		const pages = Math.max(1, Math.ceil(visible.length / PAGE_SIZE));
		const starts = Array.from({ length: pages }, (_, page) => page * PAGE_SIZE);
		const start = starts.find((rows) => cursor === (rows ? cursorAfter(rows) : null));
		if (start === undefined) return this.#refusals.invalidRequest(route);
		const end = start + PAGE_SIZE;
		const page: ProjectPage = {
			projects: visible.slice(start, end),
			next_cursor: end < visible.length ? cursorAfter(end) : null
		};
		return this.#send(route, page);
	};
	readonly sendAdd: Answer = (route) => {
		const body = route.request().postDataJSON() as Record<string, unknown>;
		const [name, repository] = [body.name, body.repository].map((value) =>
			typeof value === 'string' ? value.trim() : ''
		);
		const isReadable = name && name.length <= 100 && NAME.test(repository ?? '');
		if (!repository || !isReadable) return this.#refusals.invalidRequest(route);
		if (this.lookup.reason !== null) {
			return this.#send(route, { project: null, ...this.lookup } satisfies ProjectResult);
		}
		const isTaken = this.all.some((one) => one.repository === repository.toLowerCase());
		if (isTaken) return this.#refusals.repositoryTaken(route);
		const added = projectOf(this.all.length + 1, name, repository.toLowerCase());
		added.connection.tested_at = this.now;
		this.all = [...this.all, added].sort((one, other) => one.name.localeCompare(other.name));
		return this.#send(route, { project: added, ...PASS } satisfies ProjectResult);
	};
	readonly sendProject: Answer = (route) => this.#change(route, {});
	readonly sendTest: Answer = (route) => {
		const connection = { tested_at: this.now, ...this.lookup };
		const repository = this.lookup.reason === null ? this.renamed : undefined;
		const name = repository && {
			repository,
			repository_url: `https://github.com/${repository}`
		};
		return this.#change(route, { connection, ...name });
	};
	readonly sendLimits: Answer = (route) => {
		const body = route.request().postDataJSON() as ProjectLimits;
		const { runs_at_one_time: runs, run_time_seconds: time } = body;
		const isReadable =
			Object.keys(body).length === 2 &&
			isIn(runs, 1, 100) &&
			isIn(time, 60, 86_400) &&
			time % 60 === 0;
		if (!isReadable) return this.#refusals.invalidRequest(route);
		return this.#change(route, { limits: body });
	};

	/** Says whether the address is one of the five operations. */
	isAsked(route: Route): boolean {
		const { pathname } = new URL(route.request().url());
		return pathname === PROJECTS_PATH || OF_ONE.test(pathname);
	}

	handle(route: Route): Promise<void> {
		const request = route.request();
		const { origin, pathname, search } = new URL(request.url());
		const method = request.method();
		if (method !== 'GET') {
			expect(request.headers().origin, 'the real server refuses another origin').toBe(origin);
		}
		const hasBody = request.postData() !== null;
		if (hasBody) expect(request.headers()['content-type']).toBe('application/json');
		const body: unknown = hasBody ? request.postDataJSON() : null;
		this.asked.push({ method, path: pathname + search, body });
		if (pathname === PROJECTS_PATH) {
			if (method === 'GET') return (this.listAnswer ?? this.sendPage)(route);
			return (this.addAnswer ?? this.sendAdd)(route);
		}
		const last = OF_ONE.exec(pathname)?.[2];
		if (last === '/limits') return (this.limitsAnswer ?? this.sendLimits)(route);
		if (last === '/tests') return (this.testAnswer ?? this.sendTest)(route);
		return (this.readAnswer ?? this.sendProject)(route);
	}

	/** Changes the Project of the address and sends it. */
	#change(route: Route, part: Partial<Project>): Promise<void> {
		const id = OF_ONE.exec(new URL(route.request().url()).pathname)?.[1];
		const found = this.all.find((one) => one.id === id);
		if (!found) return this.#refusals.notFound(route);
		const changed = { ...found, ...part };
		this.all = this.all.map((one) => (one === found ? changed : one));
		return this.#send(route, changed);
	}

	#send(route: Route, json: unknown): Promise<void> {
		return route.fulfill({ json, headers: { 'cache-control': 'no-store' } });
	}
}
