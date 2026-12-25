<!-- The frame of a page without the sidebar, for a person without a session. -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { text } from '#lib/text.js';
	import Wordmark from './Wordmark.svelte';

	let { title, children }: { title: string; children: Snippet } = $props();
	let heading: HTMLElement;

	export function focusTitle() {
		heading.focus();
	}
</script>

<svelte:head>
	<title>{text.documentTitle(title)}</title>
</svelte:head>

<div class="flex min-h-dvh flex-col bg-paper">
	<header class="flex items-center gap-[11px] bg-ink px-list-gutter py-5">
		<Wordmark />
	</header>
	<main class="max-w-[58ch] px-list-gutter py-9">
		<h1 bind:this={heading} tabindex="-1" class="rounded-sm text-page-title">{title}</h1>
		{@render children()}
	</main>
</div>
