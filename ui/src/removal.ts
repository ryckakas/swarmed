import type { Project, RemoveTarget } from "./api/types";
import type { Words } from "./wording";

/**
 * What the core says when another Swarmed on the same data, such as the command line, runs the
 * agent of a session it was asked about (`Error::RunsElsewhere`).
 */
const RUNS_ELSEWHERE = "runs in another Swarmed";

/**
 * What the core says of a session or task a pin keeps (`Error::SessionPinned`,
 * `Error::TaskPinned`; `pinned.rs`).
 */
const PINNED = "is pinned: unpin it first";

/**
 * Whether removing anyway can get past what stopped a removal. It can for unsaved work, which
 * it discards; not for an agent another Swarmed runs in the worktree, which only that one can
 * stop, nor for a pin, which keeps it however it is asked: one set elsewhere since the window
 * last heard (`pinned.ts`).
 */
export function anywayHelps(problem: string): boolean {
    return !(problem.includes(RUNS_ELSEWHERE) || problem.includes(PINNED));
}

/**
 * What the core says of a task's setup that removing the task stopped (`Error::SetupStopped`):
 * no failure, since the task was removed on purpose.
 */
const REMOVED_WHILE_SET_UP = "because its task was removed";

/** Whether `problem` only says that the task being set up was removed meanwhile. */
export function removedWhileSetUp(problem: unknown): boolean {
    return String(problem).includes(REMOVED_WHILE_SET_UP);
}

/** What the removal dialog says of what stopped the last attempt. */
export function refusalSaid(problem: string): string {
    return anywayHelps(problem)
        ? `Not removed: ${problem}. Removing anyway discards that work.`
        : `Not removed: ${problem}.`;
}

/** What names a removal: a repository, or one of its tasks. */
export function removalKey(target: RemoveTarget): string {
    return `${target.project}/${target.task ?? ""}`;
}

/** What the removal dialog says: its title, what goes with what is removed, and its button. */
export interface RemovalWording {
    title: string;
    what: string;
    action: string;
}

/**
 * What the removal dialog says about a repository, one of its tasks, or a chat, from the tree as
 * it is now; its button in the style's words.
 */
export function removalWording(
    target: RemoveTarget,
    project: Project,
    words: Words,
): RemovalWording {
    const tasks = project.tasks.filter((task) => !task.archived);
    if (target.task === null) {
        const worktrees = tasks.length === 1 ? "1 task" : `${tasks.length} tasks`;
        return {
            title: `Remove ${project.name} from Swarmed?`,
            what: `Its ${worktrees}, their worktrees and sessions, and your notes on it are deleted. The repository itself and its branches stay as they are.`,
            action: `Remove ${words.terms.repository}`,
        };
    }
    if (project.chats) {
        return {
            title: `Remove the ${words.chat} ${target.task}?`,
            what: `Its folder, its sessions and your note on it are deleted. A folder something was written into is kept, unless you remove it anyway.`,
            action: `Remove ${words.chat}`,
        };
    }
    const branch = tasks.find((task) => task.name === target.task)?.branch;
    return {
        title: `Remove the task ${target.task}?`,
        what: `Its worktree, its sessions and your note on it are deleted, and so is ${branch ? `the branch ${branch}` : "its branch"}, unless commits on it are on neither the base nor a remote. A branch on a remote stays.`,
        action: `Remove ${words.terms.task}`,
    };
}

/**
 * What the removal dialog shows. While the removal is under way, what it said as the user
 * confirmed it (`underWay`, the store's `removals`): the core changes the tree as it removes,
 * archiving a task first and taking a repository's tasks one by one, and another Swarmed may
 * change it too, but nothing shown moves. Before that, and once a removal was refused, what the
 * tree says now.
 */
export function removalShown(
    target: RemoveTarget,
    project: Project,
    words: Words,
    underWay: Readonly<Record<string, RemovalWording>>,
): RemovalWording {
    return underWay[removalKey(target)] ?? removalWording(target, project, words);
}
