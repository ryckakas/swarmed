import { createContext, useContext } from "react";

/**
 * Whether what is drawn is pressed with a finger: true under the phone screens (`ui/src/phone`),
 * false in every window of the desktop. A part both show asks it for what a stylesheet cannot
 * settle, such as taking the keyboard as it appears, which on a phone opens one over half the
 * screen. How big things are is `styles/touch.css`'s alone.
 */
export const Touch = createContext(false);

/** See {@link Touch}. */
export function useTouch(): boolean {
    return useContext(Touch);
}
