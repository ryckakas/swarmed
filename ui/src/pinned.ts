// What a pin keeps (#613), as the core has it (`pinned.rs`): a pinned session is not closed or
// deleted, a pinned task, or one with a pinned open session, is not put away or removed, a
// repository with such a task is not removed, and nothing is closed along with another while it
// is pinned. The pin of a closed session, or of a task put away, keeps nothing: neither can be
// unpinned there. Each function says why, for the button it turns off, or `null` when nothing
// is kept; the core refuses all the same. Pure, so it can be tested.

import type { Descendant, Project, Session, Task } from "./api/types";
import type { Words } from "./wording";

const UNPIN_FIRST = "unpin it first";

/** Why a session cannot be closed or deleted: its pin. */
export function sessionKept(session: Pick<Session, "pinned">): string | null {
    return session.pinned ? `Pinned: ${UNPIN_FIRST}` : null;
}

/** Why a task cannot be put away or removed: its own pin, or that of one of its open sessions. */
export function taskKept(task: Task, words: Words): string | null {
    if (ownPin(task)) {
        return `Pinned: ${UNPIN_FIRST}`;
    }
    const session = pinnedSession(task);
    return session
        ? `Its ${words.session} ${quoted(session, words)} is pinned: ${UNPIN_FIRST}`
        : null;
}

/** Why a repository cannot be removed: one of its tasks that a pin keeps. */
export function projectKept(project: Project, words: Words): string | null {
    const task = words.terms.task;
    for (const one of project.tasks.filter((listed) => !listed.archived)) {
        if (ownPin(one)) {
            return `Its ${task} ${one.name} is pinned: ${UNPIN_FIRST}`;
        }
        const session = pinnedSession(one);
        if (session) {
            const which = `The ${words.session} ${quoted(session, words)} of its ${task} ${one.name}`;
            return `${which} is pinned: ${UNPIN_FIRST}`;
        }
    }
    return null;
}

/**
 * Why removing a repository, with `task` `null`, or its task `task` is refused; `null` once
 * nothing keeps it, or for a task no longer listed.
 */
export function removalKept(project: Project, task: string | null, words: Words): string | null {
    if (task === null) {
        return projectKept(project, words);
    }
    const found = project.tasks.find((one) => one.name === task && !one.archived);
    return found ? taskKept(found, words) : null;
}

/** Why the sessions that work for one cannot be closed along with it: one of them is pinned. */
export function workersKept(under: Descendant[], words: Words): string | null {
    const pinned = under.find((one) => !one.closed && one.session.pinned);
    return pinned
        ? `The ${words.session} ${quoted(pinned.session, words)} is pinned: ${UNPIN_FIRST}`
        : null;
}

/** Whether a task's own pin keeps it: one put away keeps its pin, which keeps nothing there. */
function ownPin(task: Task): boolean {
    return task.pinned && task.done_at === null;
}

/** The first of a task's open sessions that is pinned. */
function pinnedSession(task: Task): Session | undefined {
    return task.sessions.find((session) => session.pinned);
}

function quoted(session: Pick<Session, "title">, words: Words): string {
    return `“${session.title || words.untitled}”`;
}
