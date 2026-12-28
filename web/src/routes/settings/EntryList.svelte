<!-- One page of entries of the audit record. -->
<script lang="ts">
	import type { AuditAction, AuditEntry, AuditPage, Party } from '#lib/api/client.js';
	import PartLink from '#lib/panel/PartLink.svelte';
	import { momentInWords, text } from '#lib/text.js';

	interface Props {
		list: AuditPage;
		isFirstPage: boolean;
		/** The filter in the address, which each page keeps. */
		query: string;
	}
	let { list, isFirstPage, query }: Props = $props();
	const { actions, unknownAction, clear, noEmail, person: personInWords } = text.auditRecord;
	const { none, noMatch, by, byRun, ofProject, pages, firstPage, nextPage } =
		text.auditRecord.entries;
	const link = { path: 'settings/audit-record', part: 'entries' } as const;
	const words = ({ name, email }: Party) => personInWords(name, email ?? noEmail);

	/** The object, then the Project. A Project that is the object itself is there one time. */
	function linesOf({ subject, project }: AuditEntry): string[] {
		const isProject = subject?.kind === 'project';
		const object = subject?.kind === 'person' ? words(subject) : subject?.name;
		return [
			...(object !== undefined && !isProject ? [object] : []),
			...(project ? [ofProject(project.name)] : [])
		];
	}

	/** The server gives a person or a Run. */
	const doerOf = ({ person, run }: AuditEntry) =>
		person ? by(words(person)) : byRun(run?.id ?? '');

	/** An old tab can get an action of a newer server. */
	const actionInWords = (action: string) =>
		Object.hasOwn(actions, action) ? actions[action as AuditAction] : unknownAction;

	const queryOfPage = (cursor: string) =>
		`${query && `${query}&`}${new URLSearchParams({ cursor })}`;
</script>

{#if list.audit_entries.length > 0}
	<!-- Safari takes the list role from a list without markers, and a screen reader then names no list. -->
	<ul role="list" class="border-b border-rule">
		{#each list.audit_entries as entry (entry.id)}
			<li class="border-t border-rule py-row-y">
				<div class="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-1">
					<p class="text-row-title">{actionInWords(entry.action)}</p>
					<time datetime={entry.created_at} class="text-second-line text-text-2">
						{momentInWords(entry.created_at)}
					</time>
				</div>
				{#each linesOf(entry) as line, position (position)}
					<p class="mt-1 text-second-line wrap-anywhere">{line}</p>
				{/each}
				<p class="mt-1 text-second-line wrap-anywhere text-text-2">{doerOf(entry)}</p>
			</li>
		{/each}
	</ul>
{:else if list.people.length === 0 && list.projects.length === 0}
	<p>{none}</p>
{:else}
	<p class="flex flex-wrap gap-x-6 gap-y-3">
		{noMatch}
		<PartLink {...link} label={clear} />
	</p>
{/if}
{#if !isFirstPage || list.next_cursor !== null}
	<nav aria-label={pages} class="mt-5 flex flex-wrap gap-x-6 gap-y-3">
		{#if !isFirstPage}
			<PartLink {...link} {query} label={firstPage} />
		{/if}
		{#if list.next_cursor !== null}
			<PartLink {...link} query={queryOfPage(list.next_cursor)} label={nextPage} />
		{/if}
	</nav>
{/if}
