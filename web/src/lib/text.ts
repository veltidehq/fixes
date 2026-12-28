// All text of the interface.
import type { AuditAction, ModelTestReason } from '#lib/api/client.js';
import type { GithubReason } from '#lib/api/github.js';
import type { ProjectConnection } from '#lib/api/projects.js';

const number = new Intl.NumberFormat('en-GB');

/** All text of the interface, in one place for a later translation. */
export const text = {
	product: 'fixes',
	documentTitle: (page: string) => `${page} · Fixes`,
	skipLink: 'Skip to the content',
	navigation: 'Main',
	backTo: (page: string) => `Back to ${page}`,

	home: {
		title: 'Home',
		summary: 'Nothing is ready to review.',
		detailTitle: 'Nothing to show yet',
		detail:
			'An Admin can connect GitHub and a model in Settings, and add a Project. This version of Fixes cannot connect to a Source yet. So it finds no Problems and opens no Fix PRs.',
		steps: {
			title: 'First steps',
			detail: 'Fixes needs these three before it can work for a repository.',
			loading: 'Loading',
			failed: 'Fixes did not get the state of the first steps.',
			github: {
				link: 'Connect GitHub',
				open: 'Not connected yet.',
				keyNotUsable: 'Fixes cannot open the private key of its App. Connect a new App.',
				done: 'Connected.'
			},
			model: {
				link: 'Connect a model',
				open: 'Not connected yet.',
				keyNotUsable: 'Fixes cannot open the saved key. Enter it again.',
				done: 'Connected.'
			},
			project: {
				link: 'Add a Project',
				open: 'No Project yet.',
				done: 'Added.'
			}
		}
	},
	problems: {
		title: 'Problems',
		summary: 'There are no Problems yet.',
		detailTitle: 'No Problem to show',
		detail:
			'A Problem is one or more errors, alerts or issues that Fixes believes have the same cause. This version of Fixes cannot receive them yet.'
	},
	projects: {
		title: 'Projects',
		summary: 'There are no Projects yet.',
		allSummary: 'Each repository that Fixes works for.',
		detailTitle: 'No Project to show',
		detail:
			'A Project links a repository to its settings. In this version of Fixes, it has a connection test and limits. It has no Sources and no people yet.',
		choose: 'Choose a Project from the list to see its connection and its limits.',
		loading: 'Loading',
		failed: 'Fixes did not get the Projects.',
		noSuchPage: 'This address is not a page of the list.',
		pages: 'Pages of Projects',
		firstPage: 'First page',
		nextPage: 'Next page',
		/** The state of a connection in the list and in the Overview. */
		worked: (moment: string) => `GitHub worked on ${moment}`,
		didNotWork: (moment: string) => `GitHub failed on ${moment}`,
		openGithub: 'Open the GitHub settings',
		notConnected: 'Fixes has no GitHub App that it can use.',
		add: {
			title: 'Add Project',
			detail:
				'Fixes looks for the repository at GitHub first. It saves the Project only when its App reaches the repository.',
			name: 'Name',
			repository: 'Repository',
			repositoryHint: 'The owner and the name, for example acme/billing.',
			submit: 'Add Project',
			adding: 'Adding…',
			running: 'Fixes looks for the repository at GitHub. It can take up to 40 seconds.',
			failed: 'Fixes did not confirm the new Project. Try again.',
			refusals: {
				invalid_request:
					'Fixes cannot use these values. A name has at most 100 signs. Write the repository as owner/name, for example acme/billing.',
				repository_taken: 'This repository has a Project already. Look for it in the list.'
			} as Record<string, string>
		},
		overview: {
			/** The title until Fixes knows the name. */
			title: 'Project',
			loading: 'Loading',
			failed: 'Fixes did not get this Project.',
			noLimits: 'Set the limits before the first Run. No Run starts until you save them.'
		},
		connection: {
			title: 'Connection',
			detail: 'Fixes finds the repository again after a new name or a move.',
			again: 'Test again',
			testing: 'Testing…',
			running: 'Fixes tests the connection. It can take up to 40 seconds.',
			passed: 'The connection works.',
			failed: 'Fixes did not test the connection. Try again.'
		},
		limits: {
			title: 'Limits',
			detail: 'They apply to Runs that start after you save.',
			runs: 'Runs at one time',
			runsHint: 'From 1 to 100.',
			minutes: 'Minutes for each Run',
			minutesHint: 'From 1 to 1,440, which is one day.',
			save: 'Save',
			saving: 'Saving…',
			saved: 'Saved.',
			notSaved: 'Fixes did not confirm this change. Try again.',
			invalid: 'Fixes cannot use these values. Check each field.'
		}
	},
	outcomes: {
		title: 'Outcomes',
		summary: 'There are no closed Fix PRs yet.',
		detailTitle: 'No outcome to show',
		detail:
			'Outcomes compares each Confidence Rating with what happened to its Fix PR. This version of Fixes opens no Fix PRs yet.'
	},
	settings: {
		title: 'Settings',
		summary: 'Your own settings are here.',
		adminSummary: 'GitHub, the model, who can use Fixes, who changed what, and your own settings.',
		personUnknown: 'Fixes does not know yet who you are, so it shows nothing here.'
	},
	github: {
		title: 'GitHub',
		summary: 'App and repositories',
		detail:
			'Fixes works with GitHub as an App of your company. You choose at GitHub which repositories it can reach.',
		loading: 'Loading',
		connection: {
			title: 'Connection',
			detail: 'One App of one account, for example of your organisation.',
			failed: 'Fixes did not get the GitHub settings.'
		},
		tryAgain: 'Try again',
		trying: 'Trying…',
		startAgain: 'Start again',
		httpStatus: (status: number) => `HTTP status ${status}.`,
		form: {
			rightsTitle: 'What the App may do',
			/** Each right that the server puts into the form, with its reason. */
			rights: [
				{ name: 'Metadata: read', reason: 'To see which repositories the App can reach.' },
				{
					name: 'Contents: write',
					reason: 'To read the code, and to push a fix to a branch of its own.'
				},
				{ name: 'Issues: write', reason: 'To read issues and to comment on them.' },
				{ name: 'Pull requests: write', reason: 'To open Fix PRs and to follow them.' }
			],
			thisMachine:
				'Fixes runs at an address of this machine. GitHub must reach the address of Fixes, and can refuse the form without that.',
			address: 'Address',
			defaultAddress: 'https://github.com',
			organisation: 'Organisation',
			organisationHint: 'Leave it empty for an App of your own GitHub account.',
			continue: 'Continue',
			continuing: 'Continuing…',
			notStarted: 'Fixes did not start the registration. Try again.',
			refusals: {
				invalid_request: 'Fixes cannot use these values. Check each field.',
				address_not_permitted:
					'Fixes does not permit this address. Use https://github.com or the https address of your GitHub Enterprise Server, without a path.'
			} as Record<string, string>
		},
		app: {
			address: 'Address',
			name: 'App',
			owner: 'Owner',
			connected: (moment: string, person: string) => `Connected on ${moment} by ${person}`,
			keyNotUsable:
				'Fixes cannot open the private key of this App, because its encryption key is another one now. Connect a new App, then delete this one at GitHub.'
		},
		test: {
			title: 'Repositories',
			again: 'Test again',
			testing: 'Testing…',
			running: 'Fixes tests the connection. It can take up to 40 seconds.',
			passed: 'The connection works.',
			failed: 'Fixes did not test the connection. Try again.',
			notConnected: 'Fixes has no App that it can use now. Reload the page.',
			gone: 'GitHub also refuses a key when the clock of the server is wrong. If somebody deleted the App or its private key at GitHub, connect a new App here. Then delete the old one at GitHub, if it is still there.',
			noRepository: 'The App can reach no repository yet. Install it at GitHub.',
			install: 'Install the App',
			reaches: (count: number) =>
				`The App can reach ${number.format(count)} ${count === 1 ? 'repository' : 'repositories'}.`,
			listEnds: (count: number) => `The list has only the first ${number.format(count)}.`,
			showMore: (hidden: number) => `Show ${number.format(hidden)} more`,
			suspended: (account: string) => `GitHub suspended the App for ${account}.`
		},
		return: {
			running: 'Fixes gets the App from GitHub. It can take up to 20 seconds.',
			notConfirmed: 'Fixes did not confirm the connection. Try again.',
			deleteApp: 'Delete the new App at GitHub, then start again.',
			refusals: {
				registration_unknown:
					'Fixes does not know this registration. It is older than one hour, used already, or of another person.',
				invalid_request: 'Fixes cannot read the code in this address.'
			} as Record<string, string>
		},
		reasons: {
			no_answer_in_time: 'GitHub did not answer in time.',
			certificate_or_tls:
				'Fixes could not make a safe connection. Check the certificate of GitHub.',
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
		} satisfies Record<GithubReason, string>,
		unknownReason: 'GitHub failed with a reason that this page does not know. Reload the page.'
	},
	model: {
		title: 'Model',
		summary: 'Address, name and key',
		detail:
			'The model endpoint that Fixes uses. Later versions send code of your company to this address.',
		loading: 'Loading',
		connection: {
			title: 'Connection',
			detail:
				'Fixes needs an endpoint with Chat Completions and a model that can call tools. The address is the part before /chat/completions.',
			failed: 'Fixes did not get the model settings.'
		},
		address: 'Address',
		model: 'Model name',
		key: 'Key',
		keySaved: (moment: string, person: string) => `Saved on ${moment} by ${person}`,
		keepsKey: 'Leave the field empty to keep this key. Nobody can read it again.',
		keyNotUsable:
			'Fixes cannot open the saved key, because its encryption key is another one now. Enter the key again.',
		keyOfOtherAddress: (address: string) =>
			`The saved key belongs to ${address}. Enter the key for the new address.`,
		save: 'Save',
		saving: 'Saving…',
		saved: 'Saved.',
		notSaved: 'Fixes did not confirm this change. Try again.',
		test: 'Test',
		testing: 'Testing…',
		running: 'The test runs. It can take up to 50 seconds.',
		passed: 'The connection works. The model called the tool of the test.',
		notTested: 'Fixes did not test the connection. Try again.',
		httpStatus: (status: number) => `HTTP status ${status}.`,
		refusals: {
			invalid_request: 'Fixes cannot use these values. Check each field.',
			address_not_permitted:
				'Fixes does not permit this address. Use an https address without a user name, a query or a fragment.',
			key_needed: 'Fixes has no key for this address. Enter the key.'
		} as Record<string, string>,
		reasons: {
			no_answer_in_time: 'The endpoint did not answer in 45 seconds.',
			certificate_or_tls:
				'Fixes could not make a safe connection. Check the certificate of the endpoint.',
			no_connection: 'Fixes could not connect to this address.',
			redirect: 'The endpoint sends Fixes to another address. Fixes does not follow it.',
			key_refused: 'The endpoint refused the key.',
			not_found: 'The endpoint does not know this address or this model name.',
			too_many_requests: 'The endpoint got too many requests. Try again later.',
			request_refused: 'The endpoint refused the request of the test.',
			endpoint_failed: 'The endpoint failed.',
			answer_not_readable: 'Fixes cannot read the answer of the endpoint.',
			no_tool_call:
				'The model answered, but it did not call the tool. Fixes needs a model that can call tools.'
		} satisfies Record<ModelTestReason, string>
	},
	access: {
		title: 'Access',
		summary: 'People and sign-in',
		detail: 'Who can use Fixes, and how people sign in.',
		loading: 'Loading',
		tryAgain: 'Try again',
		trying: 'Trying…',
		/** After the visible words of a button, for a screen reader. */
		of: (name: string) => ` (${name})`,
		signIn: {
			title: 'Sign-in settings',
			detail:
				'You can only read these settings here. To change one, change its setting in the configuration of the install and start Fixes again. The README of Fixes explains them.',
			failed: 'Fixes did not get the sign-in settings.',
			issuer: 'Issuer of the identity provider',
			client_id: 'Client ID',
			redirect_url: 'Redirect address',
			first_admin: 'First Admin',
			/** The name of each setting in the configuration of the install. */
			setting: {
				issuer: 'FIXES_OIDC_ISSUER',
				client_id: 'FIXES_OIDC_CLIENT_ID',
				redirect_url: 'FIXES_URL + /sign-in/callback',
				first_admin: 'FIXES_FIRST_ADMIN'
			}
		},
		people: {
			title: 'People',
			detail:
				'Everybody who signed in at some time. Admins come first, then the newest people. A page has 25 people.',
			failed: 'Fixes did not get the people.',
			noSuchPage: 'This address is not a page of the list.',
			pages: 'Pages of people',
			firstPage: 'First page',
			nextPage: 'Next page',
			you: 'You',
			noEmail: 'No email address',
			admin: 'Admin',
			noRole: 'No role'
		},
		role: {
			give: 'Make Admin',
			take: 'Remove Admin',
			confirm: 'Confirm',
			cancel: 'Cancel',
			sending: 'Changing…',
			giveEffect: (name: string, email: string) =>
				`${name} (${email}) gets the role Admin and can then do everything in Fixes, also give and take this role.`,
			takeEffect: (name: string, email: string) =>
				`${name} (${email}) loses the role Admin and can no longer open the settings of this install.`,
			takeOwnEffect: (name: string, email: string) =>
				`You, ${name} (${email}), lose the role Admin, and only another Admin can give it back.`,
			given: (name: string) => `${name} is now an Admin.`,
			taken: (name: string) => `${name} is no longer an Admin.`,
			lastAdmin: 'Fixes needs one Admin who can sign in. Make another person Admin first.',
			failed: 'Fixes did not confirm this change. Try again.'
		}
	},
	auditRecord: {
		title: 'Audit record',
		summary: 'Who changed what',
		detail:
			'Each change of a role, of a Project, of the model settings or of the GitHub connection, with who made it. Nobody can change or delete an entry in Fixes.',
		loading: 'Loading',
		changedBy: 'Changed by',
		everybody: 'Everybody',
		unknownPerson: 'The person in this address',
		person: (name: string, email: string) => `${name} (${email})`,
		noEmail: 'No email address',
		project: 'Project',
		allProjects: 'All Projects',
		unknownProject: 'The Project in this address',
		/** Two Projects can have the same name. */
		sameName: (name: string, id: string) => `${name} (${id})`,
		action: 'Action',
		actions: {
			first_admin_named: 'First Admin named',
			role_given: 'Role Admin given',
			role_taken: 'Role Admin taken',
			model_changed: 'Model settings changed',
			model_key_saved: 'Model key saved',
			github_app_connected: 'GitHub App connected',
			github_private_key_saved: 'GitHub private key saved',
			github_webhook_secret_saved: 'GitHub webhook secret saved',
			project_added: 'Project added',
			project_limits_changed: 'Project limits changed'
		} satisfies Record<AuditAction, string>,
		unknownAction: 'A change that this page does not know. Reload the page.',
		from: 'From',
		to: 'To',
		show: 'Show',
		clear: 'Clear filter',
		export: 'Export',
		exporting: 'Exporting…',
		fileReady: 'The file is ready.',
		noFile: 'Fixes did not make the file. Try again.',
		tooMany: 'More than 50,000 entries match. Choose a shorter time.',
		entries: {
			title: 'Entries',
			detail:
				'The newest first, 25 on a page. Days and times are in the time zone of this browser. In the exported file, times are in UTC.',
			failed: 'Fixes did not get the entries.',
			notReadable: 'Fixes cannot read this filter.',
			none: 'There are no entries yet.',
			noMatch: 'No entry matches this filter.',
			by: (person: string) => `Changed by ${person}`,
			byRun: (run: string) => `Changed by Run ${run}`,
			ofProject: (project: string) => `Project ${project}`,
			pages: 'Pages of entries',
			firstPage: 'First page',
			nextPage: 'Next page'
		}
	},
	personal: {
		title: 'Personal',
		summary: 'Theme',
		detail: 'These settings apply only to this browser.',
		theme: 'Theme',
		themes: { light: 'Light', dark: 'Dark' },
		notSaved:
			'This browser did not save your choice. The theme changes back when you reload the page.'
	},

	noRole: 'You have no role in Fixes yet. Ask an Admin for access.',
	userMenu: {
		admin: 'Admin',
		noRole: 'No role',
		signOut: 'Sign out',
		signOutFailed: 'Fixes did not sign you out. Try again.'
	},
	signIn: {
		title: 'Sign in to Fixes',
		detail: 'Use your company account.',
		link: 'Sign in',
		ended: 'Your session ended.',
		left: 'You signed out of Fixes only. This browser can still be signed in to your company account.'
	},
	notSetUp: {
		title: 'Sign-in is not set up',
		detail:
			'Nobody can use Fixes yet. The person who installed it must add the sign-in settings. The README of Fixes lists them.'
	},
	signInFailed: {
		title: 'Fixes did not sign you in',
		reasons: {
			cancelled: 'The sign-in was cancelled, or your company account has no access to Fixes.',
			expired: 'The sign-in took too long, or a newer one replaced it.',
			provider: 'The sign-in service of your company did not answer as Fixes expects.',
			refused: 'Fixes could not prove that the answer of the sign-in service is real and for you.',
			server: 'Fixes could not save your session, because of a problem in Fixes itself.'
		},
		otherReason: 'Something went wrong during the sign-in.',
		tryAgain: 'Try again'
	},

	/** The same words for a page that nobody has and for a Project without access, so that they tell nobody which one it is. */
	notFound: {
		title: 'This page does not exist, or you have no access to its Project. Ask a Maintainer.',
		link: 'Go to Home'
	},
	pageFailed: { title: 'Fixes cannot show this page.', link: 'Go to Home' },

	server: {
		unreachable: "Fixes can't be reached.",
		database: 'The database of Fixes does not answer.',
		dataFrom: (time: string) => `What you see is from ${time}.`,
		tryAgain: 'Try again',
		trying: 'Trying…'
	}
};

