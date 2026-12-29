<!-- The list column and the detail column of a page. -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { resolve } from '$app/paths';
	import type { Path } from '$app/types';
	import { text } from '#lib/text.js';
	import Icon from './Icon.svelte';

	interface Props {
		title: string;
		summary: string;
		detailTitle: string;
		/** The title of the window on the address of a detail. Without it, it is `detailTitle`. */
		windowTitle?: string;
		/** Only on the address of a detail: a narrow window then shows the detail in place of the list. */
		back?: { path: Path; query?: string; label: string };
		hasWideList?: boolean;
		list?: Snippet;
		/** The bar above the title of the detail. */
		tabs?: Snippet;
		children: Snippet;
	}
	let {
		title,
		summary,
		detailTitle,
		windowTitle = detailTitle,
		back,
		hasWideList,
		list,
		tabs,
		children
	}: Props = $props();
	// Without rows, no link leads to the detail, so a narrow window shows it below the summary.
	const isStacked = $derived(!back && !list);
</script>

<svelte:head>
	<title>{text.documentTitle(back ? windowTitle : title)}</title>
</svelte:head>

<div class={['flex flex-1', isStacked && 'max-lg:flex-col']}>
	<section
		aria-labelledby="list-title"
		class={[
			'min-w-0 border-rule bg-paper lg:shrink-0 lg:border-r',
			hasWideList ? 'lg:w-list-problems' : 'lg:w-list',
			back ? 'max-lg:hidden' : !isStacked && 'max-lg:flex-1'
		]}
	>
		<header class="px-list-gutter pt-9 pb-6">
			<h1 id="list-title" tabindex="-1" class="rounded-sm text-page-title">{title}</h1>
			<p class="mt-2 text-text-2">{summary}</p>
		</header>
		{@render list?.()}
	</section>
	<section
		aria-labelledby="detail-title"
		class={['min-w-0 flex-1 bg-canvas', !back && !isStacked && 'max-lg:hidden']}
	>
		{#if back}
			<a
				href="{resolve(back.path)}{back.query ?? ''}"
				class="mx-detail-cell-x mt-6 inline-flex items-center gap-1.5 rounded-sm text-second-line text-forest-ink underline-offset-3 hover:underline lg:hidden"
			>
				<Icon name="back" class="size-4" />{back.label}
			</a>
		{/if}
		{@render tabs?.()}
		<div class="px-detail-cell-x py-detail-cell-y">
			<h2 id="detail-title" tabindex="-1" class="rounded-sm text-detail-title wrap-anywhere">
				{detailTitle}
			</h2>
			{@render children()}
		</div>
	</section>
</div>
