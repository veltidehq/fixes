import { createContext } from 'svelte';
import { askWhoIAm, type Person, signOut } from '#lib/api/client.js';
import type { Cause } from '#lib/server-status.svelte.js';

/** Why the page shows no data: `new` is a first visit, `ended` and `left` had a session before. */
type Closed = 'new' | 'ended' | 'left' | 'notSetUp';

/** Knows who uses the page. The server decides again at each request what this person may do. */
export class Session {
	person = $state<Person>();
	closed = $state<Closed>();
	/** Why nobody knows yet who uses the page. */
	cause = $state<Cause>();
	#request: Promise<void> | undefined;
	#signOuts = 0;

	/** False before the first answer, when the page must show nothing. */
	get isKnown(): boolean {
		return Boolean(this.person ?? this.closed ?? this.cause);
	}

	get hasNoRole(): boolean {
		return this.person?.is_admin === false;
	}

	/** Asks one time also when several callers ask together. */
	ask(): Promise<void> {
		this.#request ??= this.#ask().finally(() => (this.#request = undefined));
		return this.#request;
	}

	/** Says whether the session is over. */
	async signOut(): Promise<boolean> {
		const isOver = await signOut();
		if (isOver) {
			this.#signOuts += 1;
			this.#close('left');
		}
		return isOver;
	}

	async #ask(): Promise<void> {
		const signOuts = this.#signOuts;
		const answer = await askWhoIAm();
		// An answer from before the sign-out would open the page again.
		if (signOuts !== this.#signOuts) return;
		if (answer && 'person' in answer) {
			this.person = answer.person;
			this.closed = undefined;
			this.cause = undefined;
		} else if (answer?.refusal === 'signed_out') {
			const before = this.closed === 'notSetUp' ? 'new' : this.closed;
			this.#close(this.person ? 'ended' : (before ?? 'new'));
		} else if (answer?.refusal === 'sign_in_not_set_up') {
			this.#close('notSetUp');
		} else if (!this.person && !this.closed) {
			this.cause = answer?.refusal === 'not_ready' ? 'database' : 'unreachable';
		}
	}

	#close(closed: Closed) {
		this.person = undefined;
		this.cause = undefined;
		this.closed = closed;
	}
}

export const [getSession, setSession] = createContext<Session>();
