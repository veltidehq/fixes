// Browser tests: Continue in the panel GitHub, which starts a registration and opens the form for GitHub.
import type { Page } from '@playwright/test';
import { type Answer, answers, expect, held, test } from './built-interface';
import {
	ADDRESS,
	NOT_PERMITTED,
	NOT_READABLE,
	NOT_STARTED,
	PATH,
	address,
	alert,
	continueButton,
	expectSeen,
	formOf,
	oneTurn,
	organisation,
	personalLink,
	read,
	registrationOf,
	useFakeClock
} from './github-panel';
import { formPath } from './built-github';

/** The ID that the fake server gives to the first registration. */
const ID = '019b6000-0000-7000-8000-000000000001';
const SERVER = 'https://github.example';
const values = { address: SERVER, organization: 'acme-tools' };
const serverForm = (page: Page, host: string) =>
	page.getByRole('heading', { level: 1, name: `Continue to ${host}`, exact: true });

/** The ID becomes a part of the address that the tab opens. */
const withId =
	(id: string): Answer =>
	(route) =>
		route.fulfill({ status: 201, json: { id } });

async function openPanel(page: Page) {
	await page.goto(PATH);
	await expect(address(page)).toHaveValue(ADDRESS);
}

async function fill(page: Page) {
	await address(page).fill(values.address);
	await organisation(page).fill(values.organization);
}

async function expectValues(page: Page) {
	await expect(address(page)).toHaveValue(values.address);
	await expect(organisation(page)).toHaveValue(values.organization);
}

test('Continue without an organisation sends only the address, and then the tab opens the form of Fixes', async ({
	page,
	context,
	server
}) => {
	await openPanel(page);
	await continueButton(page).click();
	await expect(serverForm(page, 'github.com')).toBeVisible();
	await expect(page).toHaveURL(formPath(ID));
	// The whole tab goes there: no second tab, which a browser can stop.
	expect(context.pages()).toHaveLength(1);
	// An empty text for the organisation would be refused.
	const registration = registrationOf({ address: ADDRESS });
	expect(server.github.asked).toEqual([read, registration, formOf(ID)]);

	await page.goBack();
	await expect(address(page)).toHaveValue(ADDRESS);
	await expect(continueButton(page)).toHaveText('Continue');
});

test('a page that the browser kept while the form was open can start a registration again', async ({
	page,
	server
}) => {
	// With this status, the browser stays on the page, as it is when the person comes back to it.
	server.github.formAnswer = (route) => route.fulfill({ status: 204 });
	await openPanel(page);
	await continueButton(page).click();
	const once = [registrationOf({ address: ADDRESS }), formOf(ID)];
	await expect.poll(() => server.github.asked).toEqual([read, ...once]);
	await expect(continueButton(page)).toHaveAttribute('aria-disabled', 'true');

	// NOTE: Playwright switches off the page cache of Chromium, so the test sends the event of a return from it.
	await page.evaluate(() => {
		window.dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
	});
	await expect(continueButton(page)).toHaveText('Continue');
	await continueButton(page).click();
	await expect.poll(() => server.github.asked).toHaveLength(5);
});

test('Continue sends the address of a GitHub Enterprise Server and the organisation', async ({
	page,
	server
}) => {
	await openPanel(page);
	await fill(page);
	await organisation(page).press('Enter');
	await expect(serverForm(page, 'github.example')).toBeVisible();
	expect(server.github.asked).toEqual([read, registrationOf(values), formOf(ID)]);
});

test('without an address, Continue sends nothing and leads to the field', async ({
	page,
	server
}) => {
	await openPanel(page);
	await address(page).fill('');
	await continueButton(page).click();
	await expect(address(page)).toBeFocused();
	await oneTurn(page);
	expect(server.github.asked).toEqual([read]);
	await expect(page).toHaveURL(PATH);
});

test('an organisation of spaces is no organisation', async ({ page, server }) => {
	await openPanel(page);
	await organisation(page).fill('  ');
	await continueButton(page).click();
	await expect(serverForm(page, 'github.com')).toBeVisible();
	expect(server.github.asked).toEqual([read, registrationOf({ address: ADDRESS }), formOf(ID)]);
});

test('a registration that starts after the person left the panel opens no form', async ({
	page,
	server
}) => {
	const registration = held(server.github.register);
	server.github.registrationAnswer = registration.answer;
	await openPanel(page);
	await continueButton(page).click();
	const started = [read, registrationOf({ address: ADDRESS })];
	await expect.poll(() => server.github.asked).toEqual(started);
	await personalLink(page).click();
	await expect(page).toHaveURL('/settings/personal');
	const answered = page.waitForResponse(`**${registrationOf(values).path}`);
	registration.release();
	await (await answered).finished();
	await oneTurn(page);
	await expect(page).toHaveURL('/settings/personal');
	expect(server.github.asked).toEqual(started);
});

