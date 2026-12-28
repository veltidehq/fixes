// Answers of a pretend server for the GitHub connection and its test, for the browser tests.
import { type Route, expect } from '@playwright/test';
import type { Question } from './built-model';

type Answer = (route: Route) => Promise<void>;

// NOTE: local types until the contract has these operations. Build replaces them with the generated ones.
type Failure =
	| 'no_answer_in_time'
	| 'certificate_or_tls'
	| 'no_connection'
	| 'redirect'
	| 'key_refused'
	| 'not_found'
	| 'too_many_requests'
	| 'request_refused'
	| 'github_failed'
	| 'answer_not_readable'
	| 'permissions_missing';
export type AppReason = Failure | 'not_saved';
export type TestReason = Failure | 'token_too_wide';
export type Reason = AppReason | TestReason;
export type Connection = {
	address: string;
	app_name: string;
	app_url: string;
	owner: string;
	connected_at: string;
	connected_by: string;
	is_key_usable: boolean;
};
export type RegistrationStart = { address: string; organization?: string };
export type AppReturn = { code: string; state: string };
export type GithubTest = {
	reason: TestReason | null;
	status: number | null;
	repositories: string[];
	repository_count: number;
	suspended_accounts: string[];
};
/** A test can add a field that the real server never sends. */
type SentTest = GithubTest & { [other: string]: unknown };

export const SETTINGS_PATH = '/api/v1/github-settings';
export const REGISTRATIONS_PATH = '/api/v1/github-registrations';
export const APPS_PATH = '/api/v1/github-apps';
export const TESTS_PATH = '/api/v1/github-tests';
export const formPath = (id: string) => `${REGISTRATIONS_PATH}/${id}/form`;
const FORM = /^\/api\/v1\/github-registrations\/([^/]+)\/form$/;
const OPERATIONS = [
	`GET ${SETTINGS_PATH}`,
	`POST ${REGISTRATIONS_PATH}`,
	`POST ${APPS_PATH}`,
	`POST ${TESTS_PATH}`
];
const THIS_MACHINE = ['localhost', '127.0.0.1', '[::1]'];
/** With these reasons, GitHub already took the code, and it gives the App only one time. */
const AFTER_THE_CODE: (AppReason | null)[] = [
	null,
	'answer_not_readable',
	'permissions_missing',
	'not_saved'
];

/** The texts of a body with only known fields, or nothing when the real server refuses it. */
function texts(body: unknown, known: string[]): Record<string, string> | undefined {
	if (typeof body !== 'object' || body === null) return undefined;
	const read: Record<string, string> = {};
	for (const [name, value] of Object.entries(body)) {
		if (!known.includes(name) || typeof value !== 'string' || value.trim() === '') return undefined;
		read[name] = value.trim();
	}
	return read;
}

