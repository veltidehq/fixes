<!-- The columns of a settings page, with the list of its panels. -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { getSession } from '#lib/session.svelte.js';
	import Columns from '#lib/shell/Columns.svelte';
	import ListRow from '#lib/shell/ListRow.svelte';
	import { text } from '#lib/text.js';

	interface Props {
		panel: 'github' | 'model' | 'access' | 'auditRecord' | 'personal';
		/** False at the address of Settings itself, which opens a panel only in a wide window. */
		isDetailAddress: boolean;
		children: Snippet;
	}
	let { panel, isDetailAddress, children }: Props = $props();
	const session = getSession();
	const { title, summary, adminSummary } = text.settings;
</script>

<Columns
	{title}
	summary={session.isAdmin ? adminSummary : summary}
	detailTitle={text[panel].title}
	back={isDetailAddress ? { path: 'settings', label: text.backTo(title) } : undefined}
	{children}
>
	{#snippet list()}
		{#if session.isAdmin}
			<ListRow
				path="settings/github"
				title={text.github.title}
				secondLine={text.github.summary}
				isSelected={panel === 'github'}
			/>
			<ListRow
				path="settings/model"
				title={text.model.title}
				secondLine={text.model.summary}
				isSelected={panel === 'model'}
			/>
			<ListRow
				path="settings/access"
				title={text.access.title}
				secondLine={text.access.summary}
				isSelected={panel === 'access'}
			/>
			<ListRow
				path="settings/audit-record"
				title={text.auditRecord.title}
				secondLine={text.auditRecord.summary}
				isSelected={panel === 'auditRecord'}
			/>
		{/if}
		<ListRow
			path="settings/personal"
			title={text.personal.title}
			secondLine={text.personal.summary}
			isSelected={panel === 'personal'}
		/>
	{/snippet}
</Columns>
