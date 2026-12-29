// Answers of a pretend server for the audit record, for the browser tests.
import type { Route } from '@playwright/test';
import type { AuditEntry, AuditPage, AuditProject, AuditSubject, Party } from './lib/api/client';

type Answer = (route: Route) => Promise<void>;
/** An entry with any action: an old tab can get one that it does not know. */
export type SentEntry = Omit<AuditEntry, 'action'> & { action: string };
/** The parameters of one question, as the page sent them. */
export type Question = Record<string, string>;

export const ENTRIES_PATH = '/api/v1/audit-entries';
export const EXPORT_PATH = '/api/v1/audit-entries/export';
export const FILE_NAME = 'fixes-audit-record.csv';
export const EXPORT_LIMIT = 50_000;
const PAGE_SIZE = 25;
const ACTIONS = [
	'first_admin_named',
	'role_given',
	'role_taken',
	'model_changed',
	'model_key_saved',
	'github_app_connected',
	'github_private_key_saved',
	'github_webhook_secret_saved',
	'project_added',
	'project_limits_changed',
	'maintainer_role_given',
	'viewer_role_given',
	'project_role_taken',
	'approver_named',
	'approver_removed'
];
const FILTER = ['person_id', 'project_id', 'action', 'from', 'until'];
const UUID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;
/** RFC 3339 with an offset, which the real server needs to know the moment. */
const TIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:\d{2})$/;
const HEADER = [
	'id',
	'created_at',
	'action',
	'person_id',
	'person_name',
	'person_email',
	'subject_id',
	'subject_name',
	'subject_email',
	'run_id',
	'subject_kind',
	'project_id',
	'project_name'
];
/** A cursor has signs that an address must encode, as a real one can have. */
const cursorAfter = (rows: number) => `${rows}+/=`;

// The same people as `people` in built-interface, which this file cannot import without a circle.
export const parties = {
	ada: {
		id: '019b4f2a-7c1e-7d3a-9a55-0d1c6f3b8e21',
		name: 'Ada Lovelace',
		email: 'ada@example.com'
	},
	grace: {
		id: '019b4f2a-9d40-7b12-8c07-5e2a4b6d9f33',
		name: 'Grace Hopper',
		email: 'grace@example.com'
	},
	hedy: { id: '019b4f2b-1c55-7e04-b6a1-3f9d2c7e5a10', name: 'Hedy Lamarr', email: null }
} satisfies Record<string, Party>;

const { ada, grace, hedy } = parties;
/** A person as the object of an entry. */
export const asSubject = (person: Party): AuditSubject => ({ kind: 'person', ...person });
/** What an entry of a person about the install has. */
const ofInstall = { run: null, subject: null, project: null };
/** The entries of each test at its start, the oldest first. A time has 6 digits after the second, as the real server sends it. */
export const auditEntries = {
	firstAdmin: {
		id: '019b5000-0000-7000-8000-000000000001',
		created_at: '2026-12-22T08:05:00.000000Z',
		action: 'first_admin_named',
		person: ada,
		...ofInstall,
		subject: asSubject(ada)
	},
	given: {
		id: '019b5000-0000-7000-8000-000000000002',
		created_at: '2026-12-23T14:30:00.000000Z',
		action: 'role_given',
		person: ada,
		...ofInstall,
		subject: asSubject(grace)
	},
	taken: {
		id: '019b5000-0000-7000-8000-000000000003',
		created_at: '2026-12-24T09:12:00.000000Z',
		action: 'role_taken',
		person: grace,
		...ofInstall,
		subject: asSubject(hedy)
	}
} satisfies Record<string, AuditEntry>;

/** A first save in the panel Model: two entries in one transaction, without a changed person. */
export const modelEntries = {
	changed: {
		id: '019b5000-0000-7000-8000-000000000005',
		created_at: '2026-12-25T10:30:00.000000Z',
		action: 'model_changed',
		person: ada,
		...ofInstall
	},
	keySaved: {
		id: '019b5000-0000-7000-8000-000000000006',
		created_at: '2026-12-25T10:30:00.000000Z',
		action: 'model_key_saved',
		person: ada,
		...ofInstall
	}
} satisfies Record<string, AuditEntry>;

/** A connection of GitHub: three entries in one transaction, without a changed person. */
export const githubEntries = {
	connected: {
		id: '019b5000-0000-7000-8000-000000000007',
		created_at: '2026-12-26T11:45:00.000000Z',
		action: 'github_app_connected',
		person: ada,
		...ofInstall
	},
	keySaved: {
		id: '019b5000-0000-7000-8000-000000000008',
		created_at: '2026-12-26T11:45:00.000000Z',
		action: 'github_private_key_saved',
		person: ada,
		...ofInstall
	},
	secretSaved: {
		id: '019b5000-0000-7000-8000-000000000009',
		created_at: '2026-12-26T11:45:00.000000Z',
		action: 'github_webhook_secret_saved',
		person: ada,
		...ofInstall
	}
} satisfies Record<string, SentEntry>;

