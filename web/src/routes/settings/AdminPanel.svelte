<!-- Shows a settings panel only to an Admin. -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { getSession } from '#lib/session.svelte.js';
	import ErrorPage from '#lib/shell/ErrorPage.svelte';
	import { text } from '#lib/text.js';
	import SettingsColumns from './SettingsColumns.svelte';

	interface Props {
		panel: 'github' | 'model' | 'access' | 'auditRecord';
		/** Only an Admin gets it. For everybody else, the address does not exist. */
		children: Snippet;
	}
	let { panel, children }: Props = $props();
	const session = getSession();
	let hasShownPanel = $state(false);
	$effect(() => {
		if (session.isAdmin) hasShownPanel = true;
	});
</script>

{#if session.isAdmin}
	{@render children()}
{:else if session.hasNoRole}
	<ErrorPage words={text.notFound} takesFocus={hasShownPanel} />
{:else}
	<SettingsColumns {panel} isDetailAddress>
		<p class="mt-2.5 max-w-[58ch] text-text-2">{text.settings.personUnknown}</p>
	</SettingsColumns>
{/if}
