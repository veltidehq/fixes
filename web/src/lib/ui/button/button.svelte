<!-- The button, from shadcn-svelte with our tokens. -->
<script lang="ts" module>
	import type { HTMLButtonAttributes } from 'svelte/elements';
	import { type VariantProps, tv } from 'tailwind-variants';
	import { cn, type WithElementRef } from '#lib/cn.js';

	// NOTE: `cn` merges the classes. The merge of tv does not know our type sizes and drops them.
	export const buttonVariants = tv(
		{
			base: "inline-flex h-button shrink-0 cursor-pointer items-center justify-center gap-2 rounded-sm px-4 text-button-label whitespace-nowrap uppercase duration-160 select-none disabled:pointer-events-none disabled:opacity-50 motion-safe:transition-colors [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
			variants: {
				variant: {
					default: 'bg-primary text-primary-foreground hover:bg-lime-hover',
					secondary: 'bg-secondary text-secondary-foreground hover:bg-chip-hover'
				}
			},
			defaultVariants: { variant: 'default' }
		},
		{ twMerge: false }
	);

	type ButtonProps = WithElementRef<HTMLButtonAttributes> & VariantProps<typeof buttonVariants>;
</script>

<script lang="ts">
	let {
		class: className,
		variant = 'default',
		ref = $bindable(null),
		type = 'button',
		children,
		...restProps
	}: ButtonProps = $props();
</script>

<button
	bind:this={ref}
	data-slot="button"
	class={cn(buttonVariants({ variant }), className)}
	{type}
	{...restProps}
>
	{@render children?.()}
</button>
