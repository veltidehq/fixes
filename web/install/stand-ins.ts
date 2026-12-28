// The stand-ins of server/tests/container_browser.rs, which the settings of Playwright give to the test.
import { test as base } from '@playwright/test';

export interface StandIns {
	/** The address of GitHub, with another host name than Fixes. */
	github: string;
	/** The address of the model endpoint. */
	model: string;
	modelKey: string;
}

export const test = base.extend<StandIns>({
	github: ['', { option: true }],
	model: ['', { option: true }],
	modelKey: ['', { option: true }]
});
