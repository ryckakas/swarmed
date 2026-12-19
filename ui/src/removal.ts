import type { Project, RemoveTarget } from "./api/types";
import { namesSaid } from "./groups";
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
 * What the core says of a repository a group names (`Error::InGroup`) and of a member task asked
 * about alone (`Error::GroupMember`; `groups.rs`).
 */
const IN_GROUP = "remove the group first";
const GROUP_MEMBER = "do this to that task";

/**
 * Whether removing anyway can get past what stopped a removal. It can for unsaved work, which
 * it discards; not for an agent another Swarmed runs in the worktree, which only that one can
 * stop, nor for a pin, which keeps it however it is asked: one set elsewhere since the window
 * last heard (`pinned.ts`); nor for a group that names the repository, or a member task, which
 * goes only with its group's task.
 */
export function anywayHelps(problem: string): boolean {
    return ![RUNS_ELSEWHERE, PINNED, IN_GROUP, GROUP_MEMBER].some((said) => problem.includes(said));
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

/** How many tasks, in words: "1 task", "3 tasks". */
function tasksCounted(count: number): string {
    return count === 1 ? "1 task" : `${count} tasks`;
}

/**
 * What goes with a group: its `open` tasks, each with its task in every one of its
 * repositories, or, with none, only the group's notes.
 */
function groupTasksGo(open: number, words: Words): string {
    const { task, tasks, repositories, worktrees } = words.terms;
    if (open === 0) {
        return `It has no ${tasks}: only your notes on it are deleted.`;
    }
    const counted = open === 1 ? `1 ${task}` : `${open} ${tasks}`;
    return `Its ${counted}, each with its ${task} in every one of its ${repositories}, their ${worktrees} and ${words.session}s, and your notes on it are deleted.`;
}

/**
 * What the removal dialog says about a group: its tasks go, each with its members, and its
 * repositories stay.
 */
function groupRemoval(project: Project, open: number, words: Words): RemovalWording {
    const { group, repositories, tasks, branches } = words.terms;
    return {
        title: `Remove the ${group} ${project.name} from Swarmed?`,
        what: `${groupTasksGo(open, words)} The ${repositories} themselves (${namesSaid(project.members)}) stay, with their own ${tasks} and ${branches}.`,
        action: `Remove ${group}`,
    };
}

/**
 * What the removal dialog says about a group's task: it goes with its task in each of its
 * repositories, `members` by name, all together once each one's work is checked.
 */
function groupTaskRemoval(
    target: RemoveTarget & { task: string },
    branch: string | undefined,
    members: string[],
    words: Words,
): RemovalWording {
    const { group, task } = words.terms;
    const each = members.length > 0 ? `in ${namesSaid(members)}` : "in each repository";
    return {
        title: `Remove the ${group} ${task} ${target.project}/${target.task}?`,
        what: `It goes with its task ${each}, all together: each one's work is checked first, and uncommitted work in one keeps them all unless you remove anyway. Their worktrees, its folder, its sessions and your note on it are deleted, and so is ${branch ? `the branch ${branch}` : "the branch"} in each, unless commits on it are on neither the base nor a remote. A branch on a remote stays.`,
        action: `Remove ${group} ${task}`,
    };
}

/**
 * What the removal dialog says about a repository, a group, one of their tasks, or a chat, from
 * the tree as it is now; its button in the style's words. A group's task names its members'
 * repositories, `members`.
 */
export function removalWording(
    target: RemoveTarget,
    project: Project,
    words: Words,
    members: string[] = [],
): RemovalWording {
    const tasks = project.tasks.filter((task) => !task.archived);
    if (target.task === null && project.group) {
        return groupRemoval(project, tasks.length, words);
    }
    if (target.task === null) {
        return {
            title: `Remove ${project.name} from Swarmed?`,
            what: `Its ${tasksCounted(tasks.length)}, their worktrees and sessions, and your notes on it are deleted. The repository itself and its branches stay as they are.`,
            action: `Remove ${words.terms.repository}`,
        };
    }
    if (project.group) {
        const branch = tasks.find((task) => task.name === target.task)?.branch;
        return groupTaskRemoval({ ...target, task: target.task }, branch, members, words);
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
    members: string[] = [],
): RemovalWording {
    return underWay[removalKey(target)] ?? removalWording(target, project, words, members);
}

/**
 * What a row's × is called: removing a repository or a group from Swarmed, or one of their
 * tasks, or a chat. `target` is what it asks about (`removalTarget`): a member task's group
 * task, and `project` that target's project.
 */
export function removeButtonLabel(
    target: RemoveTarget,
    project: Pick<Project, "chats" | "group"> | undefined,
    words: Words,
): string {
    if (target.task === null) {
        return `Remove ${target.project} from Swarmed`;
    }
    if (project?.chats) {
        return `Remove the ${words.chat} ${target.task}`;
    }
    if (project?.group) {
        return `Remove the ${words.terms.group} ${words.terms.task} ${target.project}/${target.task}`;
    }
    return `Remove the ${words.terms.task} ${target.task}`;
}
