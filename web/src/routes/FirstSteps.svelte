<!-- The three first steps of an install with their state. The first open one is the lime link. -->
<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { resolve } from '$app/paths';
	import { type Answer, getModelSettings } from '#lib/api/client.js';
	import { getGithubSettings } from '#lib/api/github.js';
	import { listProjects } from '#lib/api/projects.js';
	import { getServerStatus } from '#lib/server-status.svelte.js';
	import { getSession } from '#lib/session.svelte.js';
	import { text } from '#lib/text.js';
	import { Button, buttonVariants } from '#lib/ui/button/index.js';

	/** Says whether a step is open. */
	let { onload }: { onload: (hasOpen: boolean) => void } = $props();
	const session = getSession();
	const server = getServerStatus();
	const words = text.home.steps;

	interface Step {
		path: '/settings/github' | '/settings/model' | '/projects' | '/projects/new';
		link: string;
		state: string;
		isOpen: boolean;
	}
	let steps = $state.raw<Step[]>();
	const firstOpen = $derived(steps?.findIndex(({ isOpen }) => isOpen));
	let isLoading = $state(false);
	let failures = $state(0);
	let isAlive = true;

	onMount(() => {
		load();
		return () => {
			isAlive = false;
			server.loadedAt = undefined;
		};
	});

	const dataOf = <T,>(answer: Answer<T>) => (answer && 'data' in answer ? answer.data : undefined);
	const refusalOf = (answer: Answer<unknown>) =>
		answer && 'refusal' in answer ? answer.refusal : undefined;

	/** A connection whose key does not open is an open step too. */
	function connectionStep(
		path: Step['path'],
		{ link, open, keyNotUsable, done }: typeof words.github,
		connection: { is_key_usable: boolean } | null
	): Step {
		if (!connection) return { path, link, state: open, isOpen: true };
		const isOpen = !connection.is_key_usable;
		return { path, link, state: isOpen ? keyNotUsable : done, isOpen };
	}

	async function load() {
		if (isLoading) return;
		isLoading = true;
		const answers = await Promise.all([
			getGithubSettings(),
			getModelSettings(),
			listProjects(null)
		]);
		// One question about the session is enough, also when all three were refused.
		await session.heed(answers.map(refusalOf).find((refusal) => refusal !== undefined));
		if (!isAlive) return;
		isLoading = false;
		const [github, model, projects] = [dataOf(answers[0]), dataOf(answers[1]), dataOf(answers[2])];
		if (!github || !model || !projects) {
			failures += 1;
			return;
		}
		server.loadedAt = Date.now();
		const hasProject = projects.projects.length > 0;
		const { link, open, done } = words.project;
		const loaded = [
			connectionStep('/settings/github', words.github, github.connection),
			connectionStep('/settings/model', words.model, model.connection),
			{
				path: hasProject ? '/projects' : '/projects/new',
				link,
				state: hasProject ? done : open,
				isOpen: !hasProject
			} as const
		];
		const hadFocus = document.activeElement?.matches('#first-steps button');
		const hasOpen = loaded.some(({ isOpen }) => isOpen);
		if (hasOpen) steps = loaded;
		onload(hasOpen);
		await tick();
		// Try again went away.
		if (hadFocus) document.getElementById('detail-title')?.focus();
	}
</script>

<div id="first-steps">
	<p class="mt-2.5 mb-6 max-w-[58ch] text-text-2">{steps ? words.detail : ''}</p>
	<p role="status" class="sr-only">{isLoading ? words.loading : ''}</p>
	{#if steps}
		<!-- Safari takes the list role from a list without markers, and a screen reader then names no list. -->
		<ol role="list" class="border-b border-rule">
			{#each steps as { path, link, state }, position (link)}
				<li class="flex flex-wrap items-center gap-x-6 gap-y-3 border-t border-rule py-row-y">
					<a
						href={resolve(path)}
						class={[
							buttonVariants({ variant: position === firstOpen ? 'default' : 'secondary' }),
							'w-52 max-w-full'
						]}
					>
						{link}
					</a>
					<p class="min-w-0 flex-1 basis-60">{state}</p>
				</li>
			{/each}
		</ol>
	{:else if failures}
		<div class="flex flex-wrap items-center gap-x-6 gap-y-3 rounded-md bg-clay-wash px-5 py-4">
			<!-- A new element makes a screen reader say the sentence again after a try that failed. -->
			{#key failures}
				<p role="alert" class="min-w-0 flex-1 basis-60">{words.failed}</p>
			{/key}
			<Button variant="secondary" onclick={load} aria-disabled={isLoading}>
				{isLoading ? text.access.trying : text.access.tryAgain}
			</Button>
		</div>
	{:else}
		<div aria-hidden="true" class="border-b border-rule">
			{#each { length: 3 }, row (row)}
				<div class="border-t border-rule py-row-y">
					<div class="h-5 w-40 max-w-full rounded-sm bg-chip"></div>
				</div>
			{/each}
		</div>
	{/if}
</div>
