<!-- Shows a Project only to a person with access. For everybody else, it is as unknown as one that nobody has. -->
<script lang="ts">
	import { page } from '$app/state';
	import { getSession } from '#lib/session.svelte.js';
	import ErrorPage from '#lib/shell/ErrorPage.svelte';
	import { text } from '#lib/text.js';
	import ProjectColumns from '../ProjectColumns.svelte';
	import ProjectPage from '../ProjectPage.svelte';

	let { children } = $props();
	const session = getSession();
	// The server also reads an ID in capital letters, but names it in small ones.
	const id = $derived((page.params.project_id ?? '').toLowerCase());
	const canRead = $derived(session.canRead(id));
	let hasShownPage = $state(false);
	$effect(() => {
		if (canRead) hasShownPage = true;
	});
</script>

{#if canRead}
	<!-- Each Project has a page of its own, so an answer about an earlier one cannot come into this one. -->
	{#key id}
		<ProjectPage {id}>{@render children()}</ProjectPage>
	{/key}
{:else if session.person}
	<ErrorPage words={text.notFound} takesFocus={hasShownPage} />
{:else}
	<ProjectColumns address="project" detailTitle={text.projects.overview.title}>
		<p class="mt-2.5 max-w-[58ch] text-text-2">{text.settings.personUnknown}</p>
	</ProjectColumns>
{/if}
