<!-- The frame of every page: sidebar, server band and content. -->
<script lang="ts">
	import '../app.css';
	import { afterNavigate } from '$app/navigation';
	import { page } from '$app/state';
	import { ServerStatus, setServerStatus } from '#lib/server-status.svelte.js';
	import { Session, setSession } from '#lib/session.svelte.js';
	import ServerBand from '#lib/shell/ServerBand.svelte';
	import Sidebar from '#lib/shell/Sidebar.svelte';
	import SignIn from '#lib/shell/SignIn.svelte';
	import { text } from '#lib/text.js';

	const ASK_EVERY_MS = 30_000;

	let { children } = $props();
	let main = $state<HTMLElement>();
	let hasShownShell = $state(false);
	let signOutFailures = $state(0);
	const server = setServerStatus(new ServerStatus());
	const session = setSession(new Session());
	// The failure page is for a person without a session, so it needs no answer about one.
	const isPublic = $derived(page.route.id === '/sign-in-failed');

	function askWhenVisible() {
		if (document.visibilityState !== 'visible') return;
		server.ask();
		// A person who lost a role or the session must not keep the data on the screen.
		if (!isPublic) session.ask();
	}

	async function signOut() {
		signOutFailures = (await session.signOut()) ? 0 : signOutFailures + 1;
	}

	afterNavigate(() => {
		signOutFailures = 0;
		server.ask();
		if (!isPublic) session.ask();
	});
	$effect(() => {
		if (main) hasShownShell = true;
	});
	$effect(() => {
		const timer = setInterval(askWhenVisible, ASK_EVERY_MS);
		return () => clearInterval(timer);
	});
</script>

<svelte:document onvisibilitychange={askWhenVisible} />

{#if isPublic}
	{@render children()}
{:else if session.closed}
	<SignIn closed={session.closed} takesFocus={hasShownShell} />
{:else if session.isKnown}
	<a
		href="#main"
		class="sr-only z-10 rounded-sm bg-canvas px-5 py-3 -outline-offset-4 focus:not-sr-only focus:fixed focus:top-2 focus:left-2"
	>
		{text.skipLink}
	</a>
	<div class="flex min-h-dvh">
		<Sidebar {session} onsignout={signOut} />
		<main
			id="main"
			tabindex="-1"
			bind:this={main}
			class="flex min-w-0 flex-1 flex-col -outline-offset-2"
		>
			<ServerBand {server} {session} onrecovered={() => main?.focus()} />
			{#key signOutFailures}
				{#if signOutFailures}
					<p role="alert" class="bg-clay-wash px-list-gutter py-[18px]">
						{text.userMenu.signOutFailed}
					</p>
				{/if}
			{/key}
			{@render children()}
		</main>
	</div>
{/if}