export const auditProjects = {
	billing: { id: '019b7000-0000-7000-8000-000000000001', name: 'Billing' },
	accounts: { id: '019b7000-0000-7000-8000-000000000002', name: 'accounts' }
} satisfies Record<string, AuditProject>;
export const RUN = '019b8000-0000-7000-8000-000000000001';

/** Two changes by a person, each with its Project as the object, and one by a Run in the first Project. */
export const projectEntries = {
	added: {
		id: '019b5000-0000-7000-8000-000000000010',
		created_at: '2026-12-27T08:00:00.000000Z',
		action: 'project_added',
		person: ada,
		run: null,
		subject: { kind: 'project', ...auditProjects.billing, email: null },
		project: auditProjects.billing
	},
	otherAdded: {
		id: '019b5000-0000-7000-8000-000000000011',
		created_at: '2026-12-27T09:00:00.000000Z',
		action: 'project_added',
		person: grace,
		run: null,
		subject: { kind: 'project', ...auditProjects.accounts, email: null },
		project: auditProjects.accounts
	},
	byRun: {
		id: '019b5000-0000-7000-8000-000000000012',
		created_at: '2026-12-27T10:00:00.000000Z',
		action: 'project_limits_changed',
		person: null,
		run: { id: RUN },
		subject: null,
		project: auditProjects.billing
	}
} satisfies Record<string, AuditEntry>;

/** 30 entries of November 2026, one each day at 12:00, so that a filter for them has a second page with 5. */
export const manyEntries: AuditEntry[] = Array.from({ length: 30 }, (_, index) => ({
	id: `019b5000-0000-7000-9000-0000000000${String(index + 10)}`,
	created_at: `2026-11-${String(index + 1).padStart(2, '0')}T12:00:00.000000Z`,
	action: 'role_given',
	person: ada,
	...ofInstall,
	subject: {
		kind: 'person',
		id: `019b4f2c-0000-7000-8000-0000000000${String(index + 10)}`,
		name: `Person ${String(index + 10)}`,
		email: null
	}
}));

/** A cell of the file: always in quotes, and with `'` before a first sign that starts a formula. The server knows more cases. */
const cell = (text: string) =>
	`"${/^[=+\-@\t\r]/.test(text) ? "'" : ''}${text.replaceAll('"', '""')}"`;

/** The whole file for these entries. */
export function fileOf(entries: SentEntry[]): string {
	const rows = entries.map(({ id, created_at, action, person, run, subject, project }) => [
		id,
		created_at,
		action,
		person?.id ?? '',
		person?.name ?? '',
		person?.email ?? '',
		subject?.id ?? '',
		subject?.name ?? '',
		subject?.email ?? '',
		run?.id ?? '',
		subject?.kind ?? '',
		project?.id ?? '',
		project?.name ?? ''
	]);
	// The byte order mark, without which Excel reads the file in another character set.
	return '\ufeff' + [HEADER, ...rows].map((row) => `${row.map(cell).join(',')}\r\n`).join('');
}

type Filter = {
	person?: string;
	project?: string;
	actions?: string[];
	from?: number;
	until?: number;
};

/** The filter of a question, or nothing when the real server refuses the question. */
function readFilter(query: URLSearchParams, known: string[]): Filter | undefined {
	const names = [...query.keys()];
	const isRefused =
		names.some((name) => !known.includes(name)) ||
		new Set(names).size !== names.length ||
		[...query.values()].includes('');
	if (isRefused) return undefined;
	const person = query.get('person_id') ?? undefined;
	const project = query.get('project_id') ?? undefined;
	const actions = query.get('action')?.split(',');
	const times = ['from', 'until'].map((name) => query.get(name) ?? undefined);
	const isReadable =
		[person, project].every((id) => id === undefined || UUID.test(id)) &&
		(actions ?? []).every((action) => ACTIONS.includes(action)) &&
		times.every((time) => time === undefined || (TIME.test(time) && !isNaN(Date.parse(time))));
	if (!isReadable) return undefined;
	const [from, until] = times.map((time) => (time === undefined ? undefined : Date.parse(time)));
	return { person, project, actions, from, until };
}

