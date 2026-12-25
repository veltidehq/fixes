// Checks of the accessibility tests: axe, no scroll to the side, and a focus ring that a person sees.
import { AxeBuilder } from '@axe-core/playwright';
import { type Page, expect } from '@playwright/test';

export async function expectNoFailure(page: Page, state: string) {
	const { violations, passes } = await new AxeBuilder({ page })
		.withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
		.analyze();
	expect(violations, state).toEqual([]);
	expect(passes.map((rule) => rule.id)).toContain('color-contrast');
}

export async function expectNoSideScroll(page: Page, state: string) {
	const [content, visible] = await page.evaluate(() => {
		const root = document.documentElement;
		return [root.scrollWidth, root.clientWidth];
	});
	expect(content, state).toBeLessThanOrEqual(visible ?? 0);
}

/** The name of the focused element. Fails when its ring is not visible. */
export async function nameOfVisibleFocus(page: Page) {
	const focused = await describeFocus(page);
	if (!focused) return undefined;
	// The colour of the ring changes for some moments, as each colour of a button does.
	const contrast = async () => (await describeFocus(page))?.contrast;
	await expect.poll(contrast, `focus ring of ${focused.name}`).toBeGreaterThanOrEqual(3);
	return focused.name;
}

/** The name of the focused element, and the contrast of its ring with the colour that the ring is on. */
async function describeFocus(page: Page) {
	return page.evaluate(() => {
		const focused = document.activeElement;
		if (!(focused instanceof HTMLElement) || focused === document.body) return undefined;
		const isField = focused instanceof HTMLInputElement || focused instanceof HTMLSelectElement;
		const label = isField ? (focused.closest('label') ?? focused.labels?.[0]) : undefined;
		// A radio button is invisible: its label shows the ring. A field that a person sees shows its own.
		const isInvisible =
			isField &&
			(getComputedStyle(focused).opacity === '0' || focused.getBoundingClientRect().width <= 1);
		const ringed = isInvisible ? label : focused;
		if (!ringed) throw new Error('no element shows the focus');
		const style = getComputedStyle(ringed);
		const isInside = parseFloat(style.outlineOffset) < 0;
		let behind = isInside ? ringed : ringed.parentElement;
		const isClear = (element: Element) =>
			getComputedStyle(element).backgroundColor === 'rgba(0, 0, 0, 0)';
		while (behind && isClear(behind)) behind = behind.parentElement;

		const canvas = new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true });
		if (!canvas) throw new Error('no canvas');
		const luminance = (colour: string) => {
			canvas.fillStyle = colour;
			canvas.fillRect(0, 0, 1, 1);
			const [red = 0, green = 0, blue = 0] = [...canvas.getImageData(0, 0, 1, 1).data].map(
				(value) => {
					const part = value / 255;
					return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
				}
			);
			return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
		};
		const ring = luminance(style.outlineColor);
		const under = luminance(getComputedStyle(behind ?? document.body).backgroundColor);
		const box = ringed.getBoundingClientRect();
		const isDrawn =
			style.outlineStyle !== 'none' &&
			parseFloat(style.outlineWidth) >= 2 &&
			box.width > 1 &&
			box.left >= 0 &&
			box.right <= innerWidth;
		// The name of a field is its label without the field, which has the text of each option.
		const words = (label ?? ringed).cloneNode(true) as HTMLElement;
		words.querySelectorAll('select, input').forEach((field) => field.remove());
		const named = isField && !label ? focused.getAttribute('aria-label') : words.textContent;
		const name = (named ?? '').replace(/\s+/g, ' ').trim();
		const contrast = (Math.max(ring, under) + 0.05) / (Math.min(ring, under) + 0.05);
		return { name, contrast: isDrawn ? contrast : 0 };
	});
}
