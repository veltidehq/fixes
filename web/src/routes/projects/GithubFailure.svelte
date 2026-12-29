<!-- An alert about GitHub, with the way to its settings when an Admin can repair the cause there. -->
<script lang="ts">
	import { resolve } from '$app/paths';
	import { getSession } from '#lib/session.svelte.js';
	import { text } from '#lib/text.js';

	let { sentence, leadsToSettings }: { sentence: string; leadsToSettings: boolean } = $props();
	const session = getSession();
</script>

<div class="max-w-[58ch] rounded-md bg-clay-wash px-4 py-3">
	<p role="alert">{sentence}</p>
	{#if leadsToSettings && session.isAdmin}
		<a
			href={resolve('/settings/github')}
			class="mt-2 inline-block rounded-sm font-medium text-forest-ink underline underline-offset-3"
		>
			{text.projects.openGithub}
		</a>
	{/if}
</div>
