// Who uses the page, and whether the session is open.
import { createContext } from 'svelte';
import { type Me, type Person, type ProjectRole, askWhoIAm, signOut } from '#lib/api/client.js';
import type { Cause } from '#lib/server-status.svelte.js';

/** Why the page shows no data: `new` is a first visit, `ended` and `left` had a session before. */
type Closed = 'new' | 'ended' | 'left' | 'notSetUp';

/** The refusals after which this person cannot use the panel. */
const CLOSING = ['forbidden', 'signed_out', 'sign_in_not_set_up'];

/** Knows who uses the page. The server decides again at each request what this person may do. */
export class Session {
	person = $state<Me>();
	closed = $state<Closed>();
	/** Why nobody knows yet who uses the page. */
	cause = $state<Cause>();
	#request: Promise<void> | undefined;
	/** Counts the changes that this page made: an answer from before one is old. */
	#changes = 0;

	/** False before the first answer, when the page must show nothing. */
	get isKnown(): boolean {
		return Boolean(this.person ?? this.closed ?? this.cause);
	}

	get isAdmin(): boolean {
		return this.person?.is_admin === true;
	}

	/** Neither Admin nor a role in a Project. */
	get hasNoRole(): boolean {
		return this.person !== undefined && this.visibleProjects === undefined;
	}

	/** The own role in this Project, which an Admin does not need. */
	roleIn(project: string): ProjectRole | undefined {
		return this.person?.project_roles.find((one) => one.project_id === project)?.role;
	}

	canRead(project: string): boolean {
		return this.isAdmin || this.roleIn(project) !== undefined;
	}

	/** Can test the connection and save the limits. */
	canMaintain(project: string): boolean {
		return this.isAdmin || this.roleIn(project) === 'maintainer';
	}

	/** Names the Projects that this person sees, so that two answers compare by value. `undefined` is none. */
	get visibleProjects(): string | undefined {
		if (this.isAdmin) return 'all';
		return this.person?.project_roles.map((one) => one.project_id).join() || undefined;
	}

	/** Asks one time also when several callers ask together. */
	ask(): Promise<void> {
		this.#request ??= this.#ask().finally(() => (this.#request = undefined));
		return this.#request;
	}

	/**
	 * Looks at the refusal of an operation. When the role or the session is gone, it asks who uses the page,
	 * and the answer closes the panel.
	 */
	async heed(refusal: string | undefined): Promise<void> {
		if (refusal !== undefined && CLOSING.includes(refusal)) await this.ask();
	}

	/** Takes the person of this session as a role change gave it back. */
	update(person: Person) {
		if (this.person?.id !== person.id) return;
		this.#changes += 1;
		this.person = { ...person, project_roles: this.person.project_roles };
	}

	/** Says whether the session is over. */
	async signOut(): Promise<boolean> {
		const isOver = await signOut();
		if (isOver) {
			this.#changes += 1;
			this.#close('left');
		}
		return isOver;
	}

	async #ask(): Promise<void> {
		const changes = this.#changes;
		const answer = await askWhoIAm();
		// An answer from before a sign-out or a role change would bring back what is gone.
		if (changes !== this.#changes) return;
		if (answer && 'data' in answer) {
			this.person = answer.data;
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
