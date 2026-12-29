<!-- The question before a change of a person: its effect in one sentence, with Confirm and Cancel. -->
<script lang="ts">
	import { onMount } from 'svelte';
	import { text } from '#lib/text.js';
	import { Button } from '#lib/ui/button/index.js';

	interface Props {
		/** The name of the person, after the words of each button for a screen reader. */
		name: string;
		effect: string;
		/** Sends the change, and closes the question after a success. Gives the sentence of a failure. */
		send: () => Promise<string | undefined>;
		oncancel: () => void;
	}
	let { name, effect, send, oncancel }: Props = $props();
	const id = $props.id();
	const words = text.access.role;
	let isSending = $state(false);
	let failure = $state('');
	let failures = $state(0);
	let confirmation = $state<HTMLElement | null>(null);

	onMount(() => confirmation?.focus());

	async function confirm() {
		if (isSending) return;
		isSending = true;
		const sentence = await send();
		isSending = false;
		if (!sentence) return;
		failure = sentence;
		failures += 1;
	}

	function cancel() {
		// Fixes already has the change, so Cancel cannot stop it any more.
		if (!isSending) oncancel();
	}

	function cancelOnEscape(event: KeyboardEvent) {
		if (event.key === 'Escape') cancel();
	}
</script>

<div class="basis-full">
	<p id="{id}-effect" class="max-w-[58ch] wrap-anywhere">{effect}</p>
	<!-- A new element makes a screen reader say the sentence again after a try that failed. -->
	{#key failures}
		{#if failure}
			<p role="alert" class="mt-3 max-w-[58ch] rounded-md bg-clay-wash px-4 py-3">{failure}</p>
		{/if}
	{/key}
	<div class="mt-3 flex flex-wrap gap-3">
		<Button
			variant="secondary"
			bind:ref={confirmation}
			aria-describedby="{id}-effect"
			aria-disabled={isSending}
			onclick={confirm}
			onkeydown={cancelOnEscape}
		>
			<span>
				{isSending ? words.sending : words.confirm}<span class="sr-only">
					{text.access.of(name)}
				</span>
			</span>
		</Button>
		<Button
			variant="secondary"
			aria-disabled={isSending}
			onclick={cancel}
			onkeydown={cancelOnEscape}
		>
			<span>{words.cancel}<span class="sr-only">{text.access.of(name)}</span></span>
		</Button>
	</div>
</div>
