<script lang="ts">
	import Columns from '#lib/shell/Columns.svelte';
	import ListRow from '#lib/shell/ListRow.svelte';
	import Segmented from '#lib/shell/Segmented.svelte';
	import { text } from '#lib/text.js';
	import { changeTheme, currentTheme, type Theme } from '#lib/theme.js';

	let { isDetailAddress = false }: { isDetailAddress?: boolean } = $props();

	let theme = $state(currentTheme());
	let isSaved = $state(true);
	const { title, summary, detail, themes, notSaved } = text.personal;

	function change(next: Theme) {
		theme = next;
		isSaved = changeTheme(next);
	}
</script>

<Columns
	title={text.settings.title}
	summary={text.settings.summary}
	detailTitle={title}
	back={isDetailAddress ? { path: 'settings', label: text.backTo(text.settings.title) } : undefined}
>
	{#snippet list()}
		<ListRow path="settings/personal" {title} secondLine={summary} isSelected />
	{/snippet}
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
</Columns>
