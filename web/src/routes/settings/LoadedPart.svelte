<!-- A part of a panel that loads its own data, with its skeleton and its failure. -->
<script lang="ts" generics="T">
	import { type Snippet, onMount, tick } from 'svelte';
	import type { Answer } from '#lib/api/client.js';
	import { getServerStatus } from '#lib/server-status.svelte.js';
	import { getSession } from '#lib/session.svelte.js';
	import { text } from '#lib/text.js';
	import { Button } from '#lib/ui/button/index.js';

	interface Props {
		/** The name of this part in an address, after `#`. */
		id?: string;
		title: string;
		detail: string;
		/** The sentence when the data does not load. */
		failed: string;
		/** The rows of the skeleton. */
		rows: number;
		ask: () => Promise<Answer<T>>;
		isLoading: boolean;
		/** The band of the server then names the time of this data. */
		givesTime?: boolean;
		children: Snippet<[T]>;
		/** The sentence when Fixes cannot read the address of the page. */
		notReadable?: string;
		/** Then takes the place of Try again. */
		invalid?: Snippet;
	}
	let {
		id,
		title,
		detail,
		failed,
		rows,
		ask,
		isLoading = $bindable(),
		givesTime = false,
		children,
		notReadable = failed,
		invalid
	}: Props = $props();
	const session = getSession();
	const server = getServerStatus();
	let data = $state.raw<T>();
	let isInvalid = $state(false);
	let failures = $state(0);
	let isAlive = true;
	let isAsking = false;
	let heading: HTMLElement;
	let failure = $state<HTMLElement>();

	async function load() {
		if (isAsking) return;
		isAsking = true;
		isLoading = true;
		const answer = await ask();
		const refusal = answer && 'refusal' in answer ? answer.refusal : undefined;
		// The role or the session is gone: the answer closes this panel.
		if (refusal === 'forbidden' || refusal === 'signed_out') await session.ask();
		isAsking = false;
		if (!isAlive) return;
		isLoading = false;
		if (answer && 'data' in answer) {
			const hadFocus = failure?.contains(document.activeElement);
			data = answer.data;
			if (givesTime) server.loadedAt = Date.now();
			await tick();
			if (hadFocus) heading.focus();
		} else {
			isInvalid = refusal === 'invalid_request';
			failures += 1;
		}
	}

	onMount(() => {
		load();
		return () => {
			isAlive = false;
			if (givesTime) server.loadedAt = undefined;
		};
	});
</script>

<h3 {id} bind:this={heading} tabindex="-1" class="mt-9 rounded-sm text-cell-heading">{title}</h3>
<p class="mt-2 mb-5 max-w-[58ch] text-second-line text-text-2">{detail}</p>
{#if data !== undefined}
	{@render children(data)}
{:else if failures}
	<div
		bind:this={failure}
		class="flex flex-wrap items-center gap-x-6 gap-y-3 rounded-md bg-clay-wash px-5 py-4"
	>
		<!-- A new element makes a screen reader say the sentence again after a try that failed. -->
		{#key failures}
			<p role="alert" class="min-w-0 flex-1 basis-60">
				{isInvalid && invalid ? notReadable : failed}
			</p>
		{/key}
		{#if isInvalid && invalid}
			{@render invalid()}
		{:else}
			<Button variant="secondary" onclick={load} aria-disabled={isLoading}>
				<span>
					{isLoading ? text.access.trying : text.access.tryAgain}<span class="sr-only">
						{text.access.of(title)}
					</span>
				</span>
			</Button>
		{/if}
	</div>
{:else}
	<div aria-hidden="true" class="border-b border-rule">
		{#each { length: rows }, row (row)}
			<div class="border-t border-rule py-3.5">
				<div class="h-5 w-40 max-w-full rounded-sm bg-chip"></div>
				<div class="mt-2 h-4 w-60 max-w-full rounded-sm bg-chip"></div>
			</div>
		{/each}
	</div>
{/if}
