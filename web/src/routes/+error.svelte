<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { text } from '#lib/text.js';

	const words = $derived(page.status === 404 ? text.notFound : text.pageFailed);
</script>

<svelte:head>
	<title>{text.documentTitle(words.title)}</title>
</svelte:head>

<div class="flex-1 px-detail-cell-x py-9">
	<h1 class="text-page-title">{words.title}</h1>
	<p class="mt-3">
		<a
			href={resolve('/')}
			class="rounded-sm font-medium text-forest-ink underline underline-offset-3"
		>
			{words.link}
		</a>
	</p>
</div>
