<!-- The start of a registration: the rights of the App, the GitHub address, the organisation and Continue. -->
<script lang="ts" module>
	/** Where this tab keeps the time of the App that the registration replaces, until GitHub sends the person back. */
	export const REPLACED = 'fixes-github-replaced';
</script>

<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { githubFormAddress, startGithubRegistration } from '#lib/api/github.js';
	import { FIELD } from '#lib/panel/field.js';
	import { getSession } from '#lib/session.svelte.js';
	import { text } from '#lib/text.js';
	import { Button } from '#lib/ui/button/index.js';

	/** When Fixes connected the App that a new one replaces. */
	let { replaced = '' }: { replaced?: string } = $props();
	const session = getSession();
	const id = $props.id();
	const words = text.github.form;
	/** GitHub on the internet cannot send anything to these. */
	const isThisMachine = $derived(
		/^(localhost|127\.\d+\.\d+\.\d+|\[::1\])$/.test(page.url.hostname)
	);
	let address = $state(words.defaultAddress);
	let organisation = $state('');
	let isContinuing = $state(false);
	let failure = $state('');
	let failures = $state(0);
	let isAlive = true;

	onMount(() => () => (isAlive = false));

	async function start(event: SubmitEvent) {
		event.preventDefault();
		if (isContinuing) return;
		isContinuing = true;
		// Without an empty organisation, which the server refuses.
		const organization = organisation.trim();
		const answer = await startGithubRegistration({
			address,
			...(organization && { organization })
		});
		if (answer && 'data' in answer) {
			// The button stays busy until the browser shows the page of the server.
			if (!isAlive) return;
			sessionStorage.setItem(REPLACED, replaced);
			location.assign(githubFormAddress(answer.data));
			return;
		}
		await session.heed(answer?.refusal);
		if (!isAlive) return;
		isContinuing = false;
		failure = words.refusals[answer?.refusal ?? ''] ?? words.notStarted;
		failures += 1;
	}

	/** After Back, a browser can show this page as it was when the person left it. */
	function showAgain(event: PageTransitionEvent) {
		if (event.persisted) isContinuing = false;
	}
</script>

<svelte:window onpageshow={showAgain} />

<form onsubmit={start} class="mt-6 grid gap-5">
	<div>
		<h4 class="text-row-title">{words.rightsTitle}</h4>
		<dl class="mt-3 border-b border-rule">
			{#each words.rights as { name, reason } (name)}
				<div class="border-t border-rule py-3">
					<dt class="text-second-line font-medium">{name}</dt>
					<dd class="mt-1 text-second-line text-text-2">{reason}</dd>
				</div>
			{/each}
		</dl>
	</div>
	{#if isThisMachine}
		<p class="max-w-[58ch] rounded-md bg-paper px-4 py-3">{words.thisMachine}</p>
	{/if}
	<label class="min-w-0">
		<span class="text-label">{words.address}</span>
		<input
			bind:value={address}
			required
			inputmode="url"
			autocapitalize="none"
			autocomplete="off"
			spellcheck="false"
			class={[FIELD, 'w-md']}
		/>
	</label>
	<div class="min-w-0">
		<label>
			<span class="text-label">{words.organisation}</span>
			<input
				bind:value={organisation}
				autocapitalize="none"
				autocomplete="off"
				spellcheck="false"
				aria-describedby="{id}-organisation"
				class={[FIELD, 'w-md']}
			/>
		</label>
		<p id="{id}-organisation" class="mt-2 text-second-line text-text-2">{words.organisationHint}</p>
	</div>
	<div class="flex flex-wrap items-center gap-3">
		<Button type="submit" aria-disabled={isContinuing}>
			{isContinuing ? words.continuing : words.continue}
		</Button>
		<!-- A new element makes a screen reader say the sentence again after a try that failed. -->
		{#key failures}
			{#if failure && !isContinuing}
				<p role="alert" class="max-w-[58ch] rounded-md bg-clay-wash px-4 py-3">{failure}</p>
			{/if}
		{/key}
	</div>
</form>
