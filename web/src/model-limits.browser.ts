// Browser tests: how long the panel Model waits for an answer of Fixes, on a fake clock.
import { answers, expect, held, test } from './built-interface';
import {
	ADDRESS,
	KEY,
	MODEL,
	NOT_SAVED,
	NOT_TESTED,
	PASSED,
	RUNNING,
	alert,
	expectSeen,
	expectValues,
	fill,
	news,
	openPanel,
	read,
	save,
	saveOf,
	testButton,
	testOf,
	useFakeClock
} from './model-panel';

const values = { address: ADDRESS, model: MODEL, key: KEY };

test('a pass that Fixes sends after 46 s still shows, because the page waits 50 s for a test', async ({
	page,
	server
}) => {
	await useFakeClock(page);
	const answer = held(server.model.sendTest);
	server.model.testAnswer = answer.answer;
	await openPanel(page);
	await fill(page, values);
	await testButton(page).click();
	await expectSeen(news(page, RUNNING));
	await expect.poll(() => server.model.asked).toEqual([read, testOf(values)]);
	// The real server waits 45 s for the endpoint. Each other answer has a limit of 5 s in the page.
	await page.clock.fastForward(46_000);
	answer.release();
	await expectSeen(news(page, PASSED));
	await expect(alert(page)).toHaveCount(0);
	await expect(testButton(page)).toHaveText('Test');
	expect(server.model.asked).toEqual([read, testOf(values)]);
});

test('no answer from Fixes in 50 s ends the test with an alert', async ({ page, server }) => {
	await useFakeClock(page);
	server.model.testAnswer = answers.silence;
	await openPanel(page);
	await fill(page, values);
	await testButton(page).click();
	await expectSeen(news(page, RUNNING));
	await expect.poll(() => server.model.asked).toEqual([read, testOf(values)]);
	await page.clock.fastForward(50_000);
	await expect(alert(page)).toHaveText(NOT_TESTED);
	await expect(news(page, RUNNING)).toHaveCount(0);
	await expect(testButton(page)).toHaveText('Test');
	await expect(testButton(page)).toBeFocused();
	await expectValues(page, values);
});

test('no answer to Save in 5 s shows the alert, and each value stays', async ({ page, server }) => {
	await useFakeClock(page);
	await openPanel(page);
	await fill(page, values);
	server.model.saveAnswer = answers.silence;
	await save(page).click();
	await expect.poll(() => server.model.asked).toEqual([read, saveOf(values)]);
	await page.clock.fastForward(5000);
	await expect(alert(page)).toHaveText(NOT_SAVED);
	await expectValues(page, values);
	await expect(save(page)).toBeFocused();
});
