<!-- The GitHub panel: the connected App, or the fields to register one. -->
<script lang="ts">
	import { getGithubSettings } from '#lib/api/github.js';
	import LoadedPart from '#lib/panel/LoadedPart.svelte';
	import { text } from '#lib/text.js';
	import GithubApp from './GithubApp.svelte';
	import GithubForm from './GithubForm.svelte';
	import SettingsColumns from './SettingsColumns.svelte';

	const { detail, loading, connection: words } = text.github;
	let isLoading = $state(true);
</script>

<SettingsColumns panel="github" isDetailAddress>
	<p class="mt-2.5 max-w-[58ch] text-text-2">{detail}</p>
	<p role="status" class="sr-only">{isLoading ? loading : ''}</p>
	<LoadedPart
		title={words.title}
		detail={words.detail}
		failed={words.failed}
		rows={3}
		ask={getGithubSettings}
		bind:isLoading
		givesTime
	>
		{#snippet children({ connection })}
			{#if connection}
				<GithubApp {connection} />
			{/if}
			<!-- Only a new App helps when the key does not open. -->
			{#if !connection?.is_key_usable}
				<GithubForm replaced={connection?.connected_at} />
			{/if}
		{/snippet}
	</LoadedPart>
</SettingsColumns>
