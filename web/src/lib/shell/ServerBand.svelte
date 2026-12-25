<!-- The band that says that the server or the database does not answer. -->
<script lang="ts">
	import { untrack } from 'svelte';
	import type { ServerStatus } from '#lib/server-status.svelte.js';
	import type { Session } from '#lib/session.svelte.js';
	import { text, timeInWords } from '#lib/text.js';
	import { Button } from '#lib/ui/button/index.js';
	import Icon from './Icon.svelte';

	interface Props {
		server: ServerStatus;
		session: Session;
		onrecovered: () => void;
	}
	let { server, session, onrecovered }: Props = $props();
	// The session is not asked in the background, so its cause stays until Try again or a page change.
	const findCause = () => server.cause ?? session.cause;
	const cause = $derived(findCause());
	let failedTries = $state(0);
	let isTrying = $state(false);
	let band = $state<HTMLElement>();

	// Also when a later question brings the server back: the focus would go away with the button.
	$effect.pre(() => {
		if (!cause && untrack(() => band)?.contains(document.activeElement)) onrecovered();
	});

	// The sign-in page can take the place of this band, and then `cause` is not alive any more.
	async function tryAgain() {
		isTrying = true;
		await server.ask();
		const isBack = !findCause();
		if (isBack) onrecovered();
		if (!server.cause) await session.ask();
		isTrying = false;
		if (findCause()) failedTries += 1;
		else if (!isBack) onrecovered();
	}
</script>

{#if cause}
	<div
		bind:this={band}
		class="flex flex-wrap items-center gap-x-6 gap-y-3 bg-clay-wash px-list-gutter py-[18px]"
	>
		<!-- A new element makes a screen reader say the sentence again after a try that failed. -->
		{#key failedTries}
			<div role="alert" class="flex min-w-0 flex-1 basis-60 gap-3.5">
				<Icon name="unplugged" class="mt-0.5 size-5 text-clay" />
				<p>
					<strong class="font-semibold">{text.server[cause]}</strong>
					{#if server.cause && server.dataFrom}
						<span class="text-text-2">
							{text.server.dataFrom(timeInWords(server.dataFrom, server.askedAt))}
						</span>
					{/if}
				</p>
			</div>
		{/key}
		<Button variant="secondary" onclick={tryAgain}>
			{isTrying ? text.server.trying : text.server.tryAgain}
		</Button>
	</div>
{/if}
