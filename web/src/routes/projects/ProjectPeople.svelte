<!-- The tab People of a Project: who has a role, who can approve now, and the changes of an Admin. -->
<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { page } from '$app/state';
	import { type ProjectPeoplePage, listProjectPeople } from '#lib/api/project-people.js';
	import LoadedPart from '#lib/panel/LoadedPart.svelte';
	import PartLink from '#lib/panel/PartLink.svelte';
	import { getSession } from '#lib/session.svelte.js';
	import { text } from '#lib/text.js';
	import AddPerson from './AddPerson.svelte';
	import ProjectPersonRow from './ProjectPersonRow.svelte';
	import { getOpenProject } from './open-project.svelte.js';
	import { actionsOf } from './person-actions.js';

	const PART = 'people';
	const project = getOpenProject();
	const session = getSession();
	const words = text.projects.people;
	const link = { path: `projects/${project.id}/people`, part: PART } as const;
	const cursor = $derived(page.url.searchParams.get('cursor'));
	/** The last list that Fixes gave, also while a new one is on its way. */
	let last = $state.raw<ProjectPeoplePage>();
	/** The last question. An answer to an earlier one is old. */
	let question = 0;
	let isLoading = $state(true);
	/** Counts the changes. Each one loads the list again. */
	let changes = $state(0);
	let news = $state('');
	/** The sentence about a change, until the list that shows it is asked for. */
	let nextNews = '';
	let isAlive = true;

	onMount(() => () => (isAlive = false));

	async function ask() {
		news = nextNews;
		nextNews = '';
		const asked = ++question;
		const answer = await listProjectPeople(project.id, cursor);
		if (answer && 'data' in answer) {
			if (asked === question) last = answer.data;
			// Without its name, an Admin does not see in which Project a change is.
			if (!project.data) void project.load();
		} else if (answer?.refusal === 'not_found') {
			await project.askAgain();
		}
		return answer;
	}

	/** The row of the person can be at another place after a change, or gone. So the title gets the focus. */
	async function show(said: string, isElsewhere: boolean) {
		if (!isAlive) return;
		nextNews = said;
		changes += 1;
		await tick();
		const isLost = document.activeElement === document.body;
		if (!isElsewhere || isLost) document.getElementById(PART)?.focus();
	}

	function approversInWords({ are_approvers_named, approver_count }: ProjectPeoplePage) {
		if (approver_count === 0) return words.nobodyApproves;
		return (are_approvers_named ? words.namedApprove : words.maintainersApprove)(approver_count);
	}
</script>

<p role="status" class="sr-only">{isLoading ? words.loading : news}</p>
<!-- Each page and each change has a part of its own, so an old answer cannot replace the open list. -->
{#key `${String(changes)} ${cursor ?? ''}`}
	<LoadedPart
		id={PART}
		title={words.title}
		detail={words.detail}
		failed={words.failed}
		notReadable={words.noSuchPage}
		rows={3}
		{ask}
		bind:isLoading
	>
		{#snippet children(list)}
			<p class="mb-5 max-w-[58ch] rounded-md bg-paper px-4 py-3">{approversInWords(list)}</p>
			{#if list.people.length > 0}
				<!-- Safari takes the list role from a list without markers, and a screen reader then names no list. -->
				<ul role="list" aria-label={words.list} class="border-b border-rule">
					{#each list.people as person (person.id)}
						<ProjectPersonRow
							{person}
							actions={session.isAdmin ? actionsOf(person, list) : []}
							onchange={show}
						/>
					{/each}
				</ul>
			{/if}
			{#if cursor !== null || list.next_cursor !== null}
				<nav aria-label={words.pages} class="mt-5 flex flex-wrap gap-x-6 gap-y-3">
					{#if cursor !== null}
						<PartLink {...link} label={words.firstPage} />
					{/if}
					{#if list.next_cursor !== null}
						<PartLink
							{...link}
							query={String(new URLSearchParams({ cursor: list.next_cursor }))}
							label={words.nextPage}
						/>
					{/if}
				</nav>
			{/if}
		{/snippet}
		{#snippet invalid()}
			<PartLink {...link} label={words.firstPage} />
		{/snippet}
	</LoadedPart>
{/key}
{#if session.isAdmin && last}
	<AddPerson areApproversNamed={last.are_approvers_named} onchange={show} />
{/if}
