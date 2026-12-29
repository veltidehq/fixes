<!-- The Overview of a Project: what is still missing, the connection and the limits. A Viewer only reads them. -->
<script lang="ts">
	import LoadedPart from '#lib/panel/LoadedPart.svelte';
	import { getSession } from '#lib/session.svelte.js';
	import { text } from '#lib/text.js';
	import LimitsForm from './LimitsForm.svelte';
	import LimitsInWords from './LimitsInWords.svelte';
	import ProjectRepository from './ProjectRepository.svelte';
	import ProjectTest from './ProjectTest.svelte';
	import { getOpenProject } from './open-project.svelte.js';

	const open = getOpenProject();
	const session = getSession();
	const { overview: words, connection } = text.projects;
	const project = $derived(open.data);
	const canMaintain = $derived(session.canMaintain(open.id));
	let isLoading = $state(true);
</script>

<p role="status" class="sr-only">{isLoading ? words.loading : ''}</p>
{#if project && !project.limits}
	<p class="mt-5 max-w-[58ch] rounded-md bg-paper px-4 py-3">
		{canMaintain ? words.noLimits : words.noLimitsYet}
	</p>
{/if}
<LoadedPart
	title={connection.title}
	detail={connection.detail}
	failed={words.failed}
	rows={3}
	ask={() => open.load()}
	bind:isLoading
>
	{#if project}
		<ProjectRepository {project} />
		{#if canMaintain}
			<ProjectTest />
			<LimitsForm
				{project}
				onchange={(part) => open.change(part)}
				onnotfound={() => open.askAgain()}
			/>
		{:else}
			<LimitsInWords {project} />
		{/if}
	{/if}
</LoadedPart>
