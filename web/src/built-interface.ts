import { type Page, type Route, expect, test as base } from '@playwright/test';
import type { Person } from './lib/api/client';

export { expect };

const ORIGIN = 'http://fixes.test';

export type Answer = (route: Route) => Promise<void>;

const refusal = (status: number, code: string, message: string): Answer => {
	return (route) => route.fulfill({ status, json: { error: { code, message, details: {} } } });
};

export const answers = {
	ready: (route) => route.fulfill({ json: { status: 'ready' } }),
	databaseDown: refusal(503, 'not_ready', 'The database does not answer.'),
	badGateway: (route) =>
		route.fulfill({ status: 502, contentType: 'text/html', body: '<h1>Bad Gateway</h1>' }),
	proxyPage: (route) => route.fulfill({ contentType: 'text/html', body: '<h1>Sign in</h1>' }),
	otherProgram: (route) => route.fulfill({ json: { id: 'not-a-person', name: 'x', status: 'ok' } }),
	networkError: (route) => route.abort('connectionrefused'),
	silence: () => Promise.resolve(),
	signedOut: refusal(401, 'signed_out', 'Sign in to use Fixes.'),
	notSetUp: refusal(503, 'sign_in_not_set_up', 'Sign-in is not set up in this installation.')
} satisfies Record<string, Answer>;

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

const SESSION_PATHS = ['/api/v1/people/me', '/api/v1/sessions/current'];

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

	async handle(route: Route): Promise<void> {
		const request = route.request();
		const { origin, pathname, searchParams } = new URL(request.url());
		expect(origin, 'the page asks only its own server').toBe(ORIGIN);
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
		if (SESSION_PATHS.includes(pathname)) return this.#session(route);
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
		if (!this.person) return answers.signedOut(route);
		if (pathname === '/api/v1/people/me' && request.method() === 'GET') {
			return route.fulfill({ json: this.person, headers: { 'cache-control': 'no-store' } });
		}
		expect(`${request.method()} ${pathname}`).toBe('DELETE /api/v1/sessions/current');
		expect(request.headers().origin, 'the real server refuses another origin').toBe(ORIGIN);
		this.person = undefined;
		return route.fulfill({ status: 204 });
	}
}

/** Opens the built interface, and fails when the page reports an error or the policy refuses something. */
export const test = base.extend<{ server: Server }>({
	baseURL: ORIGIN,
	server: [
		async ({ page }, use) => {
			const server = new Server();
			const problems = collectProblems(page);
			await page.route('**/*', (route) => server.handle(route));
			await use(server);
			expect(problems).toEqual([]);
		},
		{ auto: true }
	]
});

function collectProblems(page: Page): string[] {
	const problems: string[] = [];
	page.on('pageerror', (error) => problems.push(String(error)));
	page.on('console', (message) => {
		// The browser itself reports each failed answer of these paths, which some tests ask for.
		const { origin, pathname } = new URL(message.location().url || ORIGIN);
		const isExpected =
			origin === ORIGIN && (pathname === '/readyz' || SESSION_PATHS.includes(pathname));
		if (['error', 'warning'].includes(message.type()) && !isExpected) problems.push(message.text());
	});
	return problems;
}
