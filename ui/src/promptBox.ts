import type { Project } from "./api/types";
import { withMessage } from "./pulls";
import { firstPlaceholder } from "./slash";
import { findSession } from "./tree";

// Which message box a saved prompt goes into from outside it, such as from the command palette,
// and where in it: never sent, only put there for the user to read, fill in and send.

/** A message box a prompt can be put into: a session's, by the session's id, or New task's. */
export type PromptBox = number | "new-task";

/** What of the window decides which message box is on screen. */
export interface PromptPlace {
    projects: Project[];
    panes: number[];
    selectedSessionId: number | null;
    /** The pull requests on screen in the centre, which has no message box then. */
    reviewing: { project: string } | null;
    /** The sub-agent shown in a pane in place of its session's conversation and box. */
    subView: { sessionId: number } | null;
    /** The session of a session's own window, which never shows New task. */
    windowOf: number | null;
}

/**
 * The message box on screen a prompt goes into: the focused session's, or New task's when the
 * centre shows no session, as `SessionPane` draws them. `null` when none is there:
 * pull requests in the centre, a sub-agent shown in the focused pane, or an interactive
 * helper there, which has a terminal and no box. A session's terminal shown in place of its
 * box still counts: putting a prompt in brings the box back.
 */
export function promptBox(place: PromptPlace): PromptBox | null {
    if (place.reviewing !== null) {
        return null;
    }
    const shown = place.panes.some((id) => findSession(place.projects, id) !== undefined);
    if (!shown) {
        return place.windowOf === null ? "new-task" : null;
    }
    const session = findSession(place.projects, place.selectedSessionId);
    if (!session || session.interactive || place.subView?.sessionId === session.id) {
        return null;
    }
    return session.id;
}

/** What a session's box holds once a prompt is put in, and what to select in it then. */
export interface PromptPlaced {
    value: string;
    /** The prompt's first place to fill in, or else the very end, where the caret goes. */
    select: [number, number];
}

/**
 * Session box `typed` with `prompt` put in after what is typed (`withMessage`), its first
 * `{{…}}` selected to be filled in, or the caret at the end if it has none.
 */
export function promptPlaced(typed: string, prompt: string): PromptPlaced {
    const value = withMessage(typed, prompt);
    const start = value.length - prompt.length;
    const place = firstPlaceholder(prompt);
    const select: [number, number] = place
        ? [start + place[0], start + place[1]]
        : [value.length, value.length];
    return { value, select };
}
