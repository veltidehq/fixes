// The list of Projects, which stays while a person opens one Project after the other.
import { createContext } from 'svelte';
import { type Project, type ProjectPage, listProjects } from '#lib/api/projects.js';
import type { ServerStatus } from '#lib/server-status.svelte.js';
import type { Session } from '#lib/session.svelte.js';

export class ProjectList {
	/** The open page of the list, also while a new answer for it is on its way. */
	page = $state.raw<ProjectPage>();
	cursor = $state.raw<string | null>();
	isLoading = $state(false);
	failure = $state<'failed' | 'notReadable'>();
	/** Counts the failures, so that a screen reader says the same sentence again. */
	failures = $state(0);
	/** The newest state of each Project that the person opened, also of one that is on another page. */
	#opened = $state.raw<Record<string, Project>>({});
	/** The last question. An answer to an earlier one is old. */
	#question = 0;
	/** The visible Projects, as the session names them. */
	#visible: string | undefined;
	#isClosed = false;
	readonly #session: Session;
	readonly #server: ServerStatus;

	constructor(session: Session, server: ServerStatus) {
		this.#session = session;
		this.#server = server;
	}

	/** Says that there is no Project at all. */
	get isEmpty(): boolean {
		return this.cursor === null && this.page?.projects.length === 0;
	}

	/**
	 * Opens a page of the list, when it is not open already. `null` is the first one. With other visible Projects,
	 * nothing of before stays, because a Project of it can be hidden now.
	 */
	open(cursor: string | null, visible: string) {
		if (cursor === this.cursor && visible === this.#visible) return;
		if (visible !== this.#visible) this.#opened = {};
		this.#visible = visible;
		this.cursor = cursor;
		this.page = undefined;
		this.failure = undefined;
		this.load();
	}

	/** Loads the open page, also again. */
	async load(): Promise<void> {
		// An add can end after the person left the Projects.
		if (this.#isClosed) return;
		const question = ++this.#question;
		this.isLoading = true;
		const answer = await listProjects(this.cursor ?? null);
		if (question !== this.#question) return;
		const refusal = answer && 'refusal' in answer ? answer.refusal : undefined;
		await this.#session.heed(refusal);
		if (question !== this.#question) return;
		this.isLoading = false;
		if (answer && 'data' in answer) {
			const projects = answer.data.projects.map((one) => this.#newest(one));
			this.page = { ...answer.data, projects };
			this.failure = undefined;
			this.#server.loadedAt = Date.now();
		} else {
			this.failure = refusal === 'invalid_request' ? 'notReadable' : 'failed';
			this.failures += 1;
		}
	}

	/** An answer can be from before a test that ended in the meantime. Each time has the same number of digits. */
	#newest(listed: Project): Project {
		const opened = this.#opened[listed.id];
		return opened && opened.connection.tested_at > listed.connection.tested_at ? opened : listed;
	}

	find(id: string): Project | undefined {
		return this.#opened[id] ?? this.page?.projects.find((one) => one.id === id);
	}

	/** Takes the newest state of a Project. Its place in the list stays. */
	update(project: Project) {
		this.#opened = { ...this.#opened, [project.id]: project };
		if (!this.page) return;
		const projects = this.page.projects.map((one) => (one.id === project.id ? project : one));
		this.page = { ...this.page, projects };
	}

	/** Keeps nothing, because the person sees no Project any more. */
	forget() {
		this.#question += 1;
		this.#visible = this.cursor = this.page = this.failure = undefined;
		this.#opened = {};
		this.isLoading = false;
	}

	/** The page of the list is gone, so no answer may set the time of the data any more. */
	close() {
		this.#isClosed = true;
		this.#question += 1;
		this.#server.loadedAt = undefined;
	}
}

export const [getProjectList, setProjectList] = createContext<ProjectList>();
