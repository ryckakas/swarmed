import type { MouseEvent } from "react";

/**
 * For a button's `onMouseDown`, beside a field that is typed in: leaves the focus in the field as
 * the button is pressed, so that the on-screen keyboard stays, and nothing moves.
 */
export function keepFocus(event: MouseEvent) {
    event.preventDefault();
}
