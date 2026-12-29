// Where the focus is after a change that took some time.

/** Says whether the person went on to another control while a change in `row` was on its way. */
export function hasGoneOn(row: HTMLElement): boolean {
	const focused = document.activeElement;
	return focused?.matches('a, button, input') === true && !row.contains(focused);
}
