// Calls of the server API for the Projects.
import { type Answer, ask, client, isObject, isTextOrNull, isTime } from './client.js';
import type { components } from './generated/schema.js';
import { TEST_LIMIT_MS, areTexts, isStatus } from './github.js';

export type Project = components['schemas']['Project'];
export type ProjectConnection = components['schemas']['ProjectConnection'];
export type ProjectLimits = components['schemas']['ProjectLimits'];
export type ProjectPage = components['schemas']['ProjectPage'];
export type ProjectResult = components['schemas']['ProjectResult'];
export type NewProject = components['schemas']['NewProject'];

/** The reason can be one that this page does not know: an old tab gets the results of a newer server. */
const isConnection = (data: unknown): data is ProjectConnection =>
	isObject(data) && isTime(data.tested_at) && isTextOrNull(data.reason) && isStatus(data.status);

const isLimits = (data: unknown): data is ProjectLimits =>
	isObject(data) &&
	typeof data.runs_at_one_time === 'number' &&
	typeof data.run_time_seconds === 'number';

/** The ID becomes a part of an address. */
const isProject = (data: unknown): data is Project =>
	isObject(data) &&
	typeof data.id === 'string' &&
	/^[\w-]+$/.test(data.id) &&
	areTexts([data.name, data.repository, data.repository_url]) &&
	isConnection(data.connection) &&
	(data.limits === null || isLimits(data.limits));

const isPage = (data: unknown): data is ProjectPage =>
	isObject(data) &&
	Array.isArray(data.projects) &&
	data.projects.every(isProject) &&
	isTextOrNull(data.next_cursor);

/** A pass has a Project. */
const isResult = (data: unknown): data is ProjectResult =>
	isObject(data) &&
	isTextOrNull(data.reason) &&
	isStatus(data.status) &&
	(data.reason === null ? isProject(data.project) : data.project === null);

/** Without a cursor, the answer is the first page. */
export function listProjects(cursor: string | null): Promise<Answer<ProjectPage>> {
	const query = cursor === null ? {} : { cursor };
	return ask((signal) => client.GET('/api/v1/projects', { params: { query }, signal }), isPage);
}

/** Fixes looks for the repository first, and saves nothing when the App does not reach it. */
export function addProject(body: NewProject): Promise<Answer<ProjectResult>> {
	return ask(
		(signal) => client.POST('/api/v1/projects', { body, signal }),
		isResult,
		TEST_LIMIT_MS
	);
}

export function getProject(id: string): Promise<Answer<Project>> {
	const params = { path: { project_id: id } };
	return ask(
		(signal) => client.GET('/api/v1/projects/{project_id}', { params, signal }),
		isProject
	);
}

export function saveProjectLimits(id: string, body: ProjectLimits): Promise<Answer<Project>> {
	const params = { path: { project_id: id } };
	return ask(
		(signal) => client.PUT('/api/v1/projects/{project_id}/limits', { params, body, signal }),
		isProject
	);
}

/** Tests the connection, and gives the Project with the saved result. */
export function testProject(id: string): Promise<Answer<Project>> {
	const params = { path: { project_id: id } };
	return ask(
		(signal) => client.POST('/api/v1/projects/{project_id}/tests', { params, signal }),
		isProject,
		TEST_LIMIT_MS
	);
}
