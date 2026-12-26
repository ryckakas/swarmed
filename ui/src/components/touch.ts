import { createContext, useContext, useLayoutEffect } from "react";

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
 * conversation over the tabs of the phone screens, or a sheet or a dialog over all of them. What
 * takes no press in its first moment has another first moment once that is gone (`SafePresses`).
 * What lies over them is covered by nothing itself, and says so to what it holds.
 */
export const Covered = createContext(false);

/** See {@link Covered}. */
export function useCovered(): boolean {
    return useContext(Covered);
}

/**
 * What can lie over the phone screens as a whole: a sheet of theirs, or a dialog, which the browser
 * itself draws over the page and lets nothing else of it be reached.
 */
export type LiesOver = "sheet" | "dialog";

/**
 * Notes that one more of `by` lies over the phone screens, until what it returns is called. `null`
 * in every window of the desktop, where a pointer never presses what it does not see.
 */
export const Covering = createContext<((by: LiesOver) => () => void) | null>(null);

/**
 * Says that what calls this lies over the phone screens for as long as it is drawn: in the very
 * commit that takes it away, so before a press can land on what it bares. Says so anew each time
 * `view` changes, when it shows something else in its place. Does nothing anywhere else.
 */
export function useCovering(by: LiesOver, view = ""): void {
    const cover = useContext(Covering);
    // biome-ignore lint/correctness/useExhaustiveDependencies: anew whenever `view` changes
    useLayoutEffect(() => cover?.(by), [cover, by, view]);
}

/** What lies over the phone screens once one more of `by` does. */
export function withCover(over: readonly LiesOver[], by: LiesOver): readonly LiesOver[] {
    return [...over, by];
}

/** What lies over the phone screens once one of `by` is gone: any other of its kind stays. */
export function withoutCover(over: readonly LiesOver[], by: LiesOver): readonly LiesOver[] {
    const at = over.indexOf(by);
    return over.filter((_, place) => place !== at);
}
