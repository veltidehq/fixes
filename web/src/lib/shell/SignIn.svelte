<!-- The page that takes the place of each page without a session. -->
<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import type { Session } from '#lib/session.svelte.js';
	import { text } from '#lib/text.js';
	import OutsidePage from './OutsidePage.svelte';
	import SignInLink from './SignInLink.svelte';

	/** `takesFocus` when this page takes the place of another one, whose focus is lost. */
	let { closed, takesFocus }: { closed: Session['closed']; takesFocus: boolean } = $props();
	let outside: OutsidePage;
	const words = $derived(closed === 'notSetUp' ? text.notSetUp : text.signIn);
	const here = $derived(page.url.pathname + page.url.search + page.url.hash);

	onMount(() => {
		if (takesFocus) outside.focusTitle();
	});
</script>

<OutsidePage bind:this={outside} title={words.title}>
	{#if closed === 'ended' || closed === 'left'}
		<p class="mt-3">{text.signIn[closed]}</p>
	{/if}
	<p class="mt-3 text-text-2">{words.detail}</p>
	{#if closed !== 'notSetUp'}
		<SignInLink returnTo={here} label={text.signIn.link} />
	{/if}
</OutsidePage>
