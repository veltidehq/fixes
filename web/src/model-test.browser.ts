// Browser tests: the connection test in the panel Model, its band and each result.
import type { Page, Route } from '@playwright/test';
import { answers, expect, held, test } from './built-interface';
import {
	ADDRESS,
	KEY,
	MODEL,
	NOT_PERMITTED,
	NOT_READABLE,
	NOT_TESTED,
	PASSED,
	RUNNING,
	TESTING,
	address,
	alert,
	expectSeen,
	expectValues,
	fill,
	httpStatus,
	key,
	keySavedOn,
	modelName,
	news,
	oneTurn,
	openPanel,
	read,
	savedByMarta,
	status,
	testButton,
	testOf
} from './model-panel';

const values = { address: ADDRESS, model: MODEL, key: KEY };
/** A text that an endpoint sends, and that can repeat the key. The real server never sends it on. */
const OF_THE_ENDPOINT = 'the-endpoint-said-this-with-the-key';

/** Each reason of the real server, with a status that the endpoint can have, and the words of the page. */
const failures = [
	{
		reason: 'no_answer_in_time',
		status: null,
		words: 'The endpoint did not answer in 45 seconds.'
	},
	{
		reason: 'certificate_or_tls',
		status: null,
		words: 'Fixes could not make a safe connection. Check the certificate of the endpoint.'
	},
	{ reason: 'no_connection', status: null, words: 'Fixes could not connect to this address.' },
	{
		reason: 'redirect',
		status: 307,
		words: 'The endpoint sends Fixes to another address. Fixes does not follow it.'
	},
	{ reason: 'key_refused', status: 401, words: 'The endpoint refused the key.' },
	{ reason: 'key_refused', status: 403, words: 'The endpoint refused the key.' },
	{
		reason: 'not_found',
		status: 404,
		words: 'The endpoint does not know this address or this model name.'
	},
	{
		reason: 'too_many_requests',
		status: 429,
		words: 'The endpoint got too many requests. Try again later.'
	},
	{
		reason: 'request_refused',
		status: 422,
		words: 'The endpoint refused the request of the test.'
	},
	{ reason: 'endpoint_failed', status: 503, words: 'The endpoint failed.' },
	{
		reason: 'answer_not_readable',
		status: 200,
		words: 'Fixes cannot read the answer of the endpoint.'
	},
	{
		reason: 'no_tool_call',
		status: 200,
		words:
			'The model answered, but it did not call the tool. Fixes needs a model that can call tools.'
	}
] as const;

test('Test asks with the values of the fields before Save, shows a band while it runs, and then a pass', async ({
	page,
	server
}) => {
	const answer = held(server.model.sendTest);
	server.model.testAnswer = answer.answer;
	// The endpoint answered with 200, which a pass does not show.
	server.model.testResult = { reason: null, status: 200 };
	await openPanel(page);
	await fill(page, values);
	await expect(testButton(page)).toHaveText('Test');
	await testButton(page).click();
	await expectSeen(news(page, RUNNING));
	await expect(testButton(page)).toHaveText(TESTING);
	await expect(testButton(page)).toHaveAttribute('aria-disabled', 'true');
	await expect(testButton(page)).toBeFocused();
	await expect.poll(() => server.model.asked).toEqual([read, testOf(values)]);
	// A second try while the first one runs does nothing.
	await page.keyboard.press('Enter');
	await oneTurn(page);
	expect(server.model.asked).toEqual([read, testOf(values)]);
	await expect(news(page, PASSED)).toHaveCount(0);

	answer.release();
	await expectSeen(news(page, PASSED));
	await expect(status(page, PASSED)).toHaveText(PASSED);
	await expect(news(page, RUNNING)).toHaveCount(0);
	await expect(testButton(page)).toHaveText('Test');
	await expect(testButton(page)).not.toHaveAttribute('aria-disabled', 'true');
	await expect(testButton(page)).toBeFocused();
	await expect(alert(page)).toHaveCount(0);
	// It is in the panel: no toast and no dialog.
	await expect(status(page, PASSED)).not.toHaveCSS('position', 'fixed');
	await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
	// A test saves nothing: each value stays for Save, also the key.
	await expectValues(page, values);
	await expect(keySavedOn(page)).toHaveCount(0);
	await oneTurn(page);
	expect(server.model.asked).toEqual([read, testOf(values)]);
	expect(server.model.connection).toBeNull();
});

test('with a saved key, Test with an empty Key field sends no key', async ({ page, server }) => {
	server.model.connection = savedByMarta;
	await openPanel(page);
	await modelName(page).fill('team-model-low');
	await testButton(page).click();
	await expectSeen(news(page, PASSED));
	// The model name of the field, which is not saved.
	expect(server.model.asked).toEqual([read, testOf({ address: ADDRESS, model: 'team-model-low' })]);
	expect(server.model.connection).toEqual(savedByMarta);
});

for (const { reason, status, words } of failures) {
	test(`a test that fails with ${reason} and the status ${String(status)} shows its reason in words`, async ({
		page,
		server
	}) => {
		// The table has each of the 11 reasons, and no other reason has these words.
		const others = failures.filter((other) => other.reason !== reason);
		expect(new Set(others.map((other) => other.reason)).size).toBe(10);
		expect(others.map((other): string => other.words)).not.toContain(words);
		server.model.testResult = { reason, status };
		await openPanel(page);
		await fill(page, values);
		await testButton(page).click();
		// The words, and the HTTP status when the endpoint gave one.
		await expect(alert(page)).toHaveText(
			status === null ? words : `${words} ${httpStatus(status)}`
		);
		await expectSeen(alert(page));
		await expect(alert(page)).not.toHaveCSS('position', 'fixed');
		await expect(testButton(page)).toHaveText('Test');
		await expect(testButton(page)).toBeFocused();
		await expect(news(page, PASSED)).toHaveCount(0);
		await expect(news(page, RUNNING)).toHaveCount(0);
		await expectValues(page, values);
		expect(server.model.asked).toEqual([read, testOf(values)]);
	});
}

