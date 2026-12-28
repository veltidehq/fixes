// Tests of the filter of the audit record.
import { expect, test } from 'vitest';
import type { AuditAction } from '#lib/api/client.js';
import { queryOf } from './audit-filter';

test('one filter has one address, also when the actions were chosen in another order', () => {
	const chosen: AuditAction[] = ['role_taken', 'first_admin_named', 'role_given'];
	const days = { from: '2026-12-01', to: '2026-12-24' };
	const expected =
		'person=ada&project=billing&action=first_admin_named&action=role_given&action=role_taken&from=2026-12-01&to=2026-12-24';
	for (const actions of [chosen, chosen.toReversed()]) {
		expect(queryOf({ person: 'ada', project: 'billing', actions, ...days })).toBe(expected);
	}
});