test('a registration that is on its way is sent one time, also while the form loads', async ({
	page,
	server
}) => {
	const registration = held(server.github.register);
	const form = held(server.github.sendForm);
	server.github.registrationAnswer = registration.answer;
	server.github.formAnswer = form.answer;
	await openPanel(page);
	await fill(page);
	await continueButton(page).click();
	const started = [read, registrationOf(values)];
	await expect.poll(() => server.github.asked).toEqual(started);
	await expect(continueButton(page)).toHaveAttribute('aria-disabled', 'true');
	await expect(continueButton(page)).toBeFocused();
	await page.keyboard.press('Enter');
	await oneTurn(page);
	expect(server.github.asked).toEqual(started);
	await expect(page).toHaveURL(PATH);
	await expectValues(page);

	registration.release();
	await expect.poll(() => server.github.asked).toEqual([...started, formOf(ID)]);
	// The form is on its way, and the panel is still there.
	await page.keyboard.press('Enter');
	form.release();
	await expect(serverForm(page, 'github.example')).toBeVisible();
	expect(server.github.asked).toEqual([...started, formOf(ID)]);
});

for (const { name, answer, words } of [
	{ name: 'values that Fixes cannot read', answer: answers.invalidRequest, words: NOT_READABLE },
	{ name: 'a refused address', answer: answers.addressNotPermitted, words: NOT_PERMITTED },
	{ name: 'a database that does not answer', answer: answers.databaseDown, words: NOT_STARTED },
	{ name: 'no connection to Fixes', answer: answers.networkError, words: NOT_STARTED },
	{ name: 'a page of a proxy', answer: answers.proxyPage, words: NOT_STARTED },
	{ name: 'an answer without the ID', answer: answers.ready, words: NOT_STARTED },
	{ name: 'an ID that leads to another address', answer: withId('../x'), words: NOT_STARTED },
	{
		name: 'an ID with another address behind it',
		answer: withId('x/../y'),
		words: NOT_STARTED
	}
]) {
	test(`${name} at Continue shows an alert beside the button, and each value stays`, async ({
		page,
		server
	}) => {
		await openPanel(page);
		await fill(page);
		server.github.registrationAnswer = answer;
		await continueButton(page).click();
		await expect(alert(page)).toHaveText(words);
		await expectSeen(alert(page));
		await expect(alert(page)).not.toHaveCSS('position', 'fixed');
		await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toHaveCount(0);
		await expect(continueButton(page)).toBeFocused();
		await expect(continueButton(page)).toHaveText('Continue');
		await expect(continueButton(page)).not.toHaveAttribute('aria-disabled', 'true');
		await expectValues(page);
		await oneTurn(page);
		await expect(page).toHaveURL(PATH);
		expect(server.github.asked).toEqual([read, registrationOf(values)]);

		// Continue tries again with the same values.
		server.github.registrationAnswer = undefined;
		await continueButton(page).click();
		await expect(serverForm(page, 'github.example')).toBeVisible();
		const twice = [registrationOf(values), registrationOf(values)];
		expect(server.github.asked).toEqual([read, ...twice, formOf(ID)]);
	});
}

test('the address that the fake server refuses by its own rule gets the alert about the address', async ({
	page,
	server
}) => {
	await openPanel(page);
	// `http` is only for this machine.
	await address(page).fill('http://github.example');
	await continueButton(page).click();
	await expect(alert(page)).toHaveText(NOT_PERMITTED);
	await expect(address(page)).toHaveValue('http://github.example');
	expect(server.github.registrations.size).toBe(0);
});

test('Continue says a second equal failure again', async ({ page, server }) => {
	server.github.registrationAnswer = answers.networkError;
	await openPanel(page);
	await continueButton(page).click();
	await expect(alert(page)).toHaveText(NOT_STARTED);
	const announced = await alert(page).elementHandle();
	await expect(continueButton(page)).toBeFocused();
	await page.keyboard.press('Enter');
	// A screen reader says an alert again only when it is a new element.
	await expect.poll(() => announced?.evaluate((element) => element.isConnected)).toBe(false);
	await expect(alert(page)).toHaveText(NOT_STARTED);
	expect(server.github.asked).toHaveLength(3);
});

test('no answer to Continue in 5 s shows the alert, and each value stays', async ({
	page,
	server
}) => {
	await useFakeClock(page);
	server.github.registrationAnswer = answers.silence;
	await openPanel(page);
	await fill(page);
	await continueButton(page).click();
	await expect.poll(() => server.github.asked).toEqual([read, registrationOf(values)]);
	await page.clock.fastForward(5000);
	await expect(alert(page)).toHaveText(NOT_STARTED);
	await expectValues(page);
	await expect(continueButton(page)).toBeFocused();
	await expect(page).toHaveURL(PATH);
});
