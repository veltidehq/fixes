<!-- The page after a sign-in that failed, with the cause. -->
<script lang="ts">
	import { page } from '$app/state';
	import OutsidePage from '#lib/shell/OutsidePage.svelte';
	import SignInLink from '#lib/shell/SignInLink.svelte';
	import { text } from '#lib/text.js';

	const { title, reasons, otherReason, tryAgain } = text.signInFailed;
	const reason = $derived(page.url.searchParams.get('reason') ?? '');
	const sentence = $derived(new Map(Object.entries(reasons)).get(reason) ?? otherReason);
</script>

<OutsidePage {title}>
	<p class="mt-3">{sentence}</p>
	<SignInLink returnTo={page.url.searchParams.get('return_to') ?? '/'} label={tryAgain} />
</OutsidePage>
