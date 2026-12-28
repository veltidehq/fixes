// Calls of the server API for the connection to GitHub.
import { type Answer, ask, client, isObject, isTime } from './client.js';
import type { components } from './generated/schema.js';

export type GithubConnection = components['schemas']['GithubConnection'];
export type GithubSettings = components['schemas']['GithubSettings'];
export type GithubRegistration = components['schemas']['GithubRegistration'];
export type GithubRegistrationStart = components['schemas']['GithubRegistrationStart'];
export type GithubReturn = components['schemas']['GithubReturn'];
export type GithubAppResult = components['schemas']['GithubAppResult'];
export type GithubTest = components['schemas']['GithubTest'];
type AppReason = NonNullable<GithubAppResult['reason']>;
type TestReason = NonNullable<GithubTest['reason']>;
type RepositoryReason = NonNullable<components['schemas']['ProjectConnection']['reason']>;
/** Why GitHub gave no App or no pass. */
export type GithubReason = AppReason | TestReason | RepositoryReason;

/** The server waits 10 s for GitHub, and it asks the database before and after this. */
const RETURN_LIMIT_MS = 20_000;
/** The server waits 30 s for all requests of a test. */
export const TEST_LIMIT_MS = 40_000;

const ofBoth = {
	no_answer_in_time: true,
	certificate_or_tls: true,
	no_connection: true,
	redirect: true,
	key_refused: true,
	not_found: true,
	too_many_requests: true,
	request_refused: true,
	github_failed: true,
	answer_not_readable: true,
	permissions_missing: true
} as const;
/** `satisfies` makes a new reason of the contract an error until it is here. */
const appReasons = { ...ofBoth, not_saved: true } satisfies Record<AppReason, true>;
const testReasons = { ...ofBoth, token_too_wide: true } satisfies Record<TestReason, true>;

const isReason = (reason: unknown, known: Record<string, true>) =>
	reason === null || (typeof reason === 'string' && Object.hasOwn(known, reason));
export const isStatus = (status: unknown) => status === null || typeof status === 'number';
export const areTexts = (values: unknown) =>
	Array.isArray(values) && values.every((value) => typeof value === 'string');

const isConnection = (data: unknown): data is GithubConnection =>
	isObject(data) &&
	areTexts([data.address, data.app_name, data.app_url, data.owner, data.connected_by]) &&
	isTime(data.connected_at) &&
	typeof data.is_key_usable === 'boolean';

const isSettings = (data: unknown): data is GithubSettings =>
	isObject(data) && (data.connection === null || isConnection(data.connection));

/** The ID becomes a part of an address. */
const isRegistration = (data: unknown): data is GithubRegistration =>
	isObject(data) && typeof data.id === 'string' && /^[\w-]+$/.test(data.id);

/** A pass has an App. */
const isAppResult = (data: unknown): data is GithubAppResult =>
	isObject(data) &&
	isReason(data.reason, appReasons) &&
	isStatus(data.status) &&
	(isConnection(data.connection) || (data.connection === null && data.reason !== null));

const isTest = (data: unknown): data is GithubTest =>
	isObject(data) &&
	isReason(data.reason, testReasons) &&
	isStatus(data.status) &&
	areTexts(data.repositories) &&
	typeof data.repository_count === 'number' &&
	areTexts(data.suspended_accounts);

export function getGithubSettings(): Promise<Answer<GithubSettings>> {
	return ask((signal) => client.GET('/api/v1/github-settings', { signal }), isSettings);
}

export function startGithubRegistration(
	body: GithubRegistrationStart
): Promise<Answer<GithubRegistration>> {
	return ask(
		(signal) => client.POST('/api/v1/github-registrations', { body, signal }),
		isRegistration
	);
}

/** The page of the server that sends the form to GitHub. The browser must open it as a page. */
export const githubFormAddress = ({ id }: GithubRegistration) =>
	`/api/v1/github-registrations/${id}/form`;

/** Gives Fixes the code of GitHub, which is good for one App. */
export function connectGithubApp(body: GithubReturn): Promise<Answer<GithubAppResult>> {
	return ask(
		(signal) => client.POST('/api/v1/github-apps', { body, signal }),
		isAppResult,
		RETURN_LIMIT_MS
	);
}

/** Tests the connected App and saves nothing. */
export function testGithub(): Promise<Answer<GithubTest>> {
	return ask((signal) => client.POST('/api/v1/github-tests', { signal }), isTest, TEST_LIMIT_MS);
}
