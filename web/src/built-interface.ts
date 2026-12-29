// Opens the built interface with a pretend server, for the browser tests.
import { type Page, type Route, expect, test as base } from '@playwright/test';
import { AuditRecord } from './built-audit-record';
import { Github } from './built-github';
import { Model } from './built-model';
import { ProjectPeople, asMe } from './built-project-people';
import { Projects } from './built-projects';
import type { PeoplePage, Person, SignInSettings } from './lib/api/client';

export { expect };

// NOTE: https, because the browser refuses a cookie with the prefix `__Host-` at an http address.
const ORIGIN = 'https://fixes.test';
const SESSION_COOKIE = { name: '__Host-fixes-session', value: 'the-secret-of-the-session' };

export type Answer = (route: Route) => Promise<void>;

const refusal = (status: number, code: string, message: string): Answer => {
	return (route) => route.fulfill({ status, json: { error: { code, message, details: {} } } });
};

const json = (body: Person | PeoplePage | SignInSettings): Answer => {
	return (route) => route.fulfill({ json: body, headers: { 'cache-control': 'no-store' } });
};

export const answers = {
	ready: (route) => route.fulfill({ json: { status: 'ready' } }),
	databaseDown: refusal(503, 'not_ready', 'The database does not answer.'),
	badGateway: (route) =>
		route.fulfill({ status: 502, contentType: 'text/html', body: '<h1>Bad Gateway</h1>' }),
	proxyPage: (route) => route.fulfill({ contentType: 'text/html', body: '<h1>Sign in</h1>' }),
	otherProgram: (route) => route.fulfill({ json: { id: 'not-a-person', name: 'x', status: 'ok' } }),
	personWithoutName: (route) => {
		const { id, email, is_admin } = people.admin;
		return route.fulfill({ json: { id, email, is_admin, project_roles: [] } });
	},
	personWithoutProjectRoles: (route) => route.fulfill({ json: people.admin }),
	personWithUnknownRole: (route) => {
		const project_roles = [{ project_id: '019b4f2b-0000-7000-8000-000000000001', role: 'owner' }];
		return route.fulfill({ json: { ...people.admin, project_roles } });
	},
	networkError: (route) => route.abort('connectionrefused'),
	silence: () => Promise.resolve(),
	signedOut: refusal(401, 'signed_out', 'Sign in to use Fixes.'),
	notSetUp: refusal(503, 'sign_in_not_set_up', 'Sign-in is not set up in this installation.'),
	forbidden: refusal(403, 'forbidden', 'Your role does not permit this.'),
	notFound: refusal(404, 'not_found', 'This address does not exist.'),
	invalidRequest: refusal(400, 'invalid_request', 'Fixes cannot read this request.'),
	lastAdmin: refusal(409, 'last_admin', 'Fixes needs one Admin who can sign in.'),
	tooManyEntries: refusal(400, 'too_many_entries', 'More than 50,000 entries match.'),
	addressNotPermitted: refusal(400, 'address_not_permitted', 'This address is not permitted.'),
	keyNeeded: refusal(400, 'key_needed', 'This address needs its key.'),
	registrationUnknown: refusal(400, 'registration_unknown', 'Fixes does not know this state.'),
	notConnected: refusal(400, 'not_connected', 'Fixes has no App that it can use.'),
	repositoryTaken: refusal(409, 'repository_taken', 'This repository has a Project already.'),
	unknownPerson: refusal(404, 'not_found', 'This person does not exist.'),
	roleNeeded: refusal(409, 'role_needed', 'This person has no role in the Project.'),
	approverByRole: refusal(409, 'approver_by_role', 'This person approves by the role.')
} satisfies Record<string, Answer>;

/** An answer that waits until the test lets it go. */
export function held(answer: Answer) {
	let release = () => {};
	const released = new Promise<void>((resolve) => (release = resolve));
	const later: Answer = async (route) => {
		await released;
		await answer(route);
	};
	return { answer: later, release: () => release() };
}

export const people = {
	admin: {
		id: '019b4f2a-7c1e-7d3a-9a55-0d1c6f3b8e21',
		name: 'Ada Lovelace',
		email: 'ada@example.com',
		is_admin: true
	},
	withoutRole: {
		id: '019b4f2a-9d40-7b12-8c07-5e2a4b6d9f33',
		name: 'Grace Hopper',
		email: 'grace@example.com',
		is_admin: false
	}
} satisfies Record<string, Person>;

export const signInSettings: SignInSettings = {
	issuer: 'https://accounts.example',
	client_id: 'fixes-of-the-company',
	redirect_url: 'https://fixes.example/sign-in/callback',
	first_admin: 'subject-of-ada'
};

