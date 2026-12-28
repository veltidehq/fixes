<!-- One row in the list column, with a link to its detail. -->
<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Path } from '$app/types';

	interface Props {
		path: Path;
		title: string;
		secondLine: string;
		thirdLine?: string;
		isSelected: boolean;
	}
	let { path, title, secondLine, thirdLine, isSelected }: Props = $props();
</script>

<a
	href={resolve(path)}
	aria-current={isSelected ? 'true' : undefined}
	class="group relative block px-list-gutter py-row-y -outline-offset-4 duration-160 before:absolute before:inset-x-list-gutter before:top-0 before:border-t before:border-rule hover:bg-row-hover motion-safe:transition-colors lg:aria-[current]:bg-forest lg:aria-[current]:text-on-forest lg:aria-[current]:outline-lime lg:aria-[current]:before:hidden"
>
	<span class="block text-row-title wrap-anywhere">{title}</span>
	{#each [secondLine, thirdLine] as line, position (position)}
		{#if line}
			<span
				class="mt-1 block text-second-line wrap-anywhere text-text-2 lg:group-aria-[current]:text-sage"
			>
				{line}
			</span>
		{/if}
	{/each}
</a>
