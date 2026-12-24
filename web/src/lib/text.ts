/** All text of the interface, in one place for a later translation. */
export const text = {
	product: 'fixes',
	documentTitle: (page: string) => `${page} · Fixes`,
	skipLink: 'Skip to the content',
	navigation: 'Main',
	backTo: (page: string) => `Back to ${page}`,

	home: {
		title: 'Home',
		summary: 'Nothing is ready to review, because Fixes has no connections yet.',
		detailTitle: 'Nothing to show yet',
		detail:
			'This version of Fixes cannot connect to GitHub, a model or a Source. So it finds no Problems and opens no Fix PRs.'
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
		detailTitle: 'No Project to show',
		detail:
			'A Project links a repository to its Sources, its settings and its people. This version of Fixes cannot add one yet.'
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
		summary: 'Your own settings are here.'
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

	notFound: { title: 'This page does not exist.', link: 'Go to Home' },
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
const day = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short' });

/** "09:12" for a time of today, "23 Dec, 09:12" for an earlier day. */
export function timeInWords(time: number, now: number): string {
	const isToday = new Date(time).toDateString() === new Date(now).toDateString();
	return isToday ? clock.format(time) : `${day.format(time)}, ${clock.format(time)}`;
}
