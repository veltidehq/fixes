<!-- The band while something runs that can take many seconds. A status around it makes a screen reader say it. -->
<script lang="ts">
	let { sentence }: { sentence: string } = $props();
</script>

<div class="rounded-sm bg-paper px-4 py-3">
	<p>{sentence}</p>
	<div aria-hidden="true" class="mt-2.5 h-1 overflow-hidden rounded-pill bg-forest-wash">
		<div class="h-full w-1/3 bg-forest-ink motion-safe:animate-pulse"></div>
	</div>
</div>
