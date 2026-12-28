// Playwright settings for the browser test of a whole install, which server/tests/container_browser.rs starts.
import { defineConfig } from '@playwright/test';
import type { StandIns } from './install/stand-ins';

/** The one part of Node.js that this file needs. */
declare const process: { env: Record<string, string | undefined> };

function setting(name: string): string {
	const value = process.env[name];
	if (!value) throw new Error(`${name} is not set; server/tests/container_browser.rs starts this`);
	return value;
}

export default defineConfig<StandIns>({
	testDir: 'install',
	forbidOnly: true,
	reporter: 'list',
	timeout: 90_000,
	use: {
		baseURL: setting('FIXES_INSTALL_URL'),
		github: setting('FIXES_INSTALL_GITHUB'),
		model: setting('FIXES_INSTALL_MODEL'),
		modelKey: setting('FIXES_INSTALL_MODEL_KEY'),
		locale: 'en-GB',
		timezoneId: 'Europe/London'
	}
});
