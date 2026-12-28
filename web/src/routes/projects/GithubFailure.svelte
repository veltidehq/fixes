<!-- An alert about GitHub, with the way to its settings when a person can repair the cause there. -->
<script lang="ts">
	import { resolve } from '$app/paths';
	import { text } from '#lib/text.js';

	let { sentence, leadsToSettings }: { sentence: string; leadsToSettings: boolean } = $props();
</script>

<div class="max-w-[58ch] rounded-md bg-clay-wash px-4 py-3">
	<p role="alert">{sentence}</p>
	{#if leadsToSettings}
		<a
			href={resolve('/settings/github')}
			class="mt-2 inline-block rounded-sm font-medium text-forest-ink underline underline-offset-3"
		>
			{text.projects.openGithub}
		</a>
	{/if}
</div>
