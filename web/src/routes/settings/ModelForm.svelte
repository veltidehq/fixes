<!-- The fields of the model endpoint, with Save, Test and their results. -->
<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import {
		type Answer,
		type ModelSettings,
		type ModelTest,
		saveModelSettings,
		testModel
	} from '#lib/api/client.js';
	import { getServerStatus } from '#lib/server-status.svelte.js';
	import { getSession } from '#lib/session.svelte.js';
	import { momentInWords, text } from '#lib/text.js';
	import { Button } from '#lib/ui/button/index.js';
	import { FIELD } from './field.js';

	let { settings }: { settings: ModelSettings } = $props();
	const session = getSession();
	const server = getServerStatus();
	const id = $props.id();
	const words = text.model;
	/** What Fixes has saved. Only the answer to a save changes it. */
	let connection = $state.raw(untrack(() => settings.connection));
	let address = $state(untrack(() => settings.connection?.address ?? ''));
	let model = $state(untrack(() => settings.connection?.model ?? ''));
	let key = $state('');
	/** The address as the server keeps it. */
	const newAddress = $derived(address.trim().replace(/[/\s]+$/, ''));
	/** A saved key goes only to the complete address with which it was saved. The server decides again. */
	const hasSavedKey = $derived(connection?.is_key_usable && connection.address === newAddress);
	let isSaving = $state(false);
	let isTesting = $state(false);
	/** Save and Test can run at the same time, so each one has its own result. */
	const NO_RESULT = { news: '', failure: '' };
	let saveResult = $state.raw(NO_RESULT);
	let testResult = $state.raw(NO_RESULT);
	const results = $derived([saveResult, testResult]);
	/** Counts the changes of the fields, so that a late result of a test is not shown for other values. */
	let edits = 0;
	let isAlive = true;
	let form: HTMLFormElement;

	onMount(() => () => (isAlive = false));

	function forgetResult() {
		edits += 1;
		saveResult = testResult = NO_RESULT;
		// The test on its way is about the earlier values.
		isTesting = false;
	}

	/** Without an empty key, which the server refuses. */
	const values = () => ({ address, model, ...(key && { key }) });

	/** The words for an answer without data. Closes the panel when the role or the session is gone. */
	async function wordsOf(answer: Answer<unknown>, other: string): Promise<string> {
		const refusal = answer && 'refusal' in answer ? answer.refusal : '';
		if (refusal === 'forbidden' || refusal === 'signed_out') await session.ask();
		// The saved key does not open, or belongs to another address now.
		if (refusal === 'key_needed') connection = null;
		return words.refusals[refusal] ?? other;
	}

	async function save(event: SubmitEvent) {
		event.preventDefault();
		if (isSaving) return;
		isSaving = true;
		// A test on its way is about the same values, so it goes on.
		saveResult = testResult = NO_RESULT;
		const sent = { address, model, key };
		const answer = await saveModelSettings(values());
		const saved = answer && 'data' in answer ? answer.data.connection : null;
		const problem = saved ? '' : await wordsOf(answer, words.notSaved);
		if (!isAlive) return;
		isSaving = false;
		saveResult = { news: saved ? words.saved : '', failure: problem };
		if (!saved) return;
		connection = saved;
		server.loadedAt = Date.now();
		// A field that changed while the save was on its way keeps its new value.
		if (address === sent.address) address = saved.address;
		if (model === sent.model) model = saved.model;
		if (key === sent.key) key = '';
	}

	async function test() {
		if (isTesting || !form.reportValidity()) return;
		// Only its own result goes, so that a save that failed stays in the page.
		edits += 1;
		testResult = NO_RESULT;
		isTesting = true;
		const tested = edits;
		const answer = await testModel(values());
		const result = answer && 'data' in answer ? answer.data : undefined;
		const problem = result ? failureOf(result) : await wordsOf(answer, words.notTested);
		if (!isAlive || tested !== edits) return;
		isTesting = false;
		testResult = { news: problem ? '' : words.passed, failure: problem };
	}

	function failureOf({ reason, status }: ModelTest): string {
		if (reason === null) return '';
		const sentence = words.reasons[reason];
		return status === null ? sentence : `${sentence} ${words.httpStatus(status)}`;
	}
</script>

<form bind:this={form} onsubmit={save} oninput={forgetResult} class="grid gap-5">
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
	<label class="min-w-0">
		<span class="text-label">{words.model}</span>
		<input
			bind:value={model}
			required
			autocapitalize="none"
			autocomplete="off"
			spellcheck="false"
			class={[FIELD, 'w-md']}
		/>
	</label>
	<div class="min-w-0">
		<label>
			<span class="text-label">{words.key}</span>
			<!-- "new-password", because a browser fills in a saved password for "off". -->
			<input
				type="password"
				bind:value={key}
				required={!hasSavedKey}
				autocomplete="new-password"
				aria-describedby="{id}-key"
				class={[FIELD, 'w-md']}
			/>
		</label>
		<div id="{id}-key" class="mt-2 max-w-[58ch] text-second-line wrap-anywhere text-text-2">
			{#if connection && hasSavedKey}
				<p>{words.keySaved(momentInWords(connection.key_saved_at), connection.key_saved_by)}</p>
				<p>{words.keepsKey}</p>
			{:else if connection && !connection.is_key_usable}
				<p>{words.keyNotUsable}</p>
			{:else if connection && newAddress}
				<p>{words.keyOfOtherAddress(connection.address)}</p>
			{/if}
		</div>
	</div>
	<div class="flex flex-wrap items-center gap-3">
		<Button type="submit" aria-disabled={isSaving}>{isSaving ? words.saving : words.save}</Button>
		<Button variant="secondary" aria-disabled={isTesting} onclick={test}>
			{isTesting ? words.testing : words.test}
		</Button>
		<div role="status" class={['text-second-line', isTesting && 'basis-full']}>
			{#if isTesting}
				<div class="rounded-sm bg-paper px-4 py-3">
					<p>{words.running}</p>
					<div aria-hidden="true" class="mt-2.5 h-1 overflow-hidden rounded-pill bg-forest-wash">
						<div class="h-full w-1/3 bg-forest-ink motion-safe:animate-pulse"></div>
					</div>
				</div>
			{/if}
			{#each results as { news }, position (position)}
				{#if news}<p>{news}</p>{/if}
			{/each}
		</div>
		{#each results as { failure }, position (position)}
			{#if failure}
				<p role="alert" class="max-w-[58ch] rounded-md bg-clay-wash px-4 py-3">{failure}</p>
			{/if}
		{/each}
	</div>
</form>
