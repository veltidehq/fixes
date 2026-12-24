import createClient from 'openapi-fetch';
import type { components, paths } from './generated/schema.js';

export type Person = components['schemas']['Person'];
export type PeoplePage = components['schemas']['PeoplePage'];
export type SignInSettings = components['schemas']['SignInSettings'];

const ANSWER_LIMIT_MS = 5000;

const client = createClient<paths>({ cache: 'no-store' });

/** The data, or the code of a refusal. An answer that is late, or that is not from Fixes, is `undefined`. */
export type Answer<T> = { data: T } | { refusal: string } | undefined;

type RawAnswer = { data?: unknown; error?: components['schemas']['Error'] };

async function ask<T>(
	question: (signal: AbortSignal) => Promise<RawAnswer>,
	isFromFixes: (data: unknown) => data is T
): Promise<Answer<T>> {
	try {
		const { data, error } = await question(AbortSignal.timeout(ANSWER_LIMIT_MS));
		if (isFromFixes(data)) return { data };
		const refusal = error?.error?.code;
		if (typeof refusal === 'string') return { refusal };
	} catch {
		// No answer in time, or a page of a proxy in place of JSON.
	}
	return undefined;
}

const isObject = (data: unknown): data is Record<string, unknown> =>
	typeof data === 'object' && data !== null;
const isTextOrNull = (data: unknown) => data === null || typeof data === 'string';

const isPerson = (data: unknown): data is Person =>
	isObject(data) &&
	typeof data.id === 'string' &&
	typeof data.name === 'string' &&
	isTextOrNull(data.email) &&
	typeof data.is_admin === 'boolean';

const isPeoplePage = (data: unknown): data is PeoplePage =>
	isObject(data) &&
	Array.isArray(data.people) &&
	data.people.every(isPerson) &&
	isTextOrNull(data.next_cursor);

const isSignInSettings = (data: unknown): data is SignInSettings =>
	isObject(data) &&
	[data.issuer, data.client_id, data.redirect_url, data.first_admin].every(
		(value) => typeof value === 'string'
	);

export function askWhoIAm(): Promise<Answer<Person>> {
	return ask((signal) => client.GET('/api/v1/people/me', { signal }), isPerson);
}

/** Without a cursor, the answer is the first page. */
export function listPeople(cursor: string | null): Promise<Answer<PeoplePage>> {
	const query = cursor === null ? {} : { cursor };
	return ask((signal) => client.GET('/api/v1/people', { params: { query }, signal }), isPeoplePage);
}

export function changeRole(id: string, is_admin: boolean): Promise<Answer<Person>> {
	const params = { path: { person_id: id } };
	const body = { is_admin };
	return ask(
		(signal) => client.PATCH('/api/v1/people/{person_id}', { params, body, signal }),
		isPerson
	);
}

export function getSignInSettings(): Promise<Answer<SignInSettings>> {
	return ask((signal) => client.GET('/api/v1/sign-in-settings', { signal }), isSignInSettings);
}

/** Says whether the session is over, also when it already was. */
export async function signOut(): Promise<boolean> {
	try {
		const signal = AbortSignal.timeout(ANSWER_LIMIT_MS);
		const { response, error } = await client.DELETE('/api/v1/sessions/current', { signal });
		return response.status === 204 || error?.error?.code === 'signed_out';
	} catch {
		return false;
	}
}
