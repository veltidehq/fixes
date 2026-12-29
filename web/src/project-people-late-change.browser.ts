// Browser tests: a change of a role that ends after the Admin went to another Project or to another page of the people.
import { expect, held, test } from './built-interface';
import { website } from './built-projects';
import {
	button,
	grace,
	hedy,
	maintainersApprove,
	manyPeople,
	members,
	openPeople,
	pager,
	said,
	setPeople,
	tabs
} from './project-people-panel';
import { expectSeen, oneTurn, panel, rows, status } from './projects-panel';

test('in another Project it changes nothing, and the focus stays', async ({ page, server }) => {
	setPeople(server, [[grace, 'viewer']]);
	server.projectPeople.change(website, hedy, 'viewer');
	const late = held(server.projectPeople.sendChange);
	server.projectPeople.changeAnswer = late.answer;
	await openPeople(page, 1);
	await button(page, 'Make Maintainer', grace).click();
	await page.keyboard.press('Enter');
	const main = page.getByRole('navigation', { name: 'Main' });
	await main.getByRole('link', { name: 'Projects' }).click();
	await rows(page).filter({ hasText: 'Website' }).click();
	const people = tabs(page).nth(1);
	await people.click();
	await expect(members(page)).toHaveText([/^Hedy Lamarr/]);
	await page.evaluate(() => (document.activeElement as HTMLElement).blur());
	const asked = server.projectPeople.asked.length;
	const answered = page.waitForResponse((one) => one.request().method() === 'PATCH');
	late.release();
	await (await answered).finished();
	await oneTurn(page);
	await expect(page.locator('body')).toBeFocused();
	await expect(status(page, said.maintainer(grace))).toHaveCount(0);
	expect(server.projectPeople.asked).toHaveLength(asked);
});

test('on another page of the people it is said, and that page loads again', async ({
	page,
	server
}) => {
	setPeople(
		server,
		manyPeople.map((one) => [one, 'viewer'] as const)
	);
	const newest = manyPeople.at(-1);
	if (!newest) throw new Error('the list has nobody');
	const late = held(server.projectPeople.sendChange);
	server.projectPeople.changeAnswer = late.answer;
	await openPeople(page, 25);
	await button(page, 'Make Maintainer', newest).click();
	await page.keyboard.press('Enter');
	await pager(page).click();
	await expect(members(page)).toHaveCount(2);
	await pager(page).focus();
	late.release();
	await expect(status(page, said.maintainer(newest))).toHaveCount(1);
	await expectSeen(panel(page).getByText(maintainersApprove(1), { exact: true }));
	await expect(members(page)).toHaveCount(2);
});