/** The audit operations of the real server for an Admin, with the same filter for the list and the file. */
export class AuditRecord {
	/** Each entry, in any order. */
	entries: SentEntry[] = Object.values(auditEntries);
	/** The parameters of each question for a page of entries, also of one that was refused. */
	listAsked: Question[] = [];
	exportAsked: Question[] = [];
	/** Each of these takes the place of the answer for one operation. */
	listAnswer: Answer | undefined;
	exportAnswer: Answer | undefined;
	/** Takes the place of the number of entries that match, so a test needs no 50,001 entries. */
	matchingForExport: number | undefined;
	/** The text of each file that the fake sent. */
	filesSent: string[] = [];
	readonly #refusals: { invalidRequest: Answer; tooManyEntries: Answer };

	constructor(refusals: { invalidRequest: Answer; tooManyEntries: Answer }) {
		this.#refusals = refusals;
	}

	/** The real answers, for a test that holds one back with `held`. */
	readonly sendPage: Answer = (route) =>
		this.#page(new URL(route.request().url()).searchParams)(route);
	readonly sendFile: Answer = (route) =>
		this.#file(new URL(route.request().url()).searchParams)(route);

	/** Says whether the request is one of the two operations. */
	isAsked(route: Route): boolean {
		const { pathname } = new URL(route.request().url());
		return route.request().method() === 'GET' && [ENTRIES_PATH, EXPORT_PATH].includes(pathname);
	}

	handle(route: Route): Promise<void> {
		const { pathname, searchParams } = new URL(route.request().url());
		const question = Object.fromEntries(searchParams);
		if (pathname === EXPORT_PATH) {
			this.exportAsked.push(question);
			return (this.exportAnswer ?? this.sendFile)(route);
		}
		this.listAsked.push(question);
		return (this.listAnswer ?? this.sendPage)(route);
	}

	/** The newest first. */
	#matching(filter: Filter): SentEntry[] {
		const { person, project, actions, from, until } = filter;
		const matches = (entry: SentEntry) => {
			const time = Date.parse(entry.created_at);
			return (
				(person === undefined || entry.person?.id === person) &&
				(project === undefined || entry.project?.id === project) &&
				(actions === undefined || actions.includes(entry.action)) &&
				(from === undefined || time >= from) &&
				(until === undefined || time < until)
			);
		};
		const newestFirst = (one: SentEntry, other: SentEntry) =>
			Date.parse(other.created_at) - Date.parse(one.created_at) || other.id.localeCompare(one.id);
		return this.entries.filter(matches).sort(newestFirst);
	}

	/** Each person and each Project of the record, with the name of the newest entry, in the order of the names. */
	#named<T extends { id: string; name: string }>(of: (entry: SentEntry) => T | null): T[] {
		const newest = new Map<string, T>();
		for (const entry of this.#matching({})) {
			const one = of(entry);
			if (one && !newest.has(one.id)) newest.set(one.id, one);
		}
		return [...newest.values()].sort((one, other) => one.name.localeCompare(other.name));
	}

	#page(query: URLSearchParams): Answer {
		const filter = readFilter(query, [...FILTER, 'cursor']);
		if (!filter) return this.#refusals.invalidRequest;
		const matching = this.#matching(filter);
		const cursor = query.get('cursor');
		const pages = Math.max(1, Math.ceil(matching.length / PAGE_SIZE));
		const starts = Array.from({ length: pages }, (_, page) => page * PAGE_SIZE);
		const start = starts.find((rows) => cursor === (rows ? cursorAfter(rows) : null));
		if (start === undefined) return this.#refusals.invalidRequest;
		const end = start + PAGE_SIZE;
		const page = {
			audit_entries: matching.slice(start, end),
			people: this.#named(({ person }) => person),
			projects: this.#named(({ project }) => project),
			next_cursor: end < matching.length ? cursorAfter(end) : null
		} satisfies Omit<AuditPage, 'audit_entries'> & { audit_entries: SentEntry[] };
		return (route) => route.fulfill({ json: page, headers: { 'cache-control': 'no-store' } });
	}

	/** The file is whole, so it has no pages: a cursor is refused. */
	#file(query: URLSearchParams): Answer {
		const filter = readFilter(query, FILTER);
		if (!filter) return this.#refusals.invalidRequest;
		const matching = this.#matching(filter);
		if ((this.matchingForExport ?? matching.length) > EXPORT_LIMIT) {
			return this.#refusals.tooManyEntries;
		}
		const body = fileOf(matching);
		this.filesSent.push(body);
		const headers = {
			'content-type': 'text/csv; charset=utf-8',
			'content-disposition': `attachment; filename="${FILE_NAME}"`,
			'cache-control': 'no-store'
		};
		return (route) => route.fulfill({ body, headers });
	}
}