const SESSION_PATHS = ['/api/v1/people/me', '/api/v1/sessions/current'];
const PAGE_SIZE = 25;
/** A cursor has signs that an address must encode, as a real one can have. */
const cursorAfter = (rows: number) => `${rows}+/=`;

/**
 * The server of Fixes as the page sees it: the built files, an answer to /readyz that a test can
 * change, and a session. Each test starts with the session of an Admin.
 */
export class Server {
	answer: Answer = answers.ready;
	asked = 0;
	/** The person of the session; without one, the server refuses as the real one does. */
	person: Person | undefined = people.admin;
	/** How many times the page asked who the person is. */
	sessionAsked = 0;
	/** Takes the place of each answer about the session. */
	sessionAnswer: Answer | undefined;
	/** The return path of each sign-in that the page started. */
	signIns: (string | null)[] = [];
	/** How many times the page asked to end the session, also without success. */
	signOuts = 0;
	/** Everybody who signed in at some time, in the order of the list. */
	everyone: Person[] = [people.admin, people.withoutRole];
	/** The cursor of each question for people that an Admin asked; `null` is the first page. */
	peopleAsked: (string | null)[] = [];
	settingsAsked = 0;
	/** Each role change that an Admin asked for, also without success. */
	roleChanges: { id: string; is_admin: boolean }[] = [];
	/** How many calls got a refusal, because the person does not have the role for it. */
	refused = 0;
	/** Each of these takes the place of the answer to an Admin for one operation. */
	peopleAnswer: Answer | undefined;
	settingsAnswer: Answer | undefined;
	changeAnswer: Answer | undefined;
	/** The audit record, which only an Admin reads. */
	audit = new AuditRecord(answers);
	/** The model settings and the connection test, which only an Admin uses. */
	model = new Model(answers);
	/** The GitHub connection, its registration and its test, which only an Admin uses. */
	github = new Github(answers);
	/** The Projects, of which each person sees the own ones, and an Admin all. */
	projects = new Projects(answers);
	/** The role of each person in a Project, and the Approvers. */
	projectPeople = new ProjectPeople(
		answers,
		() => this.everyone,
		() => this.projects.all
	);
	/** The address at which the browser finds Fixes. */
	readonly #origin: string;

	/** Whether the last call to the API had the cookie of the session, without which nobody is signed in. */
	#hasCookie = false;

	constructor(origin: string) {
		this.#origin = origin;
		this.projects.isVisible = (id) =>
			this.person?.is_admin === true ||
			this.projectPeople.roleIn(id, this.person?.id) !== undefined;
	}

