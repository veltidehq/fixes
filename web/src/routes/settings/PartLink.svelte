<!-- A link to a part of a settings page, which gets the focus. -->
<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Path } from '$app/types';

	interface Props {
		path: Path;
		/** Without `?`. Empty is the first page without a filter. */
		query?: string;
		/** The `id` of the part that gets the focus. */
		part: string;
		label: string;
	}
	let { path, query = '', part, label }: Props = $props();
</script>

<!-- SvelteKit moves the window and the focus to the part after `#`, not to the start of the page. -->
<a
	href="{resolve(path)}{query && `?${query}`}#{part}"
	class="rounded-sm font-medium text-forest-ink underline underline-offset-3"
>
	{label}
</a>
