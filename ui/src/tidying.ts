import type { Project, Session } from "./api/types";
import { findSession } from "./tree";

// Tidying a session from the phone screens' sheet (`phone/Tidy.tsx`), where there is no pointer to
// show what a row offers, and no menu of a window: what the sheet is open for, when it goes by
// itself, and what may be typed in it. Pure, so it can be tested.

/**
 * What the sheet is open for: an open session, which the tree has as it is now, or a closed one,
 * which the tree does not hold, as the list of its task's closed ones had it.
 */
export type Tidying = { open: number } | { closed: Session };

/**
 * `tidying` once sessions `sessionIds` and tasks `taskIds` are gone from this window: withdrawn if
 * it is one of theirs. Asked about another, it stays.
 */
export function tidyingWithout(
    tidying: Tidying | null,
    sessionIds: number[],
    taskIds: number[],
): Tidying | null {
    if (tidying === null) {
        return null;
    }
    const gone =
        "open" in tidying
            ? sessionIds.includes(tidying.open)
            : sessionIds.includes(tidying.closed.id) || taskIds.includes(tidying.closed.task_id);
    return gone ? null : tidying;
}

/**
 * `tidying` once the tree was read again as `projects`: withdrawn when what it offers is no longer
 * so, as an open session was closed or a closed one opened again elsewhere, or went with its task.
 */
export function tidyingListed(tidying: Tidying | null, projects: Project[]): Tidying | null {
    if (tidying === null) {
        return null;
    }
    if ("open" in tidying) {
        return findSession(projects, tidying.open) ? tidying : null;
    }
    const { id, task_id: taskId } = tidying.closed;
    const task = projects
        .flatMap((project) => project.tasks)
        .find((one) => one.id === taskId && !one.archived);
    const stillClosed = task !== undefined && task.closed > 0 && !findSession(projects, id);
    return stillClosed ? tidying : null;
}

/** The title typed as `typed`, as it is given to a session; `null` for one of nothing but spaces. */
export function titleTyped(typed: string): string | null {
    const title = typed.trim();
    return title === "" ? null : title;
}
