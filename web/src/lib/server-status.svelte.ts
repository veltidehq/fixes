export type Cause = 'unreachable' | 'database';

const ANSWER_LIMIT_MS = 5000;

/** Knows if the server answers, and since when the data on the screen can be old. */
export class ServerStatus {
	cause = $state<Cause>();
	/** Times in milliseconds, as Date.now() gives them. */
	answeredAt = $state<number>();
	askedAt = $state(Date.now());
	#request: Promise<void> | undefined;

	/** Asks one time also when several callers ask together, so an old answer never replaces a new one. */
	ask(): Promise<void> {
		this.#request ??= this.#ask().finally(() => (this.#request = undefined));
		return this.#request;
	}

	async #ask(): Promise<void> {
		this.cause = await findCause();
		this.askedAt = Date.now();
		if (!this.cause) this.answeredAt = this.askedAt;
	}
}

async function findCause(): Promise<Cause | undefined> {
	try {
		const response = await fetch('/readyz', {
			cache: 'no-store',
			signal: AbortSignal.timeout(ANSWER_LIMIT_MS)
		});
		const body = await response.json();
		if (response.status === 200 && body?.status === 'ready') return undefined;
		if (response.status === 503 && body?.error?.code === 'not_ready') return 'database';
	} catch {
		// No answer in time, or an answer that is not JSON and so not from Fixes.
	}
	return 'unreachable';
}
