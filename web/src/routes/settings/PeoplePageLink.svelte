<script lang="ts">
	import { resolve } from '$app/paths';
	import { text } from '#lib/text.js';

	/** `null` is the first page. */
	let { cursor }: { cursor: string | null } = $props();
	const { firstPage, nextPage } = text.access.people;
	const query = $derived(cursor === null ? '' : `?${new URLSearchParams({ cursor })}`);
</script>

<a
	href="{resolve('/settings/access')}{query}"
	class="rounded-sm font-medium text-forest-ink underline underline-offset-3"
>
	{cursor === null ? firstPage : nextPage}
</a>
