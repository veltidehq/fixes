// Locators, names and sentences of the panel GitHub and its return page, for their browser tests.
import { type Page, expect } from '@playwright/test';
import {
	APPS_PATH,
	type AppReturn,
	type Connection,
	type GithubTest,
	REGISTRATIONS_PATH,
	type Reason,
	type RegistrationStart,
	SETTINGS_PATH,
	TESTS_PATH,
	formPath
} from './built-github';
import type { Server } from './built-interface';
import type { Question } from './built-model';
import { LIME, expectNowhere, httpStatus, news, panel } from './model-panel';

export {
	LIME,
	alert,
	expectNowhere,
	expectSeen,
	loading,
	news,
	oneTurn,
	panel,
	status,
	useFakeClock,
	useStoppedClock
} from './model-panel';

export const PATH = '/settings/github';
export const RETURN_PATH = '/settings/github/registered';
export const ADDRESS = 'https://github.com';
export const CODE = 'the-code-of-GitHub_4711';
export const STATE = 'the-state-of-the-test_0815';
export const returnPath = (code = CODE, state = STATE) =>
	`${RETURN_PATH}?code=${code}&state=${state}`;

// The spec fixes this text.
export const connectedOn = (moment: string, person: string) =>
	`Connected on ${moment} by ${person}`;

// The spec does not fix these sentences. They are only here, so Build can change one in one place.
export const ADMIN_SUMMARY =
	'GitHub, the model, who can use Fixes, who changed what, and your own settings.';
/** The words of each new action in the audit record. */
export const AUDIT_ACTIONS = {
	connected: 'GitHub App connected',
	keySaved: 'GitHub private key saved',
	secretSaved: 'GitHub webhook secret saved'
};
/** Each right that the App asks for, with its reason. */
export const RIGHTS = [
	{ name: 'Metadata: read', reason: 'To see which repositories the App can reach.' },
	{
		name: 'Contents: write',
		reason: 'To read the code, and to push a fix to a branch of its own.'
	},
	{ name: 'Issues: write', reason: 'To read issues and to comment on them.' },
	{ name: 'Pull requests: write', reason: 'To open Fix PRs and to follow them.' }
];
export const ORGANISATION_HINT = 'Leave it empty for an App of your own GitHub account.';
export const THIS_MACHINE =
	'Fixes runs at an address of this machine. GitHub must reach the address of Fixes, and can refuse the form without that.';
export const NO_SETTINGS = 'Fixes did not get the GitHub settings.';
export const NOT_STARTED = 'Fixes did not start the registration. Try again.';
export const NOT_READABLE = 'Fixes cannot use these values. Check each field.';
export const NOT_PERMITTED =
	'Fixes does not permit this address. Use https://github.com or the https address of your GitHub Enterprise Server, without a path.';
export const KEY_NOT_USABLE =
	'Fixes cannot open the private key of this App, because its encryption key is another one now. Connect a new App, then delete this one at GitHub.';
export const TEST_RUNS = 'Fixes tests the connection. It can take up to 40 seconds.';
export const TESTING = 'Testing…';
export const PASSED = 'The connection works.';
export const NOT_TESTED = 'Fixes did not test the connection. Try again.';
export const NOT_CONNECTED = 'Fixes has no App that it can use now. Reload the page.';
export const GONE =
	'GitHub also refuses a key when the clock of the server is wrong. If somebody deleted the App or its private key at GitHub, connect a new App here. Then delete the old one at GitHub, if it is still there.';
export const NO_REPOSITORY = 'The App can reach no repository yet. Install it at GitHub.';
export const INSTALL = 'Install the App';
export const reaches = (count: string) =>
	`The App can reach ${count} ${count === '1' ? 'repository' : 'repositories'}.`;
export const LIST_ENDS = 'The list has only the first 1,000.';
export const showMore = (hidden: string) => `Show ${hidden} more`;
export const suspended = (account: string) => `GitHub suspended the App for ${account}.`;
export const RETURN_RUNS = 'Fixes gets the App from GitHub. It can take up to 20 seconds.';
export const NOT_CONFIRMED = 'Fixes did not confirm the connection. Try again.';
export const DELETE_APP = 'Delete the new App at GitHub, then start again.';
export const REGISTRATION_UNKNOWN =
	'Fixes does not know this registration. It is older than one hour, used already, or of another person.';
export const RETURN_NOT_READABLE = 'Fixes cannot read the code in this address.';
export const START_AGAIN = 'Start again';
export const REASONS: Record<Reason, string> = {
	no_answer_in_time: 'GitHub did not answer in time.',
	certificate_or_tls: 'Fixes could not make a safe connection. Check the certificate of GitHub.',
	no_connection: 'Fixes could not connect to GitHub.',
	redirect: 'GitHub sends Fixes to another address. Fixes does not follow it.',
	key_refused: 'GitHub refused the key of the App.',
	not_found: 'GitHub does not know this App or its code.',
	too_many_requests: 'GitHub got too many requests. Try again later.',
	request_refused: 'GitHub refused the request of Fixes.',
	github_failed: 'GitHub failed.',
	answer_not_readable: 'Fixes cannot read the answer of GitHub.',
	permissions_missing: 'The App does not have each right that Fixes needs.',
	not_saved: 'Fixes could not save the App.',
	token_too_wide:
		'GitHub gave a token with more access than Fixes asked for. Fixes did not use it.',
	app_suspended: 'GitHub suspended the App for the owner of this repository.',
	repository_not_reached:
		'The App does not reach this repository. Install it for the owner and select the repository at GitHub.'
};
/** The words of a reason, with the HTTP status when GitHub answered. */
export const inWords = (reason: Reason, status: number | null) =>
	status === null ? REASONS[reason] : `${REASONS[reason]} ${httpStatus(status)}`;

