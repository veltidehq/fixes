// Calls of the server API, with the types of its contract.
import createClient from 'openapi-fetch';
import type { components, paths } from './generated/schema.js';

export type Person = components['schemas']['Person'];
/** Who uses the page, with the own roles in Projects. */
export type Me = components['schemas']['Me'];
export type ProjectRole = components['schemas']['ProjectRoleName'];
export type PeoplePage = components['schemas']['PeoplePage'];
export type SignInSettings = components['schemas']['SignInSettings'];
export type AuditAction = components['schemas']['AuditAction'];
export type AuditEntry = components['schemas']['AuditEntry'];
export type AuditPage = components['schemas']['AuditPage'];
export type AuditProject = components['schemas']['AuditProject'];
export type AuditSubject = components['schemas']['AuditSubject'];
export type Party = components['schemas']['Party'];
export type ModelConnection = components['schemas']['ModelConnection'];
export type ModelSettings = components['schemas']['ModelSettings'];
export type ModelChange = components['schemas']['ModelChange'];
export type ModelTest = components['schemas']['ModelTest'];
/** Why a test of the model failed. */
export type ModelTestReason = NonNullable<ModelTest['reason']>;
/** The filter of the audit record, as the server reads it. */
export type AuditQuestion = NonNullable<
	paths['/api/v1/audit-entries/export']['get']['parameters']['query']
>;

const ANSWER_LIMIT_MS = 5000;
/** A file can have 50,000 entries. */
const FILE_LIMIT_MS = 15_000;
/** The server waits 45 s for the model endpoint. */
const MODEL_TEST_LIMIT_MS = 50_000;
/** `satisfies` makes a new action of the contract an error until it is here. */
export const auditActions = Object.keys({
	first_admin_named: true,
	role_given: true,
	role_taken: true,
	model_changed: true,
	model_key_saved: true,
	github_app_connected: true,
	github_private_key_saved: true,
	github_webhook_secret_saved: true,
	project_added: true,
	project_limits_changed: true,
	maintainer_role_given: true,
	viewer_role_given: true,
	project_role_taken: true,
	approver_named: true,
	approver_removed: true
} satisfies Record<AuditAction, true>) as AuditAction[];
const modelTestReasons = Object.keys({
	no_answer_in_time: true,
	certificate_or_tls: true,
	no_connection: true,
	redirect: true,
	key_refused: true,
	not_found: true,
	too_many_requests: true,
	request_refused: true,
	endpoint_failed: true,
	answer_not_readable: true,
	no_tool_call: true
} satisfies Record<ModelTestReason, true>);

export const client = createClient<paths>({ cache: 'no-store' });

/** The data, or the code of a refusal. An answer that is late, or that is not from Fixes, is `undefined`. */
export type Answer<T> = { data: T } | { refusal: string } | undefined;

type RawAnswer = { data?: unknown; error?: components['schemas']['Error'] };

export async function ask<T>(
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

export const isObject = (data: unknown): data is Record<string, unknown> =>
	typeof data === 'object' && data !== null;
export const isTextOrNull = (data: unknown) => data === null || typeof data === 'string';

const isPerson = (data: unknown): data is Person =>
	isObject(data) &&
	typeof data.id === 'string' &&
	typeof data.name === 'string' &&
	isTextOrNull(data.email) &&
	typeof data.is_admin === 'boolean';

export const isProjectRole = (data: unknown): data is ProjectRole =>
	data === 'maintainer' || data === 'viewer';

const isMe = (data: unknown): data is Me =>
	isPerson(data) &&
	'project_roles' in data &&
	Array.isArray(data.project_roles) &&
	data.project_roles.every(
		(one: unknown) => isObject(one) && typeof one.project_id === 'string' && isProjectRole(one.role)
	);

export const isPeoplePage = (data: unknown): data is PeoplePage =>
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

export const isTime = (data: unknown) =>
	typeof data === 'string' && !Number.isNaN(Date.parse(data));

const isNamed = (data: unknown): data is AuditProject =>
	isObject(data) && typeof data.id === 'string' && typeof data.name === 'string';

/** The kind can be one that this page does not know, as the action. */
const isSubject = (data: unknown): data is AuditSubject =>
	isParty(data) && 'kind' in data && typeof data.kind === 'string';

/** A person or a Run, never both and never nobody. */
const hasOneDoer = ({ person, run }: Record<string, unknown>) =>
	(isParty(person) && run === null) ||
	(person === null && isObject(run) && typeof run.id === 'string');

/** The action can be one that this page does not know: an old tab gets the entries of a newer server. */
const isAuditEntry = (data: unknown): data is AuditEntry =>
	isObject(data) &&
	typeof data.id === 'string' &&
	isTime(data.created_at) &&
	typeof data.action === 'string' &&
	hasOneDoer(data) &&
	(data.subject === null || isSubject(data.subject)) &&
	(data.project === null || isNamed(data.project));

const isAuditPage = (data: unknown): data is AuditPage =>
	isObject(data) &&
	Array.isArray(data.audit_entries) &&
	data.audit_entries.every(isAuditEntry) &&
	Array.isArray(data.people) &&
	data.people.every(isParty) &&
	Array.isArray(data.projects) &&
	data.projects.every(isNamed) &&
	isTextOrNull(data.next_cursor);

const isModelConnection = (data: unknown): data is ModelConnection =>
	isObject(data) &&
	[data.address, data.model, data.key_saved_by].every((value) => typeof value === 'string') &&
	isTime(data.key_saved_at) &&
	typeof data.is_key_usable === 'boolean';

const isModelSettings = (data: unknown): data is ModelSettings =>
	isObject(data) && (data.connection === null || isModelConnection(data.connection));

const isModelTest = (data: unknown): data is ModelTest =>
	isObject(data) &&
	(data.reason === null || modelTestReasons.some((reason) => reason === data.reason)) &&
	(data.status === null || typeof data.status === 'number');

/** A page of a proxy is a blob too, but of another type. */
const isCsv = (data: unknown): data is Blob =>
	data instanceof Blob && data.type.startsWith('text/csv');

export function askWhoIAm(): Promise<Answer<Me>> {
	return ask((signal) => client.GET('/api/v1/people/me', { signal }), isMe);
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

export function getModelSettings(): Promise<Answer<ModelSettings>> {
	return ask((signal) => client.GET('/api/v1/model-settings', { signal }), isModelSettings);
}

/** Without a key, the saved one stays, but only for the same address. */
export function saveModelSettings(body: ModelChange): Promise<Answer<ModelSettings>> {
	return ask((signal) => client.PUT('/api/v1/model-settings', { body, signal }), isModelSettings);
}

/** Tests these values and saves nothing. */
export function testModel(body: ModelChange): Promise<Answer<ModelTest>> {
	return ask(
		(signal) => client.POST('/api/v1/model-tests', { body, signal }),
		isModelTest,
		MODEL_TEST_LIMIT_MS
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
