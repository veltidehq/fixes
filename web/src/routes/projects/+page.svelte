<!-- Projects. -->
<script lang="ts">
	import { getSession } from '#lib/session.svelte.js';
	import Columns from '#lib/shell/Columns.svelte';
	import { text } from '#lib/text.js';

	const session = getSession();
	const { title, summary, detailTitle, detail } = text.projects;
</script>

<Columns {title} summary={session.hasNoRole ? text.noRole : summary} {detailTitle}>
	<p class="mt-2.5 max-w-[58ch] text-text-2">{detail}</p>
</Columns>
