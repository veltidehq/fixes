// Tests of the built files: the content security policy, and no address outside the server.
import { expect, test } from 'vitest';

// The gate builds the interface before this test, so these are the files that the server sends.
const files: Record<string, string> = import.meta.glob('../build/**/*.{html,js,css}', {
	query: '?raw',
	import: 'default',
	eager: true
});
const page = files['../build/index.html'] ?? '';
const policy = /http-equiv="content-security-policy" content="([^"]*)"/.exec(page)?.[1];

test('the page permits only its own server', () => {
	expect(policy).toContain("default-src 'self'");
	expect(policy).not.toMatch(/https?:|\*|'unsafe-(inline|eval)/);
});

test('the policy permits each inline style of the built files', async () => {
	const styles = Object.values(files).flatMap((text) =>
		[...text.matchAll(/ style="([^"]*)"/g)].map((match) => match[1] ?? '')
	);
	expect(styles).not.toEqual([]);
	for (const style of styles) {
		const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(style));
		expect(policy).toContain(`'sha256-${btoa(String.fromCharCode(...new Uint8Array(digest)))}'`);
	}
});

test('the built files name no other address', () => {
	for (const type of ['.js', '.css']) {
		expect(Object.keys(files).some((name) => name.endsWith(type) && files[name])).toBe(true);
	}
	// Links in error messages of Svelte, the name of the HTML namespace, and the licence comment of Tailwind.
	// The default of a field: only a text, because the policy of the page permits no request to it.
	const defaultAddress = 'https://github.com';
	const known = /^https?:\/\/(svelte\.dev\/e\/|www\.w3\.org\/1999\/|tailwindcss\.com$)/;
	const addresses = Object.values(files).flatMap(
		(text) => text.match(/\b(https?|wss?):\/\/[^\s"'`)]+/g) ?? []
	);
	expect(addresses.filter((address) => address !== defaultAddress && !known.test(address))).toEqual(
		[]
	);
});
