<!-- The columns of a page of the Projects, with their list. -->
<script lang="ts">
	import { type Snippet, tick } from 'svelte';
	import { resolve } from '$app/paths';
	import PartLink from '#lib/panel/PartLink.svelte';
	import { getSession } from '#lib/session.svelte.js';
	import Columns from '#lib/shell/Columns.svelte';
	import ListRow from '#lib/shell/ListRow.svelte';
	import { connectionInWords, text } from '#lib/text.js';
	import { Button, buttonVariants } from '#lib/ui/button/index.js';
	import { getProjectList } from './project-list.svelte.js';

	interface Props {
		detailTitle: string;
		/** `list` is the address of the list itself. Each other one has a detail. */
		address: 'list' | 'new' | 'project';
		/** The ID of the open Project. */
		selected?: string;
		/** The title of the window, when it says more than the one of the detail. */
		windowTitle?: string;
		tabs?: Snippet;
		children: Snippet;
	}
	let { detailTitle, address, selected, windowTitle, tabs, children }: Props = $props();
	const session = getSession();
	const list = getProjectList();
	const words = text.projects;
	const link = { path: 'projects', part: 'list-title' } as const;
	const queryOf = (cursor: string) => String(new URLSearchParams({ cursor }));
	const summary = $derived.by(() => {
		if (session.hasNoRole) return text.noRole;
		if (session.person && !session.isAdmin) return words.ownSummary;
		return session.isAdmin && list.isEmpty ? words.summary : words.allSummary;
	});
	const back = $derived({
		path: 'projects',
		query: list.cursor ? `?${queryOf(list.cursor)}` : '',
		label: text.backTo(words.title)
	} as const);

	/** The button goes away after an answer, so the title of the list gets its focus. */
	async function tryAgain() {
		if (list.isLoading) return;
		await list.load();
		await tick();
		// A person who went on in the meantime keeps the focus there.
		const isLost = document.activeElement === document.body;
		if (isLost && !list.failure) document.getElementById('list-title')?.focus();
	}
</script>

{#snippet rows()}
	<p role="status" class="sr-only">{list.isLoading ? words.loading : ''}</p>
	{#if session.isAdmin && address !== 'new'}
		<div class="px-list-gutter pb-6">
			<!-- The Overview has a lime action of its own, and a page has one at most. -->
			<a
				href={resolve('/projects/new')}
				class={buttonVariants({ variant: address === 'list' ? 'default' : 'secondary' })}
			>
				{words.add.title}
			</a>
		</div>
	{/if}
	{#if list.failure}
		<div
			class="mx-list-gutter mb-6 grid justify-items-start gap-3 rounded-md bg-clay-wash px-5 py-4"
		>
			<!-- A new element makes a screen reader say the sentence again after a try that failed. -->
			{#key list.failures}
				<p role="alert">{list.failure === 'failed' ? words.failed : words.noSuchPage}</p>
			{/key}
			{#if list.failure === 'failed'}
				<Button variant="secondary" onclick={tryAgain} aria-disabled={list.isLoading}>
					<span>
						{list.isLoading ? text.access.trying : text.access.tryAgain}<span class="sr-only">
							{text.access.of(words.title)}
						</span>
					</span>
				</Button>
			{:else}
				<PartLink {...link} label={words.firstPage} />
			{/if}
		</div>
	{/if}
	{#if list.page}
		{#each list.page.projects as project (project.id)}
			<ListRow
				path="projects/{project.id}/overview"
				title={project.name}
				secondLine={project.repository}
				thirdLine={connectionInWords(project.connection)}
				isSelected={project.id === selected}
			/>
		{/each}
		{#if list.cursor || list.page.next_cursor !== null}
			<nav aria-label={words.pages} class="flex flex-wrap gap-x-6 gap-y-3 px-list-gutter py-5">
				{#if list.cursor}
					<PartLink {...link} label={words.firstPage} />
				{/if}
				{#if list.page.next_cursor !== null}
					<PartLink {...link} query={queryOf(list.page.next_cursor)} label={words.nextPage} />
				{/if}
			</nav>
		{/if}
	{:else if !list.failure}
		<div aria-hidden="true" class="px-list-gutter">
			{#each { length: 3 }, row (row)}
				<div class="border-t border-rule py-row-y">
					<div class="h-5 w-40 max-w-full rounded-sm bg-chip"></div>
					<div class="mt-2 h-4 w-60 max-w-full rounded-sm bg-chip"></div>
				</div>
			{/each}
		</div>
	{/if}
{/snippet}

<!-- Without a Project, the page has no rows, and a narrow window then shows the detail below the title. -->
<Columns
	title={words.title}
	{summary}
	{detailTitle}
	back={address === 'list' ? undefined : back}
	list={session.visibleProjects && !(list.isEmpty && !list.failure) ? rows : undefined}
	{windowTitle}
	{tabs}
	{children}
/>
