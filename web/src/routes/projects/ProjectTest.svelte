<!-- The connection test of a Project, which runs one time by itself. -->
<script lang="ts">
	import { onMount } from 'svelte';
	import RunningBand from '#lib/panel/RunningBand.svelte';
	import { text } from '#lib/text.js';
	import { Button } from '#lib/ui/button/index.js';
	import GithubFailure from './GithubFailure.svelte';
	import { getOpenProject } from './open-project.svelte.js';

	const test = getOpenProject().connectionTest;
	const words = text.projects.connection;

	onMount(() => test.runFirst());
</script>

<div class="mt-5 flex flex-wrap items-center gap-3">
	<Button variant="secondary" aria-disabled={test.isRunning} onclick={() => test.run()}>
		{test.isRunning ? words.testing : words.again}
	</Button>
	<div role="status" class={['text-second-line', test.isRunning && 'basis-full']}>
		{#if test.isRunning}
			<RunningBand sentence={words.running} />
		{:else if test.hasPassed}
			<p>{words.passed}</p>
		{/if}
	</div>
	{#if test.failure}<GithubFailure {...test.failure} />{/if}
</div>
