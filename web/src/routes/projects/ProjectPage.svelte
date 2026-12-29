<!-- The page of one Project: its name, its tabs, and the one that is open. -->
<script lang="ts">
	import { type Snippet, onMount, untrack } from 'svelte';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { getSession } from '#lib/session.svelte.js';
	import ErrorPage from '#lib/shell/ErrorPage.svelte';
	import { text } from '#lib/text.js';
	import ProjectColumns from './ProjectColumns.svelte';
	import { OpenProject, setOpenProject } from './open-project.svelte.js';
	import { getProjectList } from './project-list.svelte.js';

	interface Props {
		/** It never changes: another Project gets a new page. */
		id: string;
		children: Snippet;
	}
	let { id, children }: Props = $props();
	const list = getProjectList();
	const project = setOpenProject(
		new OpenProject(
			untrack(() => id),
			getSession(),
			list
		)
	);
	const words = text.projects;
	const title = $derived(project.data?.name ?? list.find(id)?.name ?? words.overview.title);
	const open = $derived(page.route.id?.endsWith('/people') ? 'people' : 'overview');

	onMount(() => {
		project.load();
		return () => project.close();
	});
</script>

{#snippet tabs()}
	<nav aria-label={words.tabs.name} class="flex h-tab border-b border-rule max-lg:mt-4">
		{#each ['overview', 'people'] as const as tab (tab)}
			<a
				href={resolve(`projects/${id}/${tab}`)}
				aria-current={tab === open ? 'page' : undefined}
				class="flex items-center px-5 lg:px-detail-cell-x text-button-label text-text-2 uppercase -outline-offset-4 duration-160 hover:bg-row-hover hover:text-text aria-[current]:bg-forest aria-[current]:text-on-forest aria-[current]:outline-lime motion-safe:transition-colors"
			>
				{words.tabs[tab]}
			</a>
		{/each}
	</nav>
{/snippet}

{#if project.isGone}
	<ErrorPage words={text.notFound} takesFocus />
{:else}
	<ProjectColumns
		address="project"
		selected={id}
		detailTitle={title}
		windowTitle={open === 'people' ? `${title}: ${words.tabs.people}` : title}
		{tabs}
	>
		{@render children()}
	</ProjectColumns>
{/if}
