<!-- The Audit record panel: filter, entries and export. -->
<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { afterNavigate, goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		type AuditProject,
		type Party,
		auditActions,
		exportAuditEntries,
		listAuditEntries
	} from '#lib/api/client.js';
	import { FIELD } from '#lib/panel/field.js';
	import LoadedPart from '#lib/panel/LoadedPart.svelte';
	import PartLink from '#lib/panel/PartLink.svelte';
	import { getSession } from '#lib/session.svelte.js';
	import { text } from '#lib/text.js';
	import { Button } from '#lib/ui/button/index.js';
	import { filterOf, queryOf, questionOf } from './audit-filter.js';
	import EntryList from './EntryList.svelte';
	import SettingsColumns from './SettingsColumns.svelte';

	const FILE_NAME = 'fixes-audit-record.csv';
	const ENTRIES = 'entries';
	/** The server cannot read the last days of the year 9999. */
	const LAST_DAY = '9998-12-31';

	const words = text.auditRecord;
	const session = getSession();
	/** The filter of the entries on the page. */
	const applied = $derived(filterOf(page.url.searchParams));
	const cursor = $derived(page.url.searchParams.get('cursor'));
	const search = $derived(page.url.search);
	/** What the person chooses. Each new filter or page of the address sets the fields again; a new part after `#` does not. */
	const fields = $derived.by(() => {
		const fields = $state(filterOf(new URLSearchParams(search)));
		return fields;
	});
	let people = $state.raw<Party[]>([]);
	let projects = $state.raw<AuditProject[]>([]);
	const isUnknown = $derived(
		fields.person !== '' && !people.some((person) => person.id === fields.person)
	);
	const isUnknownProject = $derived(
		fields.project !== '' && !projects.some((project) => project.id === fields.project)
	);
	const hasSameName = (name: string) => projects.filter((one) => one.name === name).length > 1;
	let reloads = $state(0);
	let isLoading = $state(true);
	let isExporting = $state(false);
	let news = $state('');
	let failure = $state('');
	let isAlive = true;
	let form: HTMLFormElement;

	onMount(() => () => (isAlive = false));
	// The words about an export are about the filter that the page had before.
	afterNavigate(() => (news = failure = ''));

	async function askForEntries() {
		const answer = await listAuditEntries(questionOf(applied), cursor);
		if (answer && 'data' in answer) ({ people, projects } = answer.data);
		return answer;
	}

	/** Without a move of the focus, which each caller decides. */
	function open(query: string) {
		const path = '/settings/audit-record';
		const address = query ? resolve(`${path}?${query}`) : resolve(path);
		return goto(address, { reset: false });
	}

	async function show(event: SubmitEvent) {
		event.preventDefault();
		news = failure = '';
		const query = queryOf(fields);
		if (page.url.search === (query && `?${query}`)) reloads += 1;
		else await open(query);
		await tick();
		document.getElementById(ENTRIES)?.focus();
	}

	async function exportFile() {
		// A day that is only half typed is no filter, so the browser asks for the rest first.
		if (isExporting || !form.reportValidity()) return;
		isExporting = true;
		news = failure = '';
		const question = questionOf(fields);
		const query = queryOf(fields);
		if (query !== queryOf(applied)) await open(query);
		const answer = await exportAuditEntries(question);
		const refusal = answer && 'refusal' in answer ? answer.refusal : undefined;
		await session.heed(refusal);
		if (!isAlive) return;
		isExporting = false;
		if (answer && 'data' in answer) save(answer.data);
		// The page shows another filter now, and the words would be about that one.
		if (query !== queryOf(applied)) return;
		if (answer && 'data' in answer) {
			news = words.fileReady;
		} else {
			failure = failureInWords(refusal);
		}
	}

	function failureInWords(refusal: string | undefined): string {
		if (refusal === 'too_many_entries') return words.tooMany;
		return refusal === 'invalid_request' ? words.entries.notReadable : words.noFile;
	}

	function save(file: Blob) {
		const link = document.createElement('a');
		link.href = URL.createObjectURL(file);
		link.download = FILE_NAME;
		link.click();
		// Not at once, because Safari reads the address only after the click.
		setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
	}
</script>

<SettingsColumns panel="auditRecord" isDetailAddress>
	<p class="mt-2.5 max-w-[58ch] text-text-2">{words.detail}</p>
	<p role="status" class="sr-only">{isLoading ? words.loading : ''}</p>

	<form bind:this={form} onsubmit={show} class="mt-6 grid gap-5">
		<label class="min-w-0">
			<span class="text-label">{words.changedBy}</span>
			<select bind:value={fields.person} class={[FIELD, 'w-md']}>
				<option value="">{words.everybody}</option>
				{#if isUnknown}
					<option value={fields.person}>{words.unknownPerson}</option>
				{/if}
				{#each people as { id, name, email } (id)}
					<option value={id}>{words.person(name, email ?? words.noEmail)}</option>
				{/each}
			</select>
		</label>
		<label class="min-w-0">
			<span class="text-label">{words.project}</span>
			<select bind:value={fields.project} class={[FIELD, 'w-md']}>
				<option value="">{words.allProjects}</option>
				{#if isUnknownProject}
					<option value={fields.project}>{words.unknownProject}</option>
				{/if}
				{#each projects as { id, name } (id)}
					<option value={id}>{hasSameName(name) ? words.sameName(name, id) : name}</option>
				{/each}
			</select>
		</label>
		<fieldset class="min-w-0">
			<legend class="text-label">{words.action}</legend>
			<div class="mt-2 flex flex-wrap gap-x-6 gap-y-2">
				{#each auditActions as action (action)}
					<label class="flex items-center gap-2">
						<input
							type="checkbox"
							bind:group={fields.actions}
							value={action}
							class="size-4 accent-forest-ink"
						/>
						{words.actions[action]}
					</label>
				{/each}
			</div>
		</fieldset>
		<div class="flex flex-wrap gap-x-6 gap-y-5">
			{#each ['from', 'to'] as const as field (field)}
				<label class="min-w-0">
					<span class="text-label">{words[field]}</span>
					<input type="date" bind:value={fields[field]} max={LAST_DAY} class={FIELD} />
				</label>
			{/each}
		</div>
		<div class="flex flex-wrap items-center gap-3">
			<Button type="submit" variant="secondary">{words.show}</Button>
			<Button variant="secondary" aria-disabled={isExporting} onclick={exportFile}>
				{isExporting ? words.exporting : words.export}
			</Button>
			<p role="status" class="text-second-line">{news}</p>
			{#if failure}
				<p role="alert" class="max-w-[58ch] rounded-md bg-clay-wash px-4 py-3">{failure}</p>
			{/if}
		</div>
	</form>

	<!-- Each filter and each page has a part of its own, so an earlier answer cannot replace the open one. -->
	{#key `${page.url.search} ${reloads}`}
		<LoadedPart
			id={ENTRIES}
			title={words.entries.title}
			detail={words.entries.detail}
			failed={words.entries.failed}
			notReadable={words.entries.notReadable}
			rows={3}
			ask={askForEntries}
			bind:isLoading
			givesTime
		>
			{#snippet children(list)}
				<EntryList {list} isFirstPage={cursor === null} query={queryOf(applied)} />
			{/snippet}
			{#snippet invalid()}
				<PartLink path="settings/audit-record" part={ENTRIES} label={words.clear} />
			{/snippet}
		</LoadedPart>
	{/key}
</SettingsColumns>
