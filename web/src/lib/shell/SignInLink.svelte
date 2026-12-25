<!-- The link that starts the sign-in and returns to this page. -->
<script lang="ts">
	import { cn } from '#lib/cn.js';
	import { buttonVariants } from '#lib/ui/button/index.js';

	let { returnTo, label }: { returnTo: string; label: string } = $props();
	const query = $derived(new URLSearchParams({ return_to: returnTo }));
</script>

<!-- `external`: the server has this address, not the interface, so the browser must load it. -->
<a href="/sign-in?{query}" rel="external" class={cn(buttonVariants(), 'mt-6')}>{label}</a>
