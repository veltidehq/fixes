<!-- The test of the connection to GitHub, which runs one time by itself, and the repositories that it found. -->
<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { type GithubTest, testGithub } from '#lib/api/github.js';
	import { cn } from '#lib/cn.js';
	import RunningBand from '#lib/panel/RunningBand.svelte';
	import { getSession } from '#lib/session.svelte.js';
	import { githubReasonInWords, text } from '#lib/text.js';
	import { Button, buttonVariants } from '#lib/ui/button/index.js';
	import GithubForm from './GithubForm.svelte';

	/** How many repositories show without the button. */
	const FIRST = 25;
	/** What GitHub says when somebody deleted the App or its key there. Then only a new App helps. */
	const GONE = ['key_refused', 'not_found'];

	let { installAddress, connectedAt }: { installAddress: string; connectedAt: string } = $props();
	const session = getSession();
	const words = text.github.test;
	let isTesting = $state(false);
	/** Only a test that passed knows the repositories. */
	let passed = $state.raw<GithubTest>();
	let failure = $state('');
	let isGone = $state(false);
	let hasAll = $state(false);
	const shown = $derived(passed?.repositories.slice(0, hasAll ? undefined : FIRST) ?? []);
	const hidden = $derived((passed?.repositories.length ?? 0) - shown.length);
	let isAlive = true;
	let list = $state<HTMLElement>();

	onMount(() => {
		test();
		return () => (isAlive = false);
	});

	async function test() {
		if (isTesting) return;
		isTesting = true;
		passed = undefined;
		failure = '';
		// `isGone` stays until the answer, because the form for a new App can have values.
		hasAll = false;
		const answer = await testGithub();
		const result = answer && 'data' in answer ? answer.data : undefined;
		const refusal = answer && 'refusal' in answer ? answer.refusal : undefined;
		await session.heed(refusal);
		if (!isAlive) return;
		isTesting = false;
		isGone = GONE.includes(result?.reason ?? '');
		if (result?.reason === null) passed = result;
		else if (result) failure = githubReasonInWords(result.reason, result.status);
		else failure = refusal === 'not_connected' ? words.notConnected : words.failed;
	}

	/** The button goes away, so the first new repository gets the focus. */
	async function showAll() {
		hasAll = true;
		await tick();
		(list?.children[FIRST] as HTMLElement | undefined)?.focus();
	}
</script>

<div class="mt-6 flex flex-wrap items-center gap-3">
	<Button variant="secondary" aria-disabled={isTesting} onclick={test}>
		{isTesting ? words.testing : words.again}
	</Button>
	<div role="status" class={['text-second-line', isTesting && 'basis-full']}>
		{#if isTesting}
			<RunningBand sentence={words.running} />
		{:else if passed}
			<p>{words.passed}</p>
		{/if}
	</div>
	{#if failure}
		<p role="alert" class="max-w-[58ch] rounded-md bg-clay-wash px-4 py-3">{failure}</p>
	{/if}
</div>

{#if isGone}
	<p class="mt-5 max-w-[58ch]">{words.gone}</p>
	<GithubForm replaced={connectedAt} />
{/if}

{#if passed}
	<h4 class="mt-7 text-row-title">{words.title}</h4>
	{#each passed.suspended_accounts as account (account)}
		<p class="mt-3 max-w-[58ch] rounded-md bg-clay-wash px-4 py-3 wrap-anywhere">
			{words.suspended(account)}
		</p>
	{/each}
	{#if passed.repository_count === 0}
		<p class="mt-2">{words.noRepository}</p>
		<a href={installAddress} rel="external" class={cn(buttonVariants(), 'mt-4')}>{words.install}</a>
	{:else}
		<p class="mt-2">{words.reaches(passed.repository_count)}</p>
		{#if passed.repositories.length < passed.repository_count}
			<p class="mt-1 text-second-line text-text-2">{words.listEnds(passed.repositories.length)}</p>
		{/if}
		<!-- Safari takes the list role from a list without markers, and a screen reader then names no list. -->
		<ul bind:this={list} role="list" class="mt-4 border-b border-rule">
			{#each shown as name, position (position)}
				<li tabindex="-1" class="border-t border-rule py-2.5 wrap-anywhere">{name}</li>
			{/each}
		</ul>
		{#if hidden > 0}
			<Button variant="secondary" class="mt-4" onclick={showAll}>{words.showMore(hidden)}</Button>
		{/if}
	{/if}
{/if}