	async handle(route: Route): Promise<void> {
		const request = route.request();
		const { origin, pathname, searchParams } = new URL(request.url());
		expect(origin, 'the page asks only its own server').toBe(this.#origin);
		if (pathname === '/readyz') {
			this.asked += 1;
			return this.answer(route);
		}
		if (pathname === '/sign-in') {
			// The real server sends the browser to the provider, which sends it back with a session.
			this.signIns.push(searchParams.get('return_to'));
			this.person = people.admin;
			// NOTE: a script and not a 303, because Playwright does not show a redirect target to the route.
			const target = JSON.stringify(searchParams.get('return_to') ?? '/');
			const body = `<script>location.replace(${target})</script>`;
			return route.fulfill({ contentType: 'text/html', body });
		}
		if (pathname.startsWith('/api/')) {
			const cookies = (await request.allHeaders()).cookie?.split('; ') ?? [];
			this.#hasCookie = cookies.includes(`${SESSION_COOKIE.name}=${SESSION_COOKIE.value}`);
			return SESSION_PATHS.includes(pathname) ? this.#session(route) : this.#access(route);
		}
		const isFile = pathname.startsWith('/_app/') || pathname === '/theme.js';
		return route.fulfill({ path: `build${isFile ? pathname : '/index.html'}` });
	}

	#session(route: Route): Promise<void> {
		const request = route.request();
		const { pathname } = new URL(request.url());
		if (pathname === '/api/v1/people/me') this.sessionAsked += 1;
		const isSignOut = pathname === '/api/v1/sessions/current' && request.method() === 'DELETE';
		if (isSignOut) this.signOuts += 1;
		if (this.sessionAnswer) return this.sessionAnswer(route);
		if (!this.person || !this.#hasCookie) return answers.signedOut(route);
		if (pathname === '/api/v1/people/me' && request.method() === 'GET') {
			const me = asMe(this.person, this.projectPeople.rolesOf(this.person));
			return route.fulfill({ json: me, headers: { 'cache-control': 'no-store' } });
		}
		expect(`${request.method()} ${pathname}`).toBe('DELETE /api/v1/sessions/current');
		expect(request.headers().origin, 'the real server refuses another origin').toBe(this.#origin);
		this.person = undefined;
		return route.fulfill({ status: 204 });
	}

	/** The operations that need a role, with the checks of the real server in the same order. */
	#access(route: Route): Promise<void> {
		const request = route.request();
		const { pathname, searchParams } = new URL(request.url());
		const id = /^\/api\/v1\/people\/([^/]+)$/.exec(pathname)?.[1];
		const operation = `${request.method()} ${id ? '/api/v1/people/:id' : pathname}`;
		const isChange = operation === 'PATCH /api/v1/people/:id';
		if (isChange) {
			expect(request.headers().origin, 'the real server refuses another origin').toBe(this.#origin);
		}
		if (!this.person || !this.#hasCookie) return answers.signedOut(route);
		// Also for an address that does not exist, so that `refused` counts each call without the role.
		const refused = this.person.is_admin
			? undefined
			: this.projectPeople.refusalFor(this.person, route);
		if (refused) {
			this.refused += 1;
			return answers[refused](route);
		}
		if (this.audit.isAsked(route)) return this.audit.handle(route);
		if (this.model.isAsked(route)) return this.model.handle(route, this.person.name);
		if (this.github.isAsked(route)) return this.github.handle(route, this.person.name);
		if (this.projects.isAsked(route)) return this.projects.handle(route);
		if (this.projectPeople.isAsked(route)) return this.projectPeople.handle(route);
		const reads = ['GET /api/v1/people', 'GET /api/v1/sign-in-settings'];
		if (!isChange && !reads.includes(operation)) return answers.notFound(route);
		if (isChange && id) return this.#changeRole(route, id);
		if (pathname === '/api/v1/sign-in-settings') {
			this.settingsAsked += 1;
			return (this.settingsAnswer ?? json(signInSettings))(route);
		}
		const cursor = searchParams.get('cursor');
		this.peopleAsked.push(cursor);
		if (this.peopleAnswer) return this.peopleAnswer(route);
		const pages = Math.ceil(this.everyone.length / PAGE_SIZE);
		const starts = Array.from({ length: pages }, (_, page) => page * PAGE_SIZE);
		const start = starts.find((rows) => cursor === (rows ? cursorAfter(rows) : null));
		if (start === undefined) return answers.invalidRequest(route);
		const end = start + PAGE_SIZE;
		const page: PeoplePage = {
			people: this.everyone.slice(start, end),
			next_cursor: end < this.everyone.length ? cursorAfter(end) : null
		};
		return json(page)(route);
	}

	#changeRole(route: Route, id: string): Promise<void> {
		const body: unknown = route.request().postDataJSON();
		expect(route.request().headers()['content-type']).toBe('application/json');
		expect(body, 'the real server refuses each other body').toEqual({
			is_admin: expect.any(Boolean)
		});
		const { is_admin } = body as { is_admin: boolean };
		this.roleChanges.push({ id, is_admin });
		if (this.changeAnswer) return this.changeAnswer(route);
		const person = this.everyone.find((one) => one.id === id);
		if (!person) return answers.notFound(route);
		const others = this.everyone.filter((one) => one.id !== id);
		if (!is_admin && !others.some((one) => one.is_admin)) return answers.lastAdmin(route);
		const changed = { ...person, is_admin };
		this.everyone = this.everyone.map((one) => (one.id === id ? changed : one));
		if (this.person?.id === id) this.person = changed;
		return json(changed)(route);
	}
}

/** Opens the built interface, and fails when the page reports an error or the policy refuses something. */
export const test = base.extend<{ server: Server }>({
	baseURL: ORIGIN,
	server: [
		async ({ page, context, baseURL }, use) => {
			// A test can put Fixes at another address with `test.use({ baseURL })`.
			const home = baseURL ?? ORIGIN;
			const server = new Server(home);
			const attributes = { secure: true, httpOnly: true, sameSite: 'Strict' } as const;
			await context.addCookies([{ ...SESSION_COOKIE, url: home, ...attributes }]);
			const problems = collectProblems(page, home);
			await page.route('**/*', (route) => server.handle(route));
			await use(server);
			expect(problems).toEqual([]);
			// A request that comes at the end of a test would fail another test, because the page closes.
			await page.unrouteAll({ behavior: 'ignoreErrors' });
		},
		{ auto: true }
	]
});

function collectProblems(page: Page, home: string): string[] {
	const problems: string[] = [];
	page.on('pageerror', (error) => problems.push(String(error)));
	page.on('console', (message) => {
		// The browser itself reports each failed answer of these paths, which some tests ask for.
		const { origin, pathname } = new URL(message.location().url || home);
		const isExpected =
			origin === home && (pathname === '/readyz' || pathname.startsWith('/api/v1/'));
		if (['error', 'warning'].includes(message.type()) && !isExpected) problems.push(message.text());
	});
	return problems;
}
