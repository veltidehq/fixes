// Locators, names and sentences of the Projects, for their browser tests.
import { type Page, expect } from '@playwright/test';
import type { Server } from './built-interface';
import type { Question } from './built-model';
import { PROJECTS_PATH, type Project, billing, projectPath } from './built-projects';
import { LIME, expectSeen, news } from './model-panel';

export { alert, expectSeen, news, oneTurn, panel, status, useStoppedClock } from './model-panel';

export const LIST = '/projects';
export const NEW = '/projects/new';
export const overviewOf = ({ id }: Project) => `/projects/${id}/overview`;

// The spec fixes these texts.
export const NOT_FOUND =
	'This page does not exist, or you have no access to its Project. Ask a Maintainer.';
export const NO_LIMITS = 'Set the limits before the first Run. No Run starts until you save them.';
export const workedOn = (moment: string) => `GitHub worked on ${moment}`;
export const failedOn = (moment: string) => `GitHub failed on ${moment}`;

// The spec does not fix these sentences.
export const NO_PROJECTS = 'There are no Projects yet.';
export const NO_LIST = 'Fixes did not get the Projects.';
export const NO_SUCH_PAGE = 'This address is not a page of the list.';
export const NO_PROJECT = 'Fixes did not get this Project.';
export const ADDING = 'Fixes looks for the repository at GitHub. It can take up to 40 seconds.';
export const NOT_ADDED = 'Fixes did not confirm the new Project. Try again.';
export const TAKEN = 'This repository has a Project already. Look for it in the list.';
export const NOT_READABLE =
	'Fixes cannot use these values. A name has at most 100 signs. Write the repository as owner/name, for example acme/billing.';
export const NOT_CONNECTED = 'Fixes has no GitHub App that it can use.';
export const TEST_RUNS = 'Fixes tests the connection. It can take up to 40 seconds.';
export const PASSED = 'The connection works.';
export const NOT_TESTED = 'Fixes did not test the connection. Try again.';
export const SAVED = 'Saved.';
export const NOT_SAVED = 'Fixes did not confirm this change. Try again.';
export const LIMITS_REFUSED = 'Fixes cannot use these values. Check each field.';

export const list = (page: Page) => page.locator('section[aria-labelledby=list-title]');
/** The rows of the Projects, without the other links of the list. */
export const rows = (page: Page) => list(page).locator('a[href$="/overview"]');
export const addLinks = (page: Page) => page.getByRole('link', { name: 'Add Project' });
export const title = (page: Page, name: string) =>
	page.getByRole('heading', { level: 2, name, exact: true });
export const nameField = (page: Page) => page.getByLabel('Name', { exact: true });
export const repositoryField = (page: Page) => page.getByLabel('Repository', { exact: true });
/** Also while the add is on its way, when the button says so. */
export const addButton = (page: Page) => page.getByRole('button', { name: /^Add/ });
export const githubLink = (page: Page) =>
	page.getByRole('link', { name: 'Open the GitHub settings' });
export const testButton = (page: Page) => page.getByRole('button', { name: /^Test/ });
export const runsField = (page: Page) => page.getByLabel('Runs at one time', { exact: true });
export const minutesField = (page: Page) =>
	page.getByLabel('Minutes for each Run', { exact: true });
export const saveButton = (page: Page) => page.getByRole('button', { name: /^Sav/ });

/** The questions of the pages as a test compares them. */
export const listed: Question = { method: 'GET', path: PROJECTS_PATH, body: null };
export const addOf = (name: string, repository: string): Question => ({
	method: 'POST',
	path: PROJECTS_PATH,
	body: { name, repository }
});
export const testOf = ({ id }: Project): Question => ({
	method: 'POST',
	path: `${projectPath(id)}/tests`,
	body: null
});
export const limitsOf = ({ id }: Project, runs: number, seconds: number): Question => ({
	method: 'PUT',
	path: `${projectPath(id)}/limits`,
	body: { runs_at_one_time: runs, run_time_seconds: seconds }
});
/** The calls that change something. */
export const sent = (server: Server) =>
	server.projects.asked.filter(({ method }) => method !== 'GET');

/** The names of the lime actions of the whole page. The open item of the sidebar is no action. */
export const limeActions = (page: Page) =>
	page
		.getByRole('main')
		.locator('a, button')
		.evaluateAll(
			(all, lime) =>
				all
					.filter((one) => one.checkVisibility() && getComputedStyle(one).backgroundColor === lime)
					.map((one) => one.textContent.trim()),
			LIME
		);

/** Opens the Overview, and waits for the end of the test that runs by itself. */
export async function openOverview(page: Page, server: Server, project = billing) {
	if (!server.projects.all.some(({ id }) => id === project.id)) {
		server.projects.all = [...server.projects.all, project];
	}
	await page.goto(overviewOf(project));
	await expectSeen(news(page, PASSED));
	await expect(title(page, project.name)).toBeVisible();
}
