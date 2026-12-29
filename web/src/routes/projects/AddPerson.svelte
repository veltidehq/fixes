<!-- The search for a person without a role in this Project, to whom an Admin gives one. -->
<script lang="ts">
	import type { Person } from '#lib/api/client.js';
	import { findPeopleToAdd } from '#lib/api/project-people.js';
	import { FIELD } from '#lib/panel/field.js';
	import { getSession } from '#lib/session.svelte.js';
	import { text } from '#lib/text.js';
	import { Button } from '#lib/ui/button/index.js';
	import ProjectPersonRow from './ProjectPersonRow.svelte';
	import { getOpenProject } from './open-project.svelte.js';
	import { waysToAdd } from './person-actions.js';

	interface Props {
		areApproversNamed: boolean;
		onchange: (news: string, isElsewhere: boolean) => void;
	}
	let { areApproversNamed, onchange }: Props = $props();
	const project = getOpenProject();
	const session = getSession();
	const words = text.projects.people.add;
	let search = $state('');
	/** The result of the last search that is done, with its own words. */
	let found = $state.raw<{ search: string; people: Person[]; hasMore: boolean }>();
	let isSearching = $state(false);
	let hasFailed = $state(false);
	let failures = $state(0);
	/** The last question. An answer to an earlier one is old. */
	let question = 0;
	let field: HTMLInputElement;
	const news = $derived.by(() => {
		if (isSearching) return words.searching;
		if (!found || found.hasMore || found.people.length === 0) return '';
		return words.found(found.people.length);
	});

	async function find(event: SubmitEvent) {
		event.preventDefault();
		// A pasted address can have spaces around it.
		const wanted = search.trim() || search;
		const asked = ++question;
		isSearching = true;
		const answer = await findPeopleToAdd(project.id, wanted);
		if (asked !== question) return;
		await session.heed(answer && 'refusal' in answer ? answer.refusal : undefined);
		if (asked !== question) return;
		isSearching = false;
		if (answer && 'data' in answer) {
			const { people, next_cursor } = answer.data;
			found = { search: wanted, people, hasMore: next_cursor !== null };
			hasFailed = false;
		} else {
			found = undefined;
			hasFailed = true;
			failures += 1;
		}
	}

	function forget() {
		question += 1;
		search = '';
		found = undefined;
		isSearching = hasFailed = false;
	}

	function clear() {
		forget();
		field.focus();
	}

	function add(added: Person, said: string, isElsewhere: boolean) {
		// The person has a role now, so nobody can add the same person again. A newer search stays.
		const others = found?.people.filter(({ id }) => id !== added.id) ?? [];
		if (found && others.length < found.people.length) {
			const isNewer = isSearching || (search.trim() || search) !== found.search;
			if (!isNewer) forget();
			else found = others.length > 0 ? { ...found, people: others } : undefined;
		}
		onchange(said, isElsewhere);
	}
</script>

<h3 class="mt-9 text-cell-heading">{words.title}</h3>
<p class="mt-2 mb-5 max-w-[58ch] text-second-line text-text-2">{words.detail}</p>
<form onsubmit={find} class="flex flex-wrap items-end gap-3">
	<label class="min-w-0">
		<span class="text-label">{words.field}</span>
		<input
			bind:this={field}
			bind:value={search}
			required
			maxlength="100"
			autocapitalize="none"
			autocomplete="off"
			spellcheck="false"
			class={[FIELD, 'w-80']}
		/>
	</label>
	<Button type="submit" variant="secondary">
		{isSearching ? words.searching : words.search}
	</Button>
	{#if found}
		<Button variant="secondary" onclick={clear}>{words.clear}</Button>
	{/if}
</form>
<div role="status" class="mt-4 max-w-[58ch] text-second-line wrap-anywhere">
	{#if news}<p class="sr-only">{news}</p>{/if}
	{#if found?.people.length === 0}<p>{words.nobody(found.search)}</p>{/if}
	{#if found?.hasMore}<p>{words.more}</p>{/if}
</div>
<!-- A new element makes a screen reader say the sentence again after a try that failed. -->
{#key failures}
	{#if hasFailed}
		<p role="alert" class="max-w-[58ch] rounded-md bg-clay-wash px-4 py-3">{words.failed}</p>
	{/if}
{/key}
{#if found && found.people.length > 0}
	<ul role="list" aria-label={words.list} class="mt-4 border-b border-rule">
		{#each found.people as person (person.id)}
			<ProjectPersonRow
				{person}
				actions={waysToAdd(person, areApproversNamed)}
				onchange={(said, isElsewhere) => add(person, said, isElsewhere)}
			/>
		{/each}
	</ul>
{/if}
