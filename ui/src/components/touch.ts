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

/**
 * Whether something lies over what is drawn, which stays as it was left under it: the open
 * conversation over the tabs of the phone screens, or a sheet over all of them. What takes no press
 * in its first moment has another first moment once that is gone (`SafePresses`).
 */
export const Covered = createContext(false);

/** See {@link Covered}. */
export function useCovered(): boolean {
    return useContext(Covered);
}
