<!-- The Personal panel: the theme. -->
<script lang="ts">
	import Segmented from '#lib/shell/Segmented.svelte';
	import { text } from '#lib/text.js';
	import { changeTheme, currentTheme, type Theme } from '#lib/theme.js';
	import SettingsColumns from './SettingsColumns.svelte';

	let { isDetailAddress = false }: { isDetailAddress?: boolean } = $props();

	let theme = $state(currentTheme());
	let isSaved = $state(true);
	const { detail, themes, notSaved } = text.personal;

	function change(next: Theme) {
		theme = next;
		isSaved = changeTheme(next);
	}
</script>

<SettingsColumns panel="personal" {isDetailAddress}>
	<p class="mt-2.5 mb-6 text-text-2">{detail}</p>
	<Segmented
		legend={text.personal.theme}
		options={[
			{ value: 'light', label: themes.light },
			{ value: 'dark', label: themes.dark }
		]}
		value={theme}
		onchange={change}
	/>
	<p role="status" class="mt-3 text-second-line text-text-2">{isSaved ? '' : notSaved}</p>
</SettingsColumns>
