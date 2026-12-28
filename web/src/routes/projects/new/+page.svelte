<!-- The address of the form for a new Project. -->
<script lang="ts">
	import { text } from '#lib/text.js';
	import AddProject from '../AddProject.svelte';
	import AdminProjects from '../AdminProjects.svelte';
</script>

<AdminProjects address="new" title={text.projects.add.title}>
	<AddProject />
</AdminProjects>
