<!-- The Overview of a Project: what is still missing, the connection and the limits. -->
<script lang="ts">
	import { type Project, getProject } from '#lib/api/projects.js';
	import LoadedPart from '#lib/panel/LoadedPart.svelte';
	import { getSession } from '#lib/session.svelte.js';
	import ErrorPage from '#lib/shell/ErrorPage.svelte';
	import { text } from '#lib/text.js';
	import LimitsForm from './LimitsForm.svelte';
	import ProjectColumns from './ProjectColumns.svelte';
	import ProjectTest from './ProjectTest.svelte';
	import { getProjectList } from './project-list.svelte.js';

	let { id }: { id: string } = $props();
	const session = getSession();
	const list = getProjectList();
	const { overview: words, connection } = text.projects;
	let project = $state.raw<Project>();
	let isLoading = $state(true);
	/** The Project does not exist, or the person has no access to it. The server does not say which. */
	let isGone = $state(false);
	const title = $derived(project?.name ?? list.find(id)?.name ?? words.title);

	async function load() {
		const answer = await getProject(id);
		if (answer && 'data' in answer) {
			project = answer.data;
			list.update(answer.data);
		} else if (answer?.refusal === 'not_found') {
			await leave();
		}
		return answer;
	}

	/** Without the role, each answer is `not_found`. So the page also asks who uses it. */
	async function leave() {
		await session.ask();
		isGone = true;
	}

	/** Takes only the part that an answer is about, because a test and a save can overlap. */
	function change(part: Partial<Project>) {
		if (!project) return;
		project = { ...project, ...part };
		list.update(project);
	}
</script>

{#if isGone}
	<ErrorPage words={text.notFound} takesFocus />
{:else}
	<ProjectColumns address="overview" selected={id} detailTitle={title}>
		<p role="status" class="sr-only">{isLoading ? words.loading : ''}</p>
		{#if project && !project.limits}
			<p class="mt-5 max-w-[58ch] rounded-md bg-paper px-4 py-3">{words.noLimits}</p>
		{/if}
		<LoadedPart
			title={connection.title}
			detail={connection.detail}
			failed={words.failed}
			rows={3}
			ask={load}
			bind:isLoading
		>
			{#if project}
				<ProjectTest {project} onchange={change} onnotfound={leave} />
				<LimitsForm {project} onchange={change} onnotfound={leave} />
			{/if}
		</LoadedPart>
	</ProjectColumns>
{/if}
