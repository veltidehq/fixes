<!-- Projects. -->
<script lang="ts">
	import { resolve } from '$app/paths';
	import { getSession } from '#lib/session.svelte.js';
	import { text } from '#lib/text.js';
	import { cn } from '#lib/cn.js';
	import { buttonVariants } from '#lib/ui/button/index.js';
	import ProjectColumns from './ProjectColumns.svelte';
	import { getProjectList } from './project-list.svelte.js';

	const session = getSession();
	const list = getProjectList();
	const { detailTitle, detail, choose, add } = text.projects;
	const hasRows = $derived(session.isAdmin && Boolean(list.page?.projects.length));
	const isUnknown = $derived(!session.isAdmin && !session.hasNoRole);
</script>

<ProjectColumns address="list" {detailTitle}>
	<p class="mt-2.5 max-w-[58ch] text-text-2">
		{isUnknown ? text.settings.personUnknown : hasRows ? choose : detail}
	</p>
	{#if session.isAdmin && list.isEmpty && !list.failure}
		<a href={resolve('/projects/new')} class={cn(buttonVariants(), 'mt-5')}>{add.title}</a>
	{/if}
</ProjectColumns>
