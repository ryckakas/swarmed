// What a pin keeps (#613), as the core has it (`pinned.rs`): a pinned session is not closed or
// deleted, a pinned task, or one with a pinned open session, is not put away or removed, a
// repository with such a task is not removed, and nothing is closed along with another while it
// is pinned. A group's task goes with its members, so a pin on any of them, or on an open
// session of any, keeps all, and the group with them. The pin of a closed session, or of a task
// put away, keeps nothing: neither can be unpinned there. Each function says why, for the
// button it turns off, or `null` when nothing is kept; the core refuses all the same. A window
// elsewhere can take off a session's pin and not a task's, which it is told where to do
// (`pinsHere`). Pure, so it can be tested.

import type { Descendant, Project, Session, Task } from "./api/types";
import { membersOf } from "./groups";
import { capitalized, type Words } from "./wording";

const UNPIN_FIRST = "unpin it first";

/** What to do about a task's own pin, by whether it can be taken off in this window. */
function unpinTask(pinsHere: boolean): string {
    return pinsHere ? UNPIN_FIRST : "unpin it in Swarmed on the Mac";
}

/** Why a session cannot be closed or deleted: its pin. */
export function sessionKept(session: Pick<Session, "pinned">): string | null {
    return session.pinned ? `Pinned: ${UNPIN_FIRST}` : null;
}

/**
 * Why a task cannot be put away or removed: its own pin, or that of one of its open sessions.
 * `pinsHere` is whether this window can take a task's own pin off.
 */
export function taskKept(task: Task, words: Words, pinsHere = true): string | null {
    if (ownPin(task)) {
        return `Pinned: ${unpinTask(pinsHere)}`;
    }
    const session = pinnedSession(task);
    return session
        ? `Its ${words.session} ${quoted(session, words)} is pinned: ${UNPIN_FIRST}`
        : null;
}

/**
 * Why a task cannot be put away or removed, as `taskKept` says, or, for a group's task, why one
 * of its members keeps it, which goes with it: the member's own pin or one of its open
 * sessions', named by the member's repository (`task_unpinned` in `pinned.rs`).
 */
export function kinKept(
    projects: Project[],
    task: Task,
    words: Words,
    pinsHere = true,
): string | null {
    return (
        taskKept(task, words, pinsHere) ??
        membersKept(projects, task, words, { of: null, pinsHere })
    );
}

/**
 * Why a repository or a group cannot be removed: one of its tasks that a pin keeps, a group's
 * by one of its members too.
 */
export function projectKept(projects: Project[], project: Project, words: Words): string | null {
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
        const member = membersKept(projects, one, words, { of: one.name, pinsHere: true });
        if (member) {
            return member;
        }
    }
    return null;
}

/**
 * Why removing a repository or a group, with `task` `null`, or its task `task` is refused;
 * `null` once nothing keeps it, or for a task no longer listed.
 */
export function removalKept(
    projects: Project[],
    project: Project,
    task: string | null,
    words: Words,
): string | null {
    if (task === null) {
        return projectKept(projects, project, words);
    }
    const found = project.tasks.find((one) => one.name === task && !one.archived);
    return found ? kinKept(projects, found, words) : null;
}

/** Why the sessions that work for one cannot be closed along with it: one of them is pinned. */
export function workersKept(under: Descendant[], words: Words): string | null {
    const pinned = under.find((one) => !one.closed && one.session.pinned);
    return pinned
        ? `The ${words.session} ${quoted(pinned.session, words)} is pinned: ${UNPIN_FIRST}`
        : null;
}

/**
 * Why one of group task `task`'s members keeps it: the first, in the group's order, whose own
 * pin or open session's does. With `of`, said for removing the group, naming its task so.
 */
function membersKept(
    projects: Project[],
    task: Task,
    words: Words,
    { of, pinsHere }: { of: string | null; pinsHere: boolean },
): string | null {
    const word = words.terms.task;
    for (const { repository, task: member } of membersOf(projects, task.id)) {
        const where = `${word} in ${repository.name}`;
        const kept = memberKept(
            member,
            of === null ? `its ${where}` : `the ${where} of its ${word} ${of}`,
            words,
            pinsHere,
        );
        if (kept !== null) {
            return kept;
        }
    }
    return null;
}

/** Why member task `member`, said as `where`, keeps its group's task: its pin or a session's. */
function memberKept(member: Task, where: string, words: Words, pinsHere: boolean): string | null {
    if (ownPin(member)) {
        return `${capitalized(where)} is pinned: ${unpinTask(pinsHere)}`;
    }
    const session = pinnedSession(member);
    return session
        ? `The ${words.session} ${quoted(session, words)} of ${where} is pinned: ${UNPIN_FIRST}`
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
