<!-- One page of people, with the links to the other pages. -->
<script lang="ts">
	import { untrack } from 'svelte';
	import type { PeoplePage, Person } from '#lib/api/client.js';
	import PartLink from '#lib/panel/PartLink.svelte';
	import { text } from '#lib/text.js';
	import PersonRow from './PersonRow.svelte';

	interface Props {
		list: PeoplePage;
		isFirstPage: boolean;
		/** Gets one sentence about a role change that is done. */
		onchange: (news: string) => void;
	}
	let { list, isFirstPage, onchange }: Props = $props();
	// A new answer makes a new list, so only a role change in this page changes the rows.
	let people = $state.raw(untrack(() => list.people));
	// Admins come first, so the first page shows whether there is a second one. The server decides.
	const hasOneAdmin = $derived(isFirstPage && people.filter((one) => one.is_admin).length === 1);

	const { pages, firstPage, nextPage } = text.access.people;
	const link = { path: 'settings/access', part: 'people' } as const;

	function show(changed: Person) {
		people = people.map((one) => (one.id === changed.id ? changed : one));
		const { given, taken } = text.access.role;
		onchange((changed.is_admin ? given : taken)(changed.name));
	}
</script>

<!-- Safari takes the list role from a list without markers, and a screen reader then names no list. -->
<ul role="list" class="border-b border-rule">
	{#each people as person (person.id)}
		<PersonRow {person} canChange={!(person.is_admin && hasOneAdmin)} onchange={show} />
	{/each}
</ul>
{#if !isFirstPage || list.next_cursor !== null}
	<nav aria-label={pages} class="mt-5 flex flex-wrap gap-x-6 gap-y-3">
		{#if !isFirstPage}
			<PartLink {...link} label={firstPage} />
		{/if}
		{#if list.next_cursor !== null}
			<PartLink
				{...link}
				query={String(new URLSearchParams({ cursor: list.next_cursor }))}
				label={nextPage}
			/>
		{/if}
	</nav>
{/if}
