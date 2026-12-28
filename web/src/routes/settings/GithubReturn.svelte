<!-- The page to which GitHub sends the person back with a code. It leads to the panel GitHub. -->
<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { connectGithubApp, getGithubSettings } from '#lib/api/github.js';
	import RunningBand from '#lib/panel/RunningBand.svelte';
	import { getSession } from '#lib/session.svelte.js';
	import { githubReasonInWords, text } from '#lib/text.js';
	import { Button } from '#lib/ui/button/index.js';
	import { REPLACED } from './GithubForm.svelte';
	import SettingsColumns from './SettingsColumns.svelte';

	const PANEL = '/settings/github';
	/** GitHub already made the App, and it gives the private key only one time. */
	const AFTER_THE_CODE = ['answer_not_readable', 'permissions_missing', 'not_saved'];

	const session = getSession();
	const words = text.github.return;
	const { tryAgain, trying, startAgain } = text.github;
	/** NOTE: only in the memory of the page, because anybody can get the private key with the code. */
	const code = page.url.searchParams.get('code');
	const githubState = page.url.searchParams.get('state');
	let isWaiting = $state(Boolean(code && githubState));
	let failure = $state('');
	let failures = $state(0);
	let canTryAgain = $state(false);
	let isAlive = true;

	onMount(() => {
		if (code && githubState) send(code, githubState);
		else open(PANEL);
		return () => (isAlive = false);
	});

	/** Takes the place of the address with the code. NOTE: `replaceState` of SvelteKit would keep that address. */
	const open = (path: typeof PANEL | '/settings/github/registered') =>
		goto(resolve(path), { replaceState: true, reset: false });

	async function openPanel() {
		await open(PANEL);
		await tick();
		document.getElementById('detail-title')?.focus();
	}

	async function send(code: string, state: string) {
		isWaiting = true;
		const answer = await connectGithubApp({ code, state });
		const refusal = answer && 'refusal' in answer ? answer.refusal : undefined;
		if (!isAlive) return;
		const result = answer && 'data' in answer ? answer.data : undefined;
		if (result?.reason === null) return openPanel();
		// After `signed_out`, the address keeps the code, so that the sign-in can come back to it.
		if (page.url.search && refusal !== 'signed_out') await open('/settings/github/registered');
		await session.heed(refusal);
		// An earlier request with this code, for example from before a reload, perhaps connected the App.
		if (refusal === 'registration_unknown' && (await hasApp())) {
			if (isAlive) await openPanel();
			return;
		}
		if (!isAlive) return;
		isWaiting = false;
		failures += 1;
		if (result) {
			const isTooLate = AFTER_THE_CODE.includes(result.reason ?? '');
			const reason = githubReasonInWords(result.reason, result.status);
			canTryAgain = !isTooLate;
			failure = isTooLate ? `${reason} ${words.deleteApp}` : reason;
		} else {
			const refused = words.refusals[refusal ?? ''];
			canTryAgain = refused === undefined;
			failure = refused ?? words.notConfirmed;
		}
	}

	async function hasApp(): Promise<boolean> {
		const answer = await getGithubSettings();
		const app = answer && 'data' in answer ? answer.data.connection : null;
		// The App of this code has a usable key, and it is not the one that the registration replaces.
		return Boolean(app?.is_key_usable && app.connected_at !== sessionStorage.getItem(REPLACED));
	}

	function sendAgain() {
		if (!isWaiting && code && githubState) send(code, githubState);
	}
</script>

<SettingsColumns panel="github" isDetailAddress>
	<div role="status" class="mt-5 max-w-[58ch] text-second-line">
		{#if isWaiting}<RunningBand sentence={words.running} />{/if}
	</div>
	{#if failure}
		<div class="mt-5 flex flex-wrap items-center gap-3">
			<!-- A new element makes a screen reader say the sentence again after a try that failed. -->
			{#key failures}
				{#if !isWaiting}
					<p role="alert" class="max-w-[58ch] rounded-md bg-clay-wash px-4 py-3">{failure}</p>
				{/if}
			{/key}
			{#if canTryAgain}
				<Button variant="secondary" aria-disabled={isWaiting} onclick={sendAgain}>
					{isWaiting ? trying : tryAgain}
				</Button>
			{:else}
				<a
					href={resolve(PANEL)}
					class="rounded-sm font-medium text-forest-ink underline underline-offset-3"
				>
					{startAgain}
				</a>
			{/if}
		</div>
	{/if}
</SettingsColumns>
