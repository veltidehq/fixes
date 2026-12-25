<!-- A choice between a few options, in one row. -->
<script lang="ts" generics="T extends string">
	interface Props {
		legend: string;
		options: { value: T; label: string }[];
		value: T;
		onchange: (value: T) => void;
	}
	let { legend, options, value, onchange }: Props = $props();
	const name = $props.id();
</script>

<fieldset>
	<legend class="text-cell-heading">{legend}</legend>
	<div class="mt-3 inline-flex gap-0.5 rounded-md border border-rule bg-canvas p-[3px]">
		{#each options as option (option.value)}
			<label
				class="relative flex h-7 items-center rounded-sm px-3.5 text-button-label text-text-2 uppercase outline-offset-2 outline-focus duration-160 hover:bg-chip hover:text-text has-checked:bg-forest has-checked:text-on-forest has-focus-visible:outline-2 motion-safe:transition-colors"
			>
				<input
					type="radio"
					class="absolute inset-0 cursor-pointer opacity-0"
					{name}
					value={option.value}
					checked={option.value === value}
					onchange={() => onchange(option.value)}
				/>
				{option.label}
			</label>
		{/each}
	</div>
</fieldset>
