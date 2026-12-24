import createClient from 'openapi-fetch';
import type { components, paths } from './generated/schema.js';

export type Person = components['schemas']['Person'];

const ANSWER_LIMIT_MS = 5000;

const client = createClient<paths>({ cache: 'no-store' });

/** An answer that is late, or that is not from Fixes, is `undefined`. */
type Answer = { person: Person } | { refusal: string } | undefined;

export async function askWhoIAm(): Promise<Answer> {
	try {
		const signal = AbortSignal.timeout(ANSWER_LIMIT_MS);
		const { data, error } = await client.GET('/api/v1/people/me', { signal });
		const isPerson = typeof data?.name === 'string' && typeof data.is_admin === 'boolean';
		if (isPerson) return { person: data };
		const refusal = error?.error?.code;
		if (typeof refusal === 'string') return { refusal };
	} catch {
		// No answer in time, or a page of a proxy in place of JSON.
	}
	return undefined;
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
