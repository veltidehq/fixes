<!-- The menu with the person, the role and Sign out. -->
<script lang="ts">
	import type { Me } from '#lib/api/client.js';
	import { text } from '#lib/text.js';
	import * as DropdownMenu from '#lib/ui/dropdown-menu/index.js';

	let { person, onsignout }: { person: Me; onsignout: () => void } = $props();
	const role = $derived.by(() => {
		if (person.is_admin) return text.userMenu.admin;
		return person.project_roles.length > 0 ? text.userMenu.inProjects : text.userMenu.noRole;
	});
	const initials = $derived.by(() => {
		const words = person.name.split(/\s+/).filter(Boolean);
		const letters = [words[0], words.length > 1 ? words.at(-1) : undefined];
		return letters.map((word) => [...(word ?? '')][0] ?? '').join('');
	});
</script>

<DropdownMenu.Root>
	<DropdownMenu.Trigger
		class="mt-auto flex w-full cursor-pointer items-center gap-3 px-4 py-5 text-left -outline-offset-4 outline-lime duration-160 hover:bg-ink-2 motion-safe:transition-colors xl:px-7"
	>
		<span
			aria-hidden="true"
			class="grid size-10 shrink-0 place-items-center rounded-pill bg-linear-135 from-forest-3 to-forest text-label text-on-forest uppercase"
		>
			{initials}
		</span>
		<span class="min-w-0 max-xl:sr-only">
			<span class="block truncate text-on-ink">{person.name}</span>
			<span class="block text-meta text-side-muted">{role}</span>
		</span>
	</DropdownMenu.Trigger>
	<DropdownMenu.Content side="top" align="start">
		<DropdownMenu.Label>
			<span class="block truncate font-medium text-text">{person.name}</span>
			{#if person.email && person.email !== person.name}
				<span class="block truncate">{person.email}</span>
			{/if}
			<span class="block">{role}</span>
		</DropdownMenu.Label>
		<DropdownMenu.Item onSelect={onsignout}>{text.userMenu.signOut}</DropdownMenu.Item>
	</DropdownMenu.Content>
</DropdownMenu.Root>
