<!-- The form for a new Project: its name and its repository. -->
<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { testGithub } from '#lib/api/github.js';
	import { type ProjectResult, addProject } from '#lib/api/projects.js';
	import { FIELD } from '#lib/panel/field.js';
	import RunningBand from '#lib/panel/RunningBand.svelte';
	import { getSession } from '#lib/session.svelte.js';
	import { githubReasonInWords, text } from '#lib/text.js';
	import { Button } from '#lib/ui/button/index.js';
	import GithubFailure from './GithubFailure.svelte';
	import ProjectColumns from './ProjectColumns.svelte';
	import { getProjectList } from './project-list.svelte.js';

	const session = getSession();
	const list = getProjectList();
	const id = $props.id();
	const words = text.projects.add;
	let name = $state('');
	let repository = $state('');
	/** The repositories that the App reaches. The field also works without them. */
	let suggestions = $state.raw<string[]>([]);
	let isAdding = $state(false);
	let failure = $state.raw<{ sentence: string; leadsToSettings: boolean }>();
	let isAlive = true;

	onMount(() => {
		suggest();
		return () => (isAlive = false);
	});

	async function suggest() {
		const answer = await testGithub();
		if (answer && 'data' in answer) suggestions = answer.data.repositories;
		else await session.heed(answer?.refusal);
	}

	async function add(event: SubmitEvent) {
		event.preventDefault();
		if (isAdding) return;
		isAdding = true;
		failure = undefined;
		const answer = await addProject({ name, repository });
		const result = answer && 'data' in answer ? answer.data : undefined;
		const refusal = answer && 'refusal' in answer ? answer.refusal : undefined;
		if (result?.project) list.update(result.project);
		// Another person, or an answer that got lost, can be the cause of the second one.
		if (result?.project || refusal === 'repository_taken') list.load();
		await session.heed(refusal);
		if (!isAlive) return;
		if (result?.project) return open(result.project.id);
		isAdding = false;
		failure = result ? failureOf(result) : refusalInWords(refusal);
	}

	async function open(project: string) {
		await goto(resolve('/projects/[project_id]/overview', { project_id: project }), {
			reset: false
		});
		await tick();
		document.getElementById('detail-title')?.focus();
	}

	const failureOf = ({ reason, status }: ProjectResult) => ({
		sentence: reason ? githubReasonInWords(reason, status) : words.failed,
		leadsToSettings: reason === 'repository_not_reached'
	});

	const refusalInWords = (refusal = '') => {
		const isNotConnected = refusal === 'not_connected';
		const sentence = isNotConnected ? text.projects.notConnected : words.refusals[refusal];
		return { sentence: sentence ?? words.failed, leadsToSettings: isNotConnected };
	};
</script>

<ProjectColumns address="new" detailTitle={words.title}>
	<p class="mt-2.5 max-w-[58ch] text-text-2">{words.detail}</p>
	<form onsubmit={add} class="mt-6 grid gap-5">
		<label class="min-w-0">
			<span class="text-label">{words.name}</span>
			<input bind:value={name} required autocomplete="off" class={[FIELD, 'w-md']} />
		</label>
		<div class="min-w-0">
			<label>
				<span class="text-label">{words.repository}</span>
				<input
					bind:value={repository}
					required
					list="{id}-repositories"
					autocapitalize="none"
					autocomplete="off"
					spellcheck="false"
					aria-describedby="{id}-repository"
					class={[FIELD, 'w-md']}
				/>
			</label>
			<datalist id="{id}-repositories">
				{#each suggestions as suggestion, position (position)}
					<option value={suggestion}></option>
				{/each}
			</datalist>
			<p id="{id}-repository" class="mt-2 text-second-line text-text-2">{words.repositoryHint}</p>
		</div>
		<div class="flex flex-wrap items-center gap-3">
			<Button type="submit" aria-disabled={isAdding}>
				{isAdding ? words.adding : words.submit}
			</Button>
			<div role="status" class={['text-second-line', isAdding && 'basis-full']}>
				{#if isAdding}<RunningBand sentence={words.running} />{/if}
			</div>
			{#if failure}<GithubFailure {...failure} />{/if}
		</div>
	</form>
</ProjectColumns>
