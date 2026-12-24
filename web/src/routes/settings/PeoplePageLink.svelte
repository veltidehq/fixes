<script lang="ts">
	import { resolve } from '$app/paths';
	import { text } from '#lib/text.js';

	/** `null` is the first page. */
	let { cursor }: { cursor: string | null } = $props();
	const { firstPage, nextPage } = text.access.people;
	const query = $derived(cursor === null ? '' : `?${new URLSearchParams({ cursor })}`);
</script>

<!-- SvelteKit moves the window and the focus to the part after `#`, not to the start of the page. -->
<a
	href="{resolve('/settings/access')}{query}#people"
	class="rounded-sm font-medium text-forest-ink underline underline-offset-3"
>
	{cursor === null ? firstPage : nextPage}
</a>
