<!-- Shows the form for a new Project only to an Admin. -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { getSession } from '#lib/session.svelte.js';
	import ErrorPage from '#lib/shell/ErrorPage.svelte';
	import { text } from '#lib/text.js';
	import ProjectColumns from './ProjectColumns.svelte';

	interface Props {
		/** The title while Fixes does not know the person. */
		title: string;
		children: Snippet;
	}
	let { title, children }: Props = $props();
	const session = getSession();
	let hasShownPage = $state(false);
	$effect(() => {
		if (session.isAdmin) hasShownPage = true;
	});
</script>

{#if session.isAdmin}
	{@render children()}
{:else if session.person}
	<ErrorPage words={text.notFound} takesFocus={hasShownPage} />
{:else}
	<ProjectColumns address="new" detailTitle={title}>
		<p class="mt-2.5 max-w-[58ch] text-text-2">{text.settings.personUnknown}</p>
	</ProjectColumns>
{/if}
