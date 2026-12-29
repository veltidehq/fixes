<!-- The Overview of a Viewer: why the last connection test failed, and the limits as text. -->
<script lang="ts">
	import type { Project } from '#lib/api/projects.js';
	import { githubReasonInWords, text } from '#lib/text.js';

	let { project }: { project: Project } = $props();
	const words = text.projects.limits;
	const { reason, status } = $derived(project.connection);
</script>

{#if reason !== null}
	<p class="mt-3 max-w-[58ch] rounded-md bg-clay-wash px-4 py-3">
		{githubReasonInWords(reason, status)}
	</p>
{/if}
{#if project.limits}
	<h3 class="mt-9 mb-5 text-cell-heading">{words.title}</h3>
	<dl class="border-b border-rule">
		{#each [[words.runs, project.limits.runs_at_one_time], [words.minutes, project.limits.run_time_seconds / 60]] as [name, value] (name)}
			<div class="border-t border-rule py-3.5">
				<dt class="text-second-line text-text-2">{name}</dt>
				<dd class="mt-1">{value}</dd>
			</div>
		{/each}
	</dl>
{/if}
