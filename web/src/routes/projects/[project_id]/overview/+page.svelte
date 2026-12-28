<!-- The address of the Overview of a Project. -->
<script lang="ts">
	import { page } from '$app/state';
	import { text } from '#lib/text.js';
	import AdminProjects from '../../AdminProjects.svelte';
	import ProjectOverview from '../../ProjectOverview.svelte';

	const id = $derived(page.params.project_id ?? '');
</script>

<AdminProjects address="overview" title={text.projects.overview.title}>
	<!-- Each Project has a page of its own, so an answer about an earlier one cannot come into this one. -->
	{#key id}
		<ProjectOverview {id} />
	{/key}
</AdminProjects>
