// The Project of the address, which its tabs share.
import { createContext } from 'svelte';
import type { Answer } from '#lib/api/client.js';
import { type Project, getProject } from '#lib/api/projects.js';
import type { Session } from '#lib/session.svelte.js';
import { ConnectionTest } from './connection-test.svelte.js';
import type { ProjectList } from './project-list.svelte.js';

export class OpenProject {
	data = $state.raw<Project>();
	/** The Project does not exist, or the person has no access to it. The server does not say which. */
	isGone = $state(false);
	#request: Promise<Answer<Project>> | undefined;
	#isClosed = false;
	readonly id: string;
	readonly connectionTest: ConnectionTest;
	readonly #session: Session;
	readonly #list: ProjectList;

	constructor(id: string, session: Session, list: ProjectList) {
		this.id = id;
		this.#session = session;
		this.#list = list;
		this.connectionTest = new ConnectionTest(this, session);
	}

	/** Asks one time also when the page and its tab ask together. */
	load(): Promise<Answer<Project>> {
		this.#request ??= this.#ask().finally(() => (this.#request = undefined));
		return this.#request;
	}

	/**
	 * After `not_found` for an operation: the role can be lower now, or the Project is gone. Asks for both again,
	 * and says whether the Project is there.
	 */
	async askAgain(): Promise<boolean> {
		await this.#session.ask();
		if (this.#isClosed || !this.#session.canRead(this.id)) return false;
		const answer = await this.load();
		return Boolean(answer && 'data' in answer);
	}

	/** Takes only the part that an answer is about, because a test and a save can overlap. */
	change(part: Partial<Project>) {
		if (this.data) this.#take({ ...this.data, ...part });
	}

	close() {
		this.#isClosed = true;
	}

	async #ask(): Promise<Answer<Project>> {
		const answer = await getProject(this.id);
		if (answer && 'data' in answer) {
			this.#take(answer.data);
		} else if (answer?.refusal === 'not_found') {
			// Without the role, each answer is `not_found`. So the page also asks who uses it.
			await this.#session.ask();
			this.isGone = true;
		}
		return answer;
	}

	#take(project: Project) {
		this.data = project;
		this.#list.update(project);
	}
}

export const [getOpenProject, setOpenProject] = createContext<OpenProject>();