/** The root of a GitHub server: `https`, or `http` only for this machine. */
function isPermitted(address: string): boolean {
	if (!URL.canParse(address) || /[?#]/.test(address)) return false;
	const { protocol, hostname, username, password, pathname } = new URL(address);
	const isProtected =
		protocol === 'https:' || (protocol === 'http:' && THIS_MACHINE.includes(hostname));
	const isOfGithub = /\.(github|ghe)\.com$/.test(hostname);
	return isProtected && !isOfGithub && username === '' && password === '' && pathname === '/';
}

/** The GitHub operations of the real server for an Admin. It never calls GitHub. */
export class Github {
	/** What Fixes has saved. The private key is in no answer, so the fake does not have it. */
	connection: Connection | null = null;
	/** The registrations that wait for GitHub, each with its `state`. A connection ends one. */
	registrations = new Map<string, RegistrationStart & { id: string }>();
	/** Each call, in its order, also one that was refused. */
	asked: Question[] = [];
	/** Each of these takes the place of the answer for one operation. */
	settingsAnswer: Answer | undefined;
	registrationAnswer: Answer | undefined;
	formAnswer: Answer | undefined;
	appAnswer: Answer | undefined;
	testAnswer: Answer | undefined;
	/** What GitHub does with each code that the fake does not refuse. */
	appResult: { reason: AppReason | null; status: number | null } = { reason: null, status: null };
	/** What GitHub does in each test that the fake does not refuse. */
	testResult: SentTest = {
		reason: null,
		status: null,
		repositories: ['acme/billing', 'acme/website'],
		repository_count: 2,
		suspended_accounts: []
	};
	/** The time of each connection. */
	now = '2026-12-24T10:30:00.000000Z';
	readonly #usedCodes = new Set<string>();
	#person = '';
	readonly #refusals: {
		invalidRequest: Answer;
		addressNotPermitted: Answer;
		registrationUnknown: Answer;
		notConnected: Answer;
		notFound: Answer;
	};

	constructor(refusals: {
		invalidRequest: Answer;
		addressNotPermitted: Answer;
		registrationUnknown: Answer;
		notConnected: Answer;
		notFound: Answer;
	}) {
		this.#refusals = refusals;
	}

	/** The real answers, for a test that holds one back with `held`. */
	readonly sendSettings: Answer = (route) => this.#send(route, { connection: this.connection });
	readonly register: Answer = (route) => {
		const read = texts(route.request().postDataJSON(), ['address', 'organization']);
		if (!read?.address) return this.#refusals.invalidRequest(route);
		if (!/^[\w-]*$/.test(read.organization ?? '')) return this.#refusals.invalidRequest(route);
		const address = read.address.replace(/[/\s]+$/, '');
		if (!isPermitted(address)) return this.#refusals.addressNotPermitted(route);
		const number = String(this.registrations.size + 1);
		const id = `019b6000-0000-7000-8000-00000000000${number}`;
		const { organization } = read;
		this.registrations.set(`state-of-the-server_${number}`, { id, address, organization });
		return this.#send(route, { id }, 201);
	};
	readonly sendForm: Answer = (route) => {
		const id = FORM.exec(new URL(route.request().url()).pathname)?.[1];
		const registration = [...this.registrations.values()].find((one) => one.id === id);
		if (!registration) return this.#refusals.notFound(route);
		const title = `Continue to ${new URL(registration.address).host}`;
		return route.fulfill({
			contentType: 'text/html; charset=utf-8',
			headers: { 'cache-control': 'no-store' },
			body: `<!doctype html><html lang="en"><title>${title}</title><h1>${title}</h1></html>`
		});
	};
	readonly takeApp: Answer = (route) => {
		const { code, state } = texts(route.request().postDataJSON(), ['code', 'state']) ?? {};
		if (!code || !state || !/^[\w-]{1,200}$/.test(code)) {
			return this.#refusals.invalidRequest(route);
		}
		const registration = this.registrations.get(state);
		if (!registration) return this.#refusals.registrationUnknown(route);
		const isUsed = this.#usedCodes.has(code);
		const result = isUsed ? { reason: 'not_found', status: 404 } : this.appResult;
		if (AFTER_THE_CODE.includes(this.appResult.reason)) this.#usedCodes.add(code);
		if (result.reason === null) {
			const { address, organization = 'ada-l' } = registration;
			this.connection = {
				address,
				app_name: `Fixes ${organization}`,
				app_url: `${address}/apps/fixes-${organization}`,
				owner: organization,
				connected_at: this.now,
				connected_by: this.#person,
				is_key_usable: true
			};
			this.registrations.delete(state);
		}
		return this.#send(route, { connection: this.connection, ...result });
	};
	readonly sendTest: Answer = (route) =>
		this.connection?.is_key_usable
			? this.#send(route, this.testResult)
			: this.#refusals.notConnected(route);

	/** Says whether the request is one of the five operations. */
	isAsked(route: Route): boolean {
		const { pathname } = new URL(route.request().url());
		const method = route.request().method();
		return (
			OPERATIONS.includes(`${method} ${pathname}`) || (method === 'GET' && FORM.test(pathname))
		);
	}

	/** `person` is the name of the Admin who asks, which a connection keeps. */
	handle(route: Route, person: string): Promise<void> {
		const request = route.request();
		const { origin, pathname } = new URL(request.url());
		const method = request.method();
		this.#person = person;
		if (method === 'GET') {
			this.asked.push({ method, path: pathname, body: null });
			if (pathname === SETTINGS_PATH) return (this.settingsAnswer ?? this.sendSettings)(route);
			const isWholeTab = request.isNavigationRequest() && request.frame().parentFrame() === null;
			expect(isWholeTab, 'the page opens the form in the whole tab, without fetch').toBe(true);
			return (this.formAnswer ?? this.sendForm)(route);
		}
		expect(request.headers().origin, 'the real server refuses another origin').toBe(origin);
		if (pathname === TESTS_PATH) {
			this.asked.push({ method, path: pathname, body: request.postData() });
			return (this.testAnswer ?? this.sendTest)(route);
		}
		expect(request.headers()['content-type']).toBe('application/json');
		this.asked.push({ method, path: pathname, body: request.postDataJSON() });
		if (pathname === APPS_PATH) return (this.appAnswer ?? this.takeApp)(route);
		return (this.registrationAnswer ?? this.register)(route);
	}

	#send(route: Route, json: Record<string, unknown>, status = 200): Promise<void> {
		return route.fulfill({ status, json, headers: { 'cache-control': 'no-store' } });
	}
}
