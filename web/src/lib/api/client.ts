// Calls of the server API, with the types of its contract.
import createClient from 'openapi-fetch';
import type { components, paths } from './generated/schema.js';

export type Person = components['schemas']['Person'];
export type PeoplePage = components['schemas']['PeoplePage'];
export type SignInSettings = components['schemas']['SignInSettings'];
export type AuditAction = components['schemas']['AuditAction'];
export type AuditEntry = components['schemas']['AuditEntry'];
export type AuditPage = components['schemas']['AuditPage'];
export type Party = components['schemas']['Party'];
/** The filter of the audit record, as the server reads it. */
export type AuditQuestion = NonNullable<
	paths['/api/v1/audit-entries/export']['get']['parameters']['query']
>;

const ANSWER_LIMIT_MS = 5000;
/** A file can have 50,000 entries. */
const FILE_LIMIT_MS = 15_000;
/** `satisfies` makes a new action of the contract an error until it is here. */
export const auditActions = Object.keys({
	first_admin_named: true,
	role_given: true,
	role_taken: true
} satisfies Record<AuditAction, true>) as AuditAction[];

const client = createClient<paths>({ cache: 'no-store' });

/** The data, or the code of a refusal. An answer that is late, or that is not from Fixes, is `undefined`. */
export type Answer<T> = { data: T } | { refusal: string } | undefined;

type RawAnswer = { data?: unknown; error?: components['schemas']['Error'] };

async function ask<T>(
	question: (signal: AbortSignal) => Promise<RawAnswer>,
	isFromFixes: (data: unknown) => data is T,
	limit = ANSWER_LIMIT_MS
): Promise<Answer<T>> {
	try {
		const { data, error } = await question(AbortSignal.timeout(limit));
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

const isParty = (data: unknown): data is Party =>
	isObject(data) &&
	typeof data.id === 'string' &&
	typeof data.name === 'string' &&
	isTextOrNull(data.email);

const isAuditEntry = (data: unknown): data is AuditEntry =>
	isObject(data) &&
	typeof data.id === 'string' &&
	typeof data.created_at === 'string' &&
	!Number.isNaN(Date.parse(data.created_at)) &&
	auditActions.some((action) => action === data.action) &&
	isParty(data.person) &&
	isParty(data.subject);

const isAuditPage = (data: unknown): data is AuditPage =>
	isObject(data) &&
	Array.isArray(data.audit_entries) &&
	data.audit_entries.every(isAuditEntry) &&
	Array.isArray(data.people) &&
	data.people.every(isParty) &&
	isTextOrNull(data.next_cursor);

/** A page of a proxy is a blob too, but of another type. */
const isCsv = (data: unknown): data is Blob =>
	data instanceof Blob && data.type.startsWith('text/csv');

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

/** The server reads the actions with commas between them. */
const querySerializer = { array: { style: 'form', explode: false } } as const;

/** Without a cursor, the answer is the first page. */
export function listAuditEntries(
	filter: AuditQuestion,
	cursor: string | null
): Promise<Answer<AuditPage>> {
	const query = cursor === null ? filter : { ...filter, cursor };
	return ask(
		(signal) => client.GET('/api/v1/audit-entries', { params: { query }, querySerializer, signal }),
		isAuditPage
	);
}

export function exportAuditEntries(filter: AuditQuestion): Promise<Answer<Blob>> {
	const options = { params: { query: filter }, querySerializer, parseAs: 'blob' } as const;
	return ask(
		(signal) => client.GET('/api/v1/audit-entries/export', { ...options, signal }),
		isCsv,
		FILE_LIMIT_MS
	);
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
