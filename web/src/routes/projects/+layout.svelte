<!-- Keeps the list of Projects while the person goes from one of its pages to the other. -->
<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { page } from '$app/state';
	import { getServerStatus } from '#lib/server-status.svelte.js';
	import { getSession } from '#lib/session.svelte.js';
	import { ProjectList, setProjectList } from './project-list.svelte.js';

	let { children } = $props();
	const session = getSession();
	const list = setProjectList(new ProjectList(session, getServerStatus()));
	/** Only the address of the list names a page. On each other address, the list keeps its place. */
	const wanted = $derived(
		page.route.id === '/projects' ? page.url.searchParams.get('cursor') : undefined
	);
	/** A text, so that a new answer with the same Projects loads nothing again. */
	const visible = $derived(session.visibleProjects);

	$effect(() => {
		const [cursor, projects] = [wanted, visible];
		untrack(() => {
			// Without a role, the page asks for nothing.
			if (projects === undefined) list.forget();
			else list.open(cursor === undefined ? (list.cursor ?? null) : cursor, projects);
		});
	});

	onMount(() => () => list.close());
</script>

{@render children()}
