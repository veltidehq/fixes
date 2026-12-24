<script lang="ts">
	import { getSession } from '#lib/session.svelte.js';
	import ErrorPage from '#lib/shell/ErrorPage.svelte';
	import { text } from '#lib/text.js';
	import Access from '../Access.svelte';
	import SettingsColumns from '../SettingsColumns.svelte';

	const session = getSession();
	let hasShownPanel = $state(false);
	$effect(() => {
		if (session.isAdmin) hasShownPanel = true;
	});
</script>

{#if session.isAdmin}
	<Access />
{:else if session.hasNoRole}
	<ErrorPage words={text.notFound} takesFocus={hasShownPanel} />
{:else}
	<SettingsColumns panel="access" isDetailAddress>
		<p class="mt-2.5 max-w-[58ch] text-text-2">{text.access.personUnknown}</p>
	</SettingsColumns>
{/if}
