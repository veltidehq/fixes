<!-- The connected App: where it is, whose it is, and who connected it. -->
<script lang="ts">
	import type { GithubConnection } from '#lib/api/github.js';
	import { momentInWords, text } from '#lib/text.js';
	import GithubTest from './GithubTest.svelte';

	let { connection }: { connection: GithubConnection } = $props();
	const words = text.github.app;
</script>

<dl class="border-b border-rule">
	<div class="border-t border-rule py-3.5">
		<dt class="text-second-line text-text-2">{words.address}</dt>
		<dd class="mt-1 wrap-anywhere">{connection.address}</dd>
	</div>
	<div class="border-t border-rule py-3.5">
		<dt class="text-second-line text-text-2">{words.name}</dt>
		<dd class="mt-1 wrap-anywhere">
			<!-- The server permits only a page of the GitHub server at `address`. -->
			<a
				href={connection.app_url}
				rel="external"
				class="rounded-sm font-medium text-forest-ink underline underline-offset-3"
			>
				{connection.app_name}
			</a>
		</dd>
	</div>
	<div class="border-t border-rule py-3.5">
		<dt class="text-second-line text-text-2">{words.owner}</dt>
		<dd class="mt-1 wrap-anywhere">{connection.owner}</dd>
	</div>
</dl>
<p class="mt-3 text-second-line wrap-anywhere text-text-2">
	{words.connected(momentInWords(connection.connected_at), connection.connected_by)}
</p>
{#if connection.is_key_usable}
	<GithubTest
		installAddress="{connection.app_url}/installations/new"
		connectedAt={connection.connected_at}
	/>
{:else}
	<p class="mt-5 max-w-[58ch] rounded-md bg-clay-wash px-4 py-3">{words.keyNotUsable}</p>
{/if}
