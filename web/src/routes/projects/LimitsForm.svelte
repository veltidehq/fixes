<!-- The limits of a Project: the number of Runs at one time and the time for each Run. -->
<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { type Project, saveProjectLimits } from '#lib/api/projects.js';
	import { FIELD } from '#lib/panel/field.js';
	import { getSession } from '#lib/session.svelte.js';
	import { text } from '#lib/text.js';
	import { Button } from '#lib/ui/button/index.js';

	interface Props {
		project: Project;
		onchange: (part: Partial<Project>) => void;
		/** Asks again whether the person still has access. If not, this part goes away. */
		onnotfound: () => Promise<unknown>;
	}
	let { project, onchange, onnotfound }: Props = $props();
	const session = getSession();
	const id = $props.id();
	const words = text.projects.limits;
	const saved = untrack(() => project.limits);
	/** Without a default. An empty number field has no value. */
	let runs = $state<number | null | undefined>(saved?.runs_at_one_time);
	let minutes = $state<number | null | undefined>(saved ? saved.run_time_seconds / 60 : undefined);
	let isSaving = $state(false);
	let news = $state('');
	let failure = $state('');
	/** Counts the changes of the fields, so that "Saved." is never beside other values. */
	let edits = 0;
	let isAlive = true;

	onMount(() => () => (isAlive = false));

	function forgetResult() {
		news = failure = '';
	}

	function edit() {
		edits += 1;
		forgetResult();
	}

	async function save(event: SubmitEvent) {
		event.preventDefault();
		// The browser asks for each empty field before this.
		if (isSaving || !runs || !minutes) return;
		isSaving = true;
		forgetResult();
		const sent = edits;
		const limits = { runs_at_one_time: runs, run_time_seconds: minutes * 60 };
		const answer = await saveProjectLimits(project.id, limits);
		const refusal = answer && 'refusal' in answer ? answer.refusal : undefined;
		if (answer && 'data' in answer) onchange({ limits: answer.data.limits });
		await session.heed(refusal);
		if (isAlive && refusal === 'not_found') await onnotfound();
		if (!isAlive) return;
		isSaving = false;
		if (sent !== edits) return;
		if (answer && 'data' in answer) news = words.saved;
		else failure = refusal === 'invalid_request' ? words.invalid : words.notSaved;
	}
</script>

<h3 class="mt-9 text-cell-heading">{words.title}</h3>
<p class="mt-2 mb-5 max-w-[58ch] text-second-line text-text-2">{words.detail}</p>
<form onsubmit={save} oninput={edit} class="grid gap-5">
	<div class="min-w-0">
		<label>
			<span class="text-label">{words.runs}</span>
			<input
				type="number"
				bind:value={runs}
				required
				min="1"
				max="100"
				step="1"
				aria-describedby="{id}-runs"
				class={[FIELD, 'w-32']}
			/>
		</label>
		<p id="{id}-runs" class="mt-2 text-second-line text-text-2">{words.runsHint}</p>
	</div>
	<div class="min-w-0">
		<label>
			<span class="text-label">{words.minutes}</span>
			<input
				type="number"
				bind:value={minutes}
				required
				min="1"
				max="1440"
				step="1"
				aria-describedby="{id}-minutes"
				class={[FIELD, 'w-32']}
			/>
		</label>
		<p id="{id}-minutes" class="mt-2 text-second-line text-text-2">{words.minutesHint}</p>
	</div>
	<div class="flex flex-wrap items-center gap-3">
		<Button type="submit" aria-disabled={isSaving}>{isSaving ? words.saving : words.save}</Button>
		<div role="status" class="text-second-line">
			{#if news}<p>{news}</p>{/if}
		</div>
		{#if failure}
			<p role="alert" class="max-w-[58ch] rounded-md bg-clay-wash px-4 py-3">{failure}</p>
		{/if}
	</div>
</form>
