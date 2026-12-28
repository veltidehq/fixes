// The filter of the audit record, between the fields, the address and the server.
import type { AuditAction, AuditQuestion } from '#lib/api/client.js';

/** The filter as the fields and the address have it. An empty value permits each entry. */
export interface AuditFilter {
	/** The ID of the person who did it. */
	person: string;
	/** The ID of the Project. */
	project: string;
	actions: AuditAction[];
	/** Days of the date fields, for example "2026-12-24". Both days are in the filter. */
	from: string;
	to: string;
}

/** Keeps what it cannot read, so that the server refuses it and no filter gets lost silently. */
export function filterOf(address: Pick<URLSearchParams, 'get' | 'getAll'>): AuditFilter {
	return {
		person: address.get('person') ?? '',
		project: address.get('project') ?? '',
		actions: address.getAll('action') as AuditAction[],
		from: address.get('from') ?? '',
		to: address.get('to') ?? ''
	};
}

/** The part of the address after `?`. The same filter always gives the same text. */
export function queryOf({ person, project, actions, from, to }: AuditFilter): string {
	const fields = [
		['person', person],
		['project', project],
		...actions.toSorted().map((action) => ['action', action]),
		['from', from],
		['to', to]
	];
	return String(new URLSearchParams(fields.filter(([, value]) => value)));
}

/** What the server gets: moments in place of days. */
export function questionOf({ person, project, actions, from, to }: AuditFilter): AuditQuestion {
	return {
		...(person && { person_id: person }),
		...(project && { project_id: project }),
		...(actions.length > 0 && { action: actions }),
		...(from && { from: midnight(from, 0) }),
		...(to && { until: midnight(to, 24) })
	};
}

/** The start (hour 0) or the end (hour 24) of a day in the time zone of the browser, where a day can have 23 or 25 hours. */
function midnight(day: string, hour: 0 | 24): string {
	const start = new Date(`${day}T00:00:00`);
	// JavaScript reads 30 February as a day in March.
	const isThisDay = /^\d{4}-\d{2}-\d{2}$/.test(day) && start.getDate() === Number(day.slice(-2));
	if (!isThisDay) return day;
	start.setHours(hour, 0, 0, 0);
	return start.toISOString();
}
