<script lang="ts">
	import { page } from '$app/state';
	import { getSignInSettings, listPeople } from '#lib/api/client.js';
	import { text } from '#lib/text.js';
	import LoadedPart from './LoadedPart.svelte';
	import PeopleList from './PeopleList.svelte';
	import PeoplePageLink from './PeoplePageLink.svelte';
	import SettingsColumns from './SettingsColumns.svelte';

	const { signIn, people, loading } = text.access;
	const cursor = $derived(page.url.searchParams.get('cursor'));
	let areSettingsLoading = $state(true);
	let arePeopleLoading = $state(true);
	let news = $state('');

	function askForPeople() {
		news = '';
		return listPeople(cursor);
	}

	/** Each value with its setting, so that the Admin knows what to change. */
	const settings = [
		{ field: 'issuer', setting: 'FIXES_OIDC_ISSUER' },
		{ field: 'client_id', setting: 'FIXES_OIDC_CLIENT_ID' },
		{ field: 'redirect_url', setting: 'FIXES_URL + /sign-in/callback' },
		{ field: 'first_admin', setting: 'FIXES_FIRST_ADMIN' }
	] as const;
</script>

<SettingsColumns panel="access" isDetailAddress>
	<p class="mt-2.5 text-text-2">{text.access.detail}</p>
	<p role="status" class="sr-only">{areSettingsLoading || arePeopleLoading ? loading : news}</p>

	<LoadedPart
		title={signIn.title}
		detail={signIn.detail}
		failed={signIn.failed}
		rows={settings.length}
		ask={getSignInSettings}
		bind:isLoading={areSettingsLoading}
	>
		{#snippet children(values)}
			<dl class="border-b border-rule">
				{#each settings as { field, setting } (field)}
					<div class="border-t border-rule py-3.5">
						<dt class="flex flex-wrap items-baseline gap-x-3 text-second-line text-text-2">
							{signIn[field]}
							<span class="font-mono text-mono-small wrap-anywhere">{setting}</span>
						</dt>
						<dd class="mt-1 wrap-anywhere">{values[field]}</dd>
					</div>
				{/each}
			</dl>
		{/snippet}
	</LoadedPart>

	<!-- Each page has a part of its own, so an answer to an earlier page cannot replace the open one. -->
	{#key cursor}
		<LoadedPart
			id="people"
			title={people.title}
			detail={people.detail}
			failed={people.failed}
			rows={3}
			ask={askForPeople}
			bind:isLoading={arePeopleLoading}
			givesTime
		>
			{#snippet children(list)}
				<PeopleList {list} isFirstPage={cursor === null} onchange={(said) => (news = said)} />
			{/snippet}
			{#snippet invalid()}
				<PeoplePageLink cursor={null} />
			{/snippet}
		</LoadedPart>
	{/key}
</SettingsColumns>