const clock = new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit' });
const moment = new Intl.DateTimeFormat('en-GB', { dateStyle: 'medium', timeStyle: 'short' });
const day = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short' });

/** The sentence for a reason of GitHub, with the HTTP status when there is one. */
export function githubReasonInWords(reason: GithubReason, status: number | null): string {
	const { reasons, unknownReason } = text.github;
	// An old tab can get a reason of a newer server.
	const sentence = Object.hasOwn(reasons, reason) ? reasons[reason] : unknownReason;
	return status === null ? sentence : `${sentence} ${text.github.httpStatus(status)}`;
}

/** When GitHub worked or failed for a Project. */
export function connectionInWords({ reason, tested_at }: ProjectConnection): string {
	const { worked, didNotWork } = text.projects;
	return (reason === null ? worked : didNotWork)(momentInWords(tested_at));
}

/** "24 Dec 2026, 09:12" for a time in RFC 3339, in the time zone of the browser. */
export function momentInWords(time: string): string {
	return moment.format(new Date(time));
}

/** "09:12" for a time of today, "23 Dec, 09:12" for an earlier day. */
export function timeInWords(time: number, now: number): string {
	const isToday = new Date(time).toDateString() === new Date(now).toDateString();
	return isToday ? clock.format(time) : `${day.format(time)}, ${clock.format(time)}`;
}
