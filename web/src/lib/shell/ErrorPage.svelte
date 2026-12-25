<!-- The page for an address that does not exist or a page that failed. -->
<script lang="ts">
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import { text } from '#lib/text.js';

	interface Props {
		words: { title: string; link: string };
		/** When this page takes the place of another one, whose focus can be lost. */
		takesFocus?: boolean;
	}
	let { words, takesFocus = false }: Props = $props();
	let heading: HTMLElement;

	onMount(() => {
		if (takesFocus && document.activeElement === document.body) heading.focus();
	});
</script>

<svelte:head>
	<title>{text.documentTitle(words.title)}</title>
</svelte:head>

<div class="flex-1 px-detail-cell-x py-9">
	<h1 bind:this={heading} tabindex="-1" class="rounded-sm text-page-title">{words.title}</h1>
	<p class="mt-3">
		<a
			href={resolve('/')}
			class="rounded-sm font-medium text-forest-ink underline underline-offset-3"
		>
			{words.link}
		</a>
	</p>
</div>
