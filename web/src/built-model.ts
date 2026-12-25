// Answers of a pretend server for the model settings and the connection test, for the browser tests.
import { type Route, expect } from '@playwright/test';

type Answer = (route: Route) => Promise<void>;

// NOTE: local types, because the contract has no model operations yet. Build replaces them with the generated ones.
export type Connection = {
	address: string;
	model: string;
	key_saved_at: string;
	key_saved_by: string;
};
export type ModelChange = { address: string; model: string; key?: string };
/** A `reason` of `null` is a pass. A test can add a field that the real server never sends. */
export type ModelTest = { reason: string | null; status: number | null; [other: string]: unknown };
/** One call of an operation, as the page sent it. A GET has the body `null`. */
export type Question = { method: string; path: string; body: unknown };

export const SETTINGS_PATH = '/api/v1/model-settings';
export const TESTS_PATH = '/api/v1/model-tests';
const OPERATIONS = [`GET ${SETTINGS_PATH}`, `PUT ${SETTINGS_PATH}`, `POST ${TESTS_PATH}`];
/** The most signs that the real server reads in each field. */
const LIMITS: Record<string, number> = { address: 2000, model: 2000, key: 8000 };
/** The key goes into a header, which can have only these signs. */
const HEADER_TEXT = /^[\x20-\x7e]+$/;
const THIS_MACHINE = ['localhost', '127.0.0.1', '[::1]'];

/** The values as the real server keeps them, or nothing when it cannot read the body. */
function read(body: unknown): ModelChange | undefined {
	if (typeof body !== 'object' || body === null) return undefined;
	const texts = new Map<string, string>();
	for (const [name, value] of Object.entries(body)) {
		const limit = LIMITS[name];
		if (limit === undefined || typeof value !== 'string') return undefined;
		const text = value.trim();
		if (text === '' || text.length > limit) return undefined;
		texts.set(name, text);
	}
	const [address, model, key] = ['address', 'model', 'key'].map((name) => texts.get(name));
	if (address === undefined || model === undefined) return undefined;
	if (key !== undefined && !HEADER_TEXT.test(key)) return undefined;
	return { address: address.replace(/\/$/, ''), model, ...(key === undefined ? {} : { key }) };
}

/** `https`, or `http` only for this machine, without a user, a query or a fragment. */
function isPermitted(address: string): boolean {
	if (!URL.canParse(address) || /[?#]/.test(address)) return false;
	const { protocol, hostname, username, password } = new URL(address);
	const isProtected =
		protocol === 'https:' || (protocol === 'http:' && THIS_MACHINE.includes(hostname));
	return isProtected && username === '' && password === '';
}

/** The model operations of the real server for an Admin. It never calls a model endpoint. */
export class Model {
	/** What Fixes has saved. The key itself is in no answer, so the fake does not keep it. */
	connection: Connection | null = null;
	/** Each call, in its order, also one that was refused. */
	asked: Question[] = [];
	/** Each of these takes the place of the answer for one operation. */
	settingsAnswer: Answer | undefined;
	saveAnswer: Answer | undefined;
	testAnswer: Answer | undefined;
	/** What the endpoint did in each test that the fake does not refuse. */
	testResult: ModelTest = { reason: null, status: null };
	/** The time of each save with a key. */
	now = '2026-12-24T10:30:00.000000Z';
	readonly #refusals: { invalidRequest: Answer; addressNotPermitted: Answer; keyNeeded: Answer };

	constructor(refusals: {
		invalidRequest: Answer;
		addressNotPermitted: Answer;
		keyNeeded: Answer;
	}) {
		this.#refusals = refusals;
	}

	/** The real answers, for a test that holds one back with `held`. */
	readonly sendSettings: Answer = (route) =>
		route.fulfill({
			json: { connection: this.connection },
			headers: { 'cache-control': 'no-store' }
		});
	readonly sendTest: Answer = (route) => route.fulfill({ json: this.testResult });

	/** Says whether the request is one of the three operations. */
	isAsked(route: Route): boolean {
		const { pathname } = new URL(route.request().url());
		return OPERATIONS.includes(`${route.request().method()} ${pathname}`);
	}

	/** `person` is the name of the Admin who asks, which a save with a key keeps. */
	handle(route: Route, person: string): Promise<void> {
		const request = route.request();
		const { origin, pathname } = new URL(request.url());
		const method = request.method();
		if (method === 'GET') {
			this.asked.push({ method, path: pathname, body: null });
			return (this.settingsAnswer ?? this.sendSettings)(route);
		}
		expect(request.headers().origin, 'the real server refuses another origin').toBe(origin);
		expect(request.headers()['content-type']).toBe('application/json');
		const body: unknown = request.postDataJSON();
		this.asked.push({ method, path: pathname, body });
		if (method === 'PUT') return (this.saveAnswer ?? this.#save(body, person))(route);
		return (this.testAnswer ?? this.#decide(body, () => this.sendTest))(route);
	}

	/** The checks of the real server in its order, then the step. */
	#decide(body: unknown, step: (change: ModelChange) => Answer): Answer {
		const change = read(body);
		if (!change) return this.#refusals.invalidRequest;
		if (!isPermitted(change.address)) return this.#refusals.addressNotPermitted;
		// SEC-8: a saved key is only for the complete address with which it was saved.
		const hasSavedKey = this.connection?.address === change.address;
		if (change.key === undefined && !hasSavedKey) return this.#refusals.keyNeeded;
		return step(change);
	}

	/** Without a new key, the saved key keeps its time and its person. */
	#save(body: unknown, person: string): Answer {
		return this.#decide(body, ({ address, model, key }) => {
			const kept = key === undefined ? this.connection : null;
			this.connection = {
				address,
				model,
				key_saved_at: kept?.key_saved_at ?? this.now,
				key_saved_by: kept?.key_saved_by ?? person
			};
			return this.sendSettings;
		});
	}
}
