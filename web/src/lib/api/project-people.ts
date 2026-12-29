// Calls of the server API for the people of a Project.
import {
	type Answer,
	type PeoplePage,
	ask,
	client,
	isObject,
	isPeoplePage,
	isProjectRole,
	isTextOrNull
} from './client.js';
import type { components } from './generated/schema.js';

export type ProjectPerson = components['schemas']['ProjectPerson'];
export type ProjectPeoplePage = components['schemas']['ProjectPeoplePage'];
export type ProjectPersonChange = components['schemas']['ProjectPersonChange'];

const isProjectPerson = (data: unknown): data is ProjectPerson =>
	isObject(data) &&
	typeof data.id === 'string' &&
	typeof data.name === 'string' &&
	isTextOrNull(data.email) &&
	isProjectRole(data.role) &&
	typeof data.is_approver === 'boolean';

const isPage = (data: unknown): data is ProjectPeoplePage =>
	isObject(data) &&
	Array.isArray(data.people) &&
	data.people.every(isProjectPerson) &&
	typeof data.are_approvers_named === 'boolean' &&
	typeof data.approver_count === 'number' &&
	isTextOrNull(data.next_cursor);

/** Without a cursor, the answer is the first page. */
export function listProjectPeople(
	project: string,
	cursor: string | null
): Promise<Answer<ProjectPeoplePage>> {
	const params = { path: { project_id: project }, query: cursor === null ? {} : { cursor } };
	return ask(
		(signal) => client.GET('/api/v1/projects/{project_id}/people', { params, signal }),
		isPage
	);
}

/** Changes the role or the name as Approver. The data only says that Fixes did it. */
export function changeProjectPerson(
	project: string,
	person: string,
	body: ProjectPersonChange
): Promise<Answer<true>> {
	const params = { path: { project_id: project, person_id: person } };
	return ask(
		async (signal) => {
			const path = '/api/v1/projects/{project_id}/people/{person_id}';
			const { response, error } = await client.PATCH(path, { params, body, signal });
			return response.status === 204 ? { data: true } : { error };
		},
		(data) => data === true
	);
}

/** The first people who match and who can get a role in this Project. */
export function findPeopleToAdd(project: string, search: string): Promise<Answer<PeoplePage>> {
	const params = { query: { search, without_role_in: project } };
	return ask((signal) => client.GET('/api/v1/people', { params, signal }), isPeoplePage);
}