for (const { name, result, shown, words } of [
	{
		name: 'a refused key',
		result: { reason: 'key_refused', status: 401 } as const,
		shown: alert,
		words: `The endpoint refused the key. ${httpStatus(401)}`
	},
	{
		name: 'a pass',
		result: { reason: null, status: 200 },
		shown: (page: Page) => news(page, PASSED),
		words: PASSED
	}
]) {
	test(`the page never shows a text of the endpoint: ${name}`, async ({ page, server }) => {
		// The real server sends no such field. A page that shows it would also show it from a wrong server.
		server.model.testResult = { ...result, body: OF_THE_ENDPOINT, message: OF_THE_ENDPOINT };
		await openPanel(page);
		await fill(page, values);
		await testButton(page).click();
		await expect(shown(page)).toHaveText(words);
		await expect(page.getByText(OF_THE_ENDPOINT)).toHaveCount(0);
		expect(await page.content()).not.toContain(OF_THE_ENDPOINT);
	});
}

test('a change of each field removes the old result, pass or alert', async ({ page, server }) => {
	await openPanel(page);
	await fill(page, values);
	const fields = [
		{ field: address(page), next: 'https://models.example/v3' },
		{ field: modelName(page), next: 'team-model-low' },
		{ field: key(page), next: 'sk-another-key' }
	];
	for (const { field, next } of fields) {
		server.model.testResult = { reason: null, status: 200 };
		await testButton(page).click();
		await expectSeen(news(page, PASSED));
		// One sign is a change too.
		await field.press('End');
		await field.press('x');
		await expect(news(page, PASSED)).toHaveCount(0);
		await expect(alert(page)).toHaveCount(0);

		server.model.testResult = { reason: 'not_found', status: 404 };
		await testButton(page).click();
		await expect(alert(page)).toContainText(httpStatus(404));
		await field.fill(next);
		await expect(alert(page)).toHaveCount(0);
		await expect(news(page, PASSED)).toHaveCount(0);
	}
	expect(server.model.asked).toHaveLength(7);
});

test('Test again takes the old alert away while it runs, and says a second equal failure again', async ({
	page,
	server
}) => {
	server.model.testResult = { reason: 'endpoint_failed', status: 500 };
	await openPanel(page);
	await fill(page, values);
	await testButton(page).click();
	await expect(alert(page)).toContainText(httpStatus(500));
	const announced = await alert(page).elementHandle();
	const answer = held(server.model.sendTest);
	server.model.testAnswer = answer.answer;
	await expect(testButton(page)).toBeFocused();
	await page.keyboard.press('Enter');
	await expectSeen(news(page, RUNNING));
	await expect(alert(page)).toHaveCount(0);
	answer.release();
	await expect(alert(page)).toContainText(httpStatus(500));
	// A screen reader says an alert again only when it is a new element.
	expect(await announced?.evaluate((element) => element.isConnected)).toBe(false);
	expect(server.model.asked).toEqual([read, testOf(values), testOf(values)]);
});

/** An answer to a test with these two fields. */
const ofTest = (reason: unknown, status: unknown) => (route: Route) =>
	route.fulfill({ json: { reason, status } });

for (const { name, answer, words } of [
	{ name: 'values that Fixes cannot read', answer: answers.invalidRequest, words: NOT_READABLE },
	{ name: 'a refused address', answer: answers.addressNotPermitted, words: NOT_PERMITTED },
	{ name: 'a database that does not answer', answer: answers.databaseDown, words: NOT_TESTED },
	{ name: 'no connection to Fixes', answer: answers.networkError, words: NOT_TESTED },
	{ name: 'a page of a proxy', answer: answers.proxyPage, words: NOT_TESTED },
	{ name: 'an answer of another program', answer: answers.otherProgram, words: NOT_TESTED },
	{
		name: 'a reason that the page does not know',
		answer: ofTest('new_reason', null),
		words: NOT_TESTED
	},
	{ name: 'a status that is no number', answer: ofTest(null, '200'), words: NOT_TESTED },
	{ name: 'a result without a status', answer: ofTest(null, undefined), words: NOT_TESTED },
	// Only the reason is missing, so only its check can refuse these two.
	{ name: 'a result without a reason', answer: ofTest(undefined, null), words: NOT_TESTED },
	{ name: 'a status without a reason', answer: ofTest(undefined, 200), words: NOT_TESTED }
]) {
	test(`${name} at Test shows an alert, and each value stays`, async ({ page, server }) => {
		await openPanel(page);
		await fill(page, values);
		server.model.testAnswer = answer;
		await testButton(page).click();
		await expect(alert(page)).toHaveText(words);
		await expectSeen(alert(page));
		await expect(testButton(page)).toHaveText('Test');
		await expect(testButton(page)).toBeFocused();
		await expect(news(page, RUNNING)).toHaveCount(0);
		await expect(news(page, PASSED)).toHaveCount(0);
		await expectValues(page, values);
		// Test tries again with the same values.
		server.model.testAnswer = undefined;
		await testButton(page).click();
		await expectSeen(news(page, PASSED));
		await expect(alert(page)).toHaveCount(0);
		expect(server.model.asked).toEqual([read, testOf(values), testOf(values)]);
	});
}
