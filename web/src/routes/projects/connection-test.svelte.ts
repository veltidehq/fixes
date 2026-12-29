// The connection test of an open Project. It goes on, and its result stays, while the person looks at another tab.
import { type Project, testProject } from '#lib/api/projects.js';
import type { Session } from '#lib/session.svelte.js';
import { githubReasonInWords, text } from '#lib/text.js';

interface Owner {
	readonly id: string;
	change: (part: Partial<Project>) => void;
	/** Asks again whether the person still has access. If not, the page goes away. */
	askAgain: () => Promise<unknown>;
}

export class ConnectionTest {
	isRunning = $state(false);
	hasPassed = $state(false);
	failure = $state.raw<{ sentence: string; leadsToSettings: boolean }>();
	#hasRun = false;
	readonly #project: Owner;
	readonly #session: Session;

	constructor(project: Owner, session: Session) {
		this.#project = project;
		this.#session = session;
	}

	/** The test that runs by itself, one time for each open Project. */
	runFirst() {
		if (!this.#hasRun) void this.run();
	}

	async run() {
		if (this.isRunning) return;
		this.#hasRun = this.isRunning = true;
		this.hasPassed = false;
		this.failure = undefined;
		const answer = await testProject(this.#project.id);
		const refusal = answer && 'refusal' in answer ? answer.refusal : undefined;
		// Also after the person left, because the list shows the result.
		if (answer && 'data' in answer) {
			const { connection, repository, repository_url } = answer.data;
			this.#project.change({ connection, repository, repository_url });
		}
		await this.#session.heed(refusal);
		if (refusal === 'not_found') await this.#project.askAgain();
		this.isRunning = false;
		if (answer && 'data' in answer) {
			const { reason, status } = answer.data.connection;
			this.hasPassed = reason === null;
			if (reason === null) return;
			const leadsToSettings = reason === 'repository_not_reached';
			this.failure = { sentence: githubReasonInWords(reason, status), leadsToSettings };
		} else {
			const isNotConnected = refusal === 'not_connected';
			const sentence = isNotConnected
				? text.projects.notConnected
				: text.projects.connection.failed;
			this.failure = { sentence, leadsToSettings: isNotConnected };
		}
	}
}
