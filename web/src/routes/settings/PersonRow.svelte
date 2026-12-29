<!-- One person, with the change of the role and its confirmation. -->
<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { type Person, changeRole } from '#lib/api/client.js';
	import ChangeQuestion from '#lib/panel/ChangeQuestion.svelte';
	import { hasGoneOn } from '#lib/panel/focus.js';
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
	const words = text.access.role;
	const { you, noEmail, admin, notAdmin } = text.access.people;
	const isOwn = $derived(person.id === session.person?.id);
	const question = $derived.by(() => {
		const ofTaking = isOwn ? words.takeOwnEffect : words.takeEffect;
		const sentence = person.is_admin ? ofTaking : words.giveEffect;
		return sentence(person.name, person.email ?? noEmail);
	});
	let isAsking = $state(false);
	let isAlive = true;
	let row: HTMLElement;
	let action = $state<HTMLElement | null>(null);

	onMount(() => () => (isAlive = false));

	// A change in another row can make this person the only Admin while the question is open.
	$effect(() => {
		if (!canChange) isAsking = false;
	});

	async function close() {
		// While the change was on its way, the person can go to another control, for example in another row.
		const isElsewhere = hasGoneOn(row);
		isAsking = false;
		await tick();
		// This change can also close the open question of another row, which then loses the focus.
		if (!isElsewhere || document.activeElement === document.body) action?.focus();
	}

	/** Gives the sentence of a failure. */
	async function send(): Promise<string | undefined> {
		const isOwnChange = isOwn;
		const answer = await changeRole(person.id, !person.is_admin);
		if (answer && 'data' in answer) {
			const changed = answer.data;
			if (isOwnChange) {
				// First the address, because without the role this one does not exist.
				if (isAlive && !changed.is_admin) await goto(resolve('/settings'), { replaceState: true });
				session.update(changed);
			}
			if (!isAlive) return undefined;
			onchange(changed);
			await close();
			return undefined;
		}
		const refusal = answer?.refusal;
		await session.heed(refusal);
		return refusal === 'last_admin' ? words.lastAdmin : words.failed;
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
	<p class="w-24 text-second-line">{person.is_admin ? admin : notAdmin}</p>
	{#if isAsking}
		<ChangeQuestion name={person.name} effect={question} {send} oncancel={close} />
	{:else if canChange}
		<Button variant="secondary" bind:ref={action} onclick={() => (isAsking = true)}>
			<span>
				{person.is_admin ? words.take : words.give}<span class="sr-only">
					{text.access.of(person.name)}
				</span>
			</span>
		</Button>
	{/if}
</li>
