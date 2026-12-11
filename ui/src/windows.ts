// Sessions in windows of their own: which session a window is for, and what popping one out of
// the main window and closing its window again change there. Pure, so it can be tested; the
// store keeps the main window's list (`windowed`, in memory only) and the app crate the windows
// themselves (`crates/app/src/windows.rs`). A session is in one place at a time: in one of the
// main window's panes, in a window of its own, or neither.

import { type Panes, withoutSessions } from "./panes";

/**
 * The session a window is for, from its address's query (`?session=<id>`), as the app opens a
 * session's own window; `null` for the main window, which has none.
 */
export function sessionOfWindow(search: string): number | null {
    const said = new URLSearchParams(search).get("session");
    if (said === null || !/^\d+$/.test(said)) {
        return null;
    }
    const id = Number(said);
    return Number.isSafeInteger(id) && id > 0 ? id : null;
}

/** The main window's panes and the sessions in windows of their own. */
export interface Placed extends Panes {
    windowed: number[];
}

/**
 * What popping session `id` out into a window of its own changes in the main window: it leaves
 * whichever pane held it, passing a focus it had to a neighbour as a session going does, and is
 * listed among the windowed. It is not gone: only somewhere else.
 */
export function poppedOut(
    panes: number[],
    focused: number | null,
    windowed: number[],
    id: number,
): Placed {
    const after = withoutSessions(panes, focused, [id]);
    return { ...after, windowed: windowed.includes(id) ? windowed : [...windowed, id] };
}

/** The windowed sessions once session `id`'s window closed; the same list if it had none. */
export function windowClosed(windowed: number[], id: number): number[] {
    return windowed.includes(id) ? windowed.filter((each) => each !== id) : windowed;
}

/**
 * The sessions on screen, in any pane of the main window or in a window of their own: those the
 * count over the sidebar leaves out and the sidebar tints.
 */
export function onScreen(panes: readonly number[], windowed: readonly number[]): number[] {
    return [...panes, ...windowed.filter((id) => !panes.includes(id))];
}
