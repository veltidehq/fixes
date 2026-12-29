<!-- The repository of a Project, and when GitHub worked or failed for it. -->
<script lang="ts">
	import type { Project } from '#lib/api/projects.js';
	import { connectionInWords, text } from '#lib/text.js';

	let { project }: { project: Project } = $props();
</script>

<dl class="border-b border-rule">
	<div class="border-t border-rule py-3.5">
		<dt class="text-second-line text-text-2">{text.projects.add.repository}</dt>
		<dd class="mt-1 wrap-anywhere">
			<!-- The server makes it from the address of the App and a name with only the signs of a name. -->
			<a
				href={project.repository_url}
				rel="external"
				class="rounded-sm font-medium text-forest-ink underline underline-offset-3"
			>
				{project.repository}
			</a>
		</dd>
	</div>
</dl>
<p class="mt-3 text-second-line text-text-2">{connectionInWords(project.connection)}</p>