/** An App that Marta connected. The time is 09:12 in London, and 10:12 in Berlin. */
export const connectedByMarta: Connection = {
	address: ADDRESS,
	app_name: 'Fixes acme',
	app_url: 'https://github.com/apps/fixes-acme',
	owner: 'acme',
	connected_at: '2026-12-23T09:12:00.000000Z',
	connected_by: 'Marta',
	is_key_usable: true
};

/** A test that passed, with this number of repositories: `acme/service-0001` and the next ones. */
export function reachable(listed: number, count = listed): GithubTest {
	const name = (index: number) => `acme/service-${String(index + 1).padStart(4, '0')}`;
	return {
		reason: null,
		status: null,
		repositories: Array.from({ length: listed }, (_, index) => name(index)),
		repository_count: count,
		suspended_accounts: []
	};
}

/** A test that failed, which knows nothing about the repositories. */
export const failedTest = (reason: GithubTest['reason'], status: number | null): GithubTest => ({
	...reachable(0),
	reason,
	status
});

export const personalLink = (page: Page) => page.getByRole('link', { name: /^Personal/ });
export const githubLink = (page: Page) => page.getByRole('link', { name: /^GitHub/ });
export const title = (page: Page) =>
	page.getByRole('heading', { level: 2, name: 'GitHub', exact: true });
export const address = (page: Page) => panel(page).getByLabel('Address', { exact: true });
export const organisation = (page: Page) => panel(page).getByLabel('Organisation', { exact: true });
/** Also while the registration is on its way, when the button can say so. */
export const continueButton = (page: Page) => panel(page).getByRole('button', { name: /^Continu/ });
export const appLink = (page: Page, name = connectedByMarta.app_name) =>
	panel(page).getByRole('link', { name, exact: true });
/** Also while the test runs, when the button says so. */
export const testButton = (page: Page) => panel(page).getByRole('button', { name: /^Test/ });
export const installLink = (page: Page) => panel(page).getByRole('link', { name: INSTALL });
export const repositories = (page: Page) =>
	panel(page).getByRole('listitem').filter({ hasText: /\// });
export const moreButton = (page: Page) => panel(page).getByRole('button', { name: /^Show / });
/** Also while the next try runs, when the button says so. */
export const tryAgain = (page: Page) => panel(page).getByRole('button', { name: /^Try/ });
export const startAgain = (page: Page) => panel(page).getByRole('link', { name: START_AGAIN });

/** The questions of the page as a test compares them, in their order. */
export const read: Question = { method: 'GET', path: SETTINGS_PATH, body: null };
export const registrationOf = (body: RegistrationStart): Question => ({
	method: 'POST',
	path: REGISTRATIONS_PATH,
	body
});
export const formOf = (id: string): Question => ({ method: 'GET', path: formPath(id), body: null });
export const appOf = (body: AppReturn): Question => ({ method: 'POST', path: APPS_PATH, body });
export const tested: Question = { method: 'POST', path: TESTS_PATH, body: null };

/** The calls that do something. How often the return page reads the settings is free. */
export const sent = (server: Server) =>
	server.github.asked.filter(({ method }) => method === 'POST');

/** The names of the lime actions in the panel, of which a page has one at most. */
export const limeActions = (page: Page) =>
	panel(page)
		.locator('a, button')
		.evaluateAll(
			(all, lime) =>
				all
					.filter((one) => getComputedStyle(one).backgroundColor === lime)
					.map((one) => one.textContent.trim()),
			LIME
		);

/** Opens the panel with the App of Marta, and waits for the result of the test that runs by itself. */
export async function openConnected(page: Page, server: Server) {
	server.github.connection ??= connectedByMarta;
	await page.goto(PATH);
	await expect(news(page, PASSED)).toBeVisible();
}

/** Starts a registration as the person did before GitHub sent the browser back. */
export function startRegistration(server: Server) {
	const id = '019b6000-0000-7000-8000-000000000099';
	server.github.registrations.set(STATE, { id, address: ADDRESS, organization: 'acme' });
}

/** Fails when the code or the state is in the address, the page, the storage or the history entry. */
export async function expectNoCode(page: Page) {
	// The page can change its address a moment after it shows the answer.
	await expect.poll(() => new URL(page.url()).search).toBe('');
	// NOTE: `replaceState` of SvelteKit keeps the old address in this entry, but `goto` does not.
	const entry = await page.evaluate(() => JSON.stringify(history.state));
	for (const secret of [CODE, STATE]) {
		await expectNowhere(page, secret);
		expect(entry).not.toContain(secret);
	}
}
