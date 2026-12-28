<!-- The connection of a Project: its repository, the last result, and the test, which runs one time by itself. -->
<script lang="ts">
	import { onMount } from 'svelte';
	import { type Project, testProject } from '#lib/api/projects.js';
	import RunningBand from '#lib/panel/RunningBand.svelte';
	import { getSession } from '#lib/session.svelte.js';
	import { connectionInWords, githubReasonInWords, text } from '#lib/text.js';
	import { Button } from '#lib/ui/button/index.js';
	import GithubFailure from './GithubFailure.svelte';

	interface Props {
		project: Project;
		onchange: (part: Partial<Project>) => void;
		onnotfound: () => Promise<void>;
	}
	let { project, onchange, onnotfound }: Props = $props();
	const session = getSession();
	const words = text.projects.connection;
	let isTesting = $state(false);
	let hasPassed = $state(false);
	let failure = $state.raw<{ sentence: string; leadsToSettings: boolean }>();
	let isAlive = true;

	onMount(() => {
		test();
		return () => (isAlive = false);
	});

	async function test() {
		if (isTesting) return;
		isTesting = true;
		hasPassed = false;
		failure = undefined;
		const answer = await testProject(project.id);
		const refusal = answer && 'refusal' in answer ? answer.refusal : undefined;
		// Also after the person left, because the list shows the result.
		if (answer && 'data' in answer) {
			const { connection, repository, repository_url } = answer.data;
			onchange({ connection, repository, repository_url });
		}
		await session.heed(refusal);
		if (!isAlive) return;
		if (refusal === 'not_found') return onnotfound();
		isTesting = false;
		if (answer && 'data' in answer) {
			const { reason, status } = answer.data.connection;
			hasPassed = reason === null;
			if (reason === null) return;
			const leadsToSettings = reason === 'repository_not_reached';
			failure = { sentence: githubReasonInWords(reason, status), leadsToSettings };
		} else {
			const isNotConnected = refusal === 'not_connected';
			const sentence = isNotConnected ? text.projects.notConnected : words.failed;
			failure = { sentence, leadsToSettings: isNotConnected };
		}
	}
</script>

<dl class="border-b border-rule">
	<div class="border-t border-rule py-3.5">
		<dt class="text-second-line text-text-2">{text.projects.add.repository}</dt>
		<dd class="mt-1 wrap-anywhere">
			<!-- The server makes it from the address of the App and a name with only the signs of a name. -->
			<a
				href={project.repository_url}
				rel="external"
				class="rounded-sm font-medium text-forest-ink underline underline-offset-3"
			>
				{project.repository}
			</a>
		</dd>
	</div>
</dl>
<p class="mt-3 text-second-line text-text-2">{connectionInWords(project.connection)}</p>
<div class="mt-5 flex flex-wrap items-center gap-3">
	<Button variant="secondary" aria-disabled={isTesting} onclick={test}>
		{isTesting ? words.testing : words.again}
	</Button>
	<div role="status" class={['text-second-line', isTesting && 'basis-full']}>
		{#if isTesting}
			<RunningBand sentence={words.running} />
		{:else if hasPassed}
			<p>{words.passed}</p>
		{/if}
	</div>
	{#if failure}<GithubFailure {...failure} />{/if}
</div>
