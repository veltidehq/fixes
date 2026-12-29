<!-- One person of a Project, or one who can be added, with the changes that an Admin can make. -->
<script lang="ts">
	import { tick } from 'svelte';
	import type { Person } from '#lib/api/client.js';
	import { type ProjectPerson, changeProjectPerson } from '#lib/api/project-people.js';
	import ChangeQuestion from '#lib/panel/ChangeQuestion.svelte';
	import { hasGoneOn } from '#lib/panel/focus.js';
	import { getSession } from '#lib/session.svelte.js';
	import { text } from '#lib/text.js';
	import { Button } from '#lib/ui/button/index.js';
	import { getOpenProject } from './open-project.svelte.js';
	import type { PersonAction } from './person-actions.js';

	interface Props {
		person: Person | ProjectPerson;
		/** Empty for a person who can only read. */
		actions: PersonAction[];
		/** Gets one sentence about a change that is done, and whether the person went on in the meantime. */
		onchange: (news: string, isElsewhere: boolean) => void;
	}
	let { person, actions, onchange }: Props = $props();
	const project = getOpenProject();
	const session = getSession();
	const words = text.projects.people;
	/** The place of the action whose question is open. */
	let asked = $state<number>();
	const question = $derived(asked === undefined ? undefined : actions[asked]);
	let row: HTMLElement;

	async function cancel() {
		const last = asked;
		asked = undefined;
		await tick();
		// The buttons of the actions are the only ones of a row without a question.
		if (last !== undefined) row.querySelectorAll('button')[last]?.focus();
	}

	/** Gives the sentence of a failure. */
	async function send({ change, done }: PersonAction): Promise<string | undefined> {
		const ownRow = row;
		const answer = await changeProjectPerson(project.id, person.id, change);
		if (answer && 'data' in answer) {
			onchange(done, hasGoneOn(ownRow));
			return undefined;
		}
		const refusal = answer?.refusal ?? '';
		await session.heed(refusal);
		if (refusal !== 'not_found') return words.refusals[refusal] ?? words.notChanged;
		// The Project or the role Admin can be gone, and then this row goes away.
		return (await project.askAgain()) ? words.unknownPerson : words.notChanged;
	}
</script>

<li
	bind:this={row}
	class="flex flex-wrap items-center gap-x-6 gap-y-3 border-t border-rule py-row-y"
>
	<div class="min-w-0 flex-1 basis-60">
		<p class="text-row-title wrap-anywhere">{person.name}</p>
		<p class="mt-1 text-second-line wrap-anywhere text-text-2">{person.email ?? words.noEmail}</p>
	</div>
	{#if 'role' in person}
		<div class="flex flex-wrap items-baseline gap-x-2.5 text-second-line">
			<p>{words.roles[person.role]}</p>
			{#if person.is_approver}
				<p class="rounded-xs bg-chip px-1.5 text-meta text-text-2">{words.approver}</p>
			{/if}
		</div>
	{/if}
	{#if question}
		<ChangeQuestion
			name={person.name}
			effect={question.effect}
			send={() => send(question)}
			oncancel={cancel}
		/>
	{:else if actions.length > 0}
		<div class="flex basis-full flex-wrap gap-3">
			{#each actions as { label }, position (label)}
				<Button variant="secondary" onclick={() => (asked = position)}>
					<span>{label}<span class="sr-only">{text.access.of(person.name)}</span></span>
				</Button>
			{/each}
		</div>
	{/if}
</li>
