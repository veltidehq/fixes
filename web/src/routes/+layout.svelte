<script lang="ts">
	import '../app.css';
	import { afterNavigate } from '$app/navigation';
	import { ServerStatus } from '#lib/server-status.svelte.js';
	import ServerBand from '#lib/shell/ServerBand.svelte';
	import Sidebar from '#lib/shell/Sidebar.svelte';
	import { text } from '#lib/text.js';

	const ASK_EVERY_MS = 30_000;

	let { children } = $props();
	let main: HTMLElement;
	const server = new ServerStatus();

	function askWhenVisible() {
		if (document.visibilityState === 'visible') server.ask();
	}

	afterNavigate(() => {
		server.ask();
	});
	$effect(() => {
		const timer = setInterval(askWhenVisible, ASK_EVERY_MS);
		return () => clearInterval(timer);
	});
</script>

<svelte:document onvisibilitychange={askWhenVisible} />

<a
	href="#main"
	class="sr-only z-10 rounded-sm bg-canvas px-5 py-3 -outline-offset-4 focus:not-sr-only focus:fixed focus:top-2 focus:left-2"
>
	{text.skipLink}
</a>
<div class="flex min-h-dvh">
	<Sidebar />
	<main
		id="main"
		tabindex="-1"
		bind:this={main}
		class="flex min-w-0 flex-1 flex-col -outline-offset-2"
	>
		<ServerBand {server} onrecovered={() => main.focus()} />
		{@render children()}
	</main>
</div>
