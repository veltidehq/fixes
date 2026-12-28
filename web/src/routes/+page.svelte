<!-- Home: the first steps of a new install, and then what waits for the person. -->
<script lang="ts">
	import { getSession } from '#lib/session.svelte.js';
	import Columns from '#lib/shell/Columns.svelte';
	import { text } from '#lib/text.js';
	import FirstSteps from './FirstSteps.svelte';

	const session = getSession();
	const { title, summary, detailTitle, detail, steps } = text.home;
	/** Unknown until Fixes knows the state of each step. */
	let hasOpenStep = $state<boolean>();
	const hasSteps = $derived(session.isAdmin && hasOpenStep !== false);
</script>

<Columns
	{title}
	summary={session.hasNoRole ? text.noRole : summary}
	detailTitle={hasSteps && hasOpenStep ? steps.title : detailTitle}
>
	{#if hasSteps}
		<FirstSteps onload={(hasOpen) => (hasOpenStep = hasOpen)} />
	{:else}
		<p class="mt-2.5 max-w-[58ch] text-text-2">{detail}</p>
	{/if}
</Columns>
