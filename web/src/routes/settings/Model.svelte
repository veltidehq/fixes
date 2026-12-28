<!-- The Model panel: the endpoint of the model and its key. -->
<script lang="ts">
	import { getModelSettings } from '#lib/api/client.js';
	import LoadedPart from '#lib/panel/LoadedPart.svelte';
	import { text } from '#lib/text.js';
	import ModelForm from './ModelForm.svelte';
	import SettingsColumns from './SettingsColumns.svelte';

	const { detail, loading, connection } = text.model;
	let isLoading = $state(true);
</script>

<SettingsColumns panel="model" isDetailAddress>
	<p class="mt-2.5 max-w-[58ch] text-text-2">{detail}</p>
	<p role="status" class="sr-only">{isLoading ? loading : ''}</p>
	<LoadedPart
		title={connection.title}
		detail={connection.detail}
		failed={connection.failed}
		rows={3}
		ask={getModelSettings}
		bind:isLoading
		givesTime
	>
		{#snippet children(settings)}
			<ModelForm {settings} />
		{/snippet}
	</LoadedPart>
</SettingsColumns>
