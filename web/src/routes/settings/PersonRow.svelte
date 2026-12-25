<!-- One person, with the change of the role and its confirmation. -->
<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { type Person, changeRole } from '#lib/api/client.js';
	import { getSession } from '#lib/session.svelte.js';
	import { text } from '#lib/text.js';
	import { Button } from '#lib/ui/button/index.js';

	interface Props {
		person: Person;
		canChange: boolean;
		onchange: (changed: Person) => void;
	}
	let { person, canChange, onchange }: Props = $props();
	const session = getSession();
	const id = $props.id();
	const words = text.access.role;
	const { you, noEmail, admin, noRole } = text.access.people;
	const isOwn = $derived(person.id === session.person?.id);
	const question = $derived.by(() => {
		const ofTaking = isOwn ? words.takeOwnEffect : words.takeEffect;
		const sentence = person.is_admin ? ofTaking : words.giveEffect;
		return sentence(person.name, person.email ?? noEmail);
	});
	let isAsking = $state(false);
	let isSending = $state(false);
	let failure = $state('');
	let failures = $state(0);
	let isAlive = true;
	let row: HTMLElement;
	let action = $state<HTMLElement | null>(null);
	let confirmation = $state<HTMLElement | null>(null);

	onMount(() => () => (isAlive = false));

	// A change in another row can make this person the only Admin while the question is open.
	$effect(() => {
		if (!canChange) isAsking = false;
	});

	async function open() {
		isAsking = true;
		failure = '';
		await tick();
		confirmation?.focus();
	}

	async function close() {
		// Fixes already has the change, so Cancel cannot stop it any more.
		if (isSending) return;
		// While the change was on its way, the person can go to another control, for example in another row.
		const focused = document.activeElement;
		const hasMovedOn = focused?.matches('a, button') && !row.contains(focused);
		isAsking = false;
		failure = '';
		await tick();
		// This change can also close the open question of another row, which then loses the focus.
		if (!hasMovedOn || document.activeElement === document.body) action?.focus();
	}

	function closeOnEscape(event: KeyboardEvent) {
		if (event.key === 'Escape') close();
	}

	async function send() {
		if (isSending) return;
		isSending = true;
		const isOwnChange = isOwn;
		const answer = await changeRole(person.id, !person.is_admin);
		if (answer && 'data' in answer) {
			const changed = answer.data;
			if (isOwnChange) {
				// First the address, because without the role this one does not exist.
				if (isAlive && !changed.is_admin) await goto(resolve('/settings'), { replaceState: true });
				session.update(changed);
			}
			if (!isAlive) return;
			isSending = false;
			onchange(changed);
			await close();
			return;
		}
		const refusal = answer?.refusal;
		// The role or the session is gone: the answer closes this panel.
		if (refusal === 'forbidden' || refusal === 'signed_out') await session.ask();
		isSending = false;
		failure = refusal === 'last_admin' ? words.lastAdmin : words.failed;
		failures += 1;
	}
</script>

<li
	bind:this={row}
	class="flex flex-wrap items-center gap-x-6 gap-y-3 border-t border-rule py-row-y"
>
	<div class="min-w-0 flex-1 basis-60">
		<p class="flex flex-wrap items-baseline gap-x-2.5">
			<span class="min-w-0 text-row-title wrap-anywhere">{person.name}</span>
			{#if isOwn}
				<span class="rounded-xs bg-chip px-1.5 text-meta text-text-2">{you}</span>
			{/if}
		</p>
		<p class="mt-1 text-second-line wrap-anywhere text-text-2">{person.email ?? noEmail}</p>
	</div>
	<p class="w-20 text-second-line">{person.is_admin ? admin : noRole}</p>
	{#if isAsking}
		<div class="basis-full">
			<p id="{id}-effect" class="max-w-[58ch] wrap-anywhere">{question}</p>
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
					onclick={send}
					onkeydown={closeOnEscape}
				>
					<span>
						{isSending ? words.sending : words.confirm}<span class="sr-only">
							{text.access.of(person.name)}
						</span>
					</span>
				</Button>
				<Button
					variant="secondary"
					aria-disabled={isSending}
					onclick={close}
					onkeydown={closeOnEscape}
				>
					<span>{words.cancel}<span class="sr-only">{text.access.of(person.name)}</span></span>
				</Button>
			</div>
		</div>
	{:else if canChange}
		<Button variant="secondary" bind:ref={action} onclick={open}>
			<span>
				{person.is_admin ? words.take : words.give}<span class="sr-only">
					{text.access.of(person.name)}
				</span>
			</span>
		</Button>
	{/if}
</li>
