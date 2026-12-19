// Groups of repositories: two or more repositories already added, named together. The core keeps
// a group as a project of its own with no repository, as it keeps the chats' home. A task made
// in a group (a group task) is a folder with sessions, as a chat is; each member repository gets
// an ordinary task, its member task, whose worktree is in that folder and whose `group_task` is
// the group task's id. Member tasks are listed under their own repositories, and the core
// refuses to remove, put away or bring back one alone: that goes through its group task. Pure,
// so it can be tested.

import type { Project, RemoveTarget, Task } from "./api/types";
import { setupState } from "./setup";
import type { Words } from "./wording";

/** How many repositories a group names at least, as the core holds it to. */
export const GROUP_MEMBERS_AT_LEAST = 2;

/** The groups, in the core's order. */
export function groupsOf(projects: Project[]): Project[] {
    return projects.filter((project) => project.group);
}

/** The group called `name`, if there is one. */
export function groupNamed(projects: Project[], name: string): Project | undefined {
    return groupsOf(projects).find((project) => project.name === name);
}

/**
 * Whether `project` has a repository of its own, and so takes what only a repository has: a
 * branch to start from, an environment, an account, issues, changes and the cloud. Neither the
 * chats' home nor a group has one.
 */
export function hasRepository(project: Pick<Project, "chats" | "group">): boolean {
    return !(project.chats || project.group);
}

/** Whether the project called `name` has a repository of its own (`hasRepository`). */
export function repositoryNamed(projects: Project[], name: string): boolean {
    const project = projects.find((one) => one.name === name);
    return project !== undefined && hasRepository(project);
}

/** A member task, with the repository it is listed under. */
export interface MemberTask {
    repository: Project;
    task: Task;
}

/**
 * The member tasks of group task `taskId`, in its group's order of repositories: one of a
 * repository the group no longer names, which the core never leaves, comes last.
 */
export function membersOf(projects: Project[], taskId: number): MemberTask[] {
    const found = projects.flatMap((repository) =>
        repository.tasks
            .filter((task) => task.group_task === taskId && !task.archived)
            .map((task) => ({ repository, task })),
    );
    const group = groupOfTask(projects, taskId);
    const order = group?.members ?? [];
    const at = (member: MemberTask) => {
        const index = order.indexOf(member.repository.name);
        return index === -1 ? order.length : index;
    };
    return [...found].sort((a, b) => at(a) - at(b));
}

/** The group a task belongs to as its group task, if it is one. */
function groupOfTask(projects: Project[], taskId: number): Project | undefined {
    return groupsOf(projects).find((group) => group.tasks.some((task) => task.id === taskId));
}

/**
 * The member tasks a removal of `target` takes with it: every member of a group's task, or of
 * each task of a group removed; none for anything else.
 */
export function membersRemovedWith(projects: Project[], target: RemoveTarget): MemberTask[] {
    const group = groupNamed(projects, target.project);
    if (!group) {
        return [];
    }
    const tasks = group.tasks.filter(
        (task) => !task.archived && (target.task === null || task.name === target.task),
    );
    return tasks.flatMap((task) => membersOf(projects, task.id));
}

/** A group task, with its group. */
export interface GroupTask {
    group: Project;
    task: Task;
}

/** The group task member task `task` belongs to; `null` for a task that is no member. */
export function groupTaskOf(projects: Project[], task: Pick<Task, "group_task">): GroupTask | null {
    const id = task.group_task;
    if (id === null) {
        return null;
    }
    for (const group of groupsOf(projects)) {
        const found = group.tasks.find((one) => one.id === id);
        if (found) {
            return { group, task: found };
        }
    }
    return null;
}

/**
 * What a removal asked from task `target` is about: a member task's is its group task's, since
 * the core removes a member only with the others; anything else is as asked.
 */
export function removalTarget(projects: Project[], target: RemoveTarget): RemoveTarget {
    if (target.task === null) {
        return target;
    }
    const repository = projects.find((one) => one.name === target.project);
    const task = repository?.tasks.find((one) => one.name === target.task && !one.archived);
    const home = task ? groupTaskOf(projects, task) : null;
    return home ? { project: home.group.name, task: home.task.name } : target;
}

/**
 * Where putting a task away or bringing it back goes: a member task's group task, which takes
 * every member with it, since the core refuses a member alone; any other task as asked.
 */
export function throughGroupTask(
    projects: Project[],
    project: string,
    task: string,
): { project: string; task: string } {
    const target = removalTarget(projects, { project, task });
    return { project: target.project, task: target.task ?? task };
}

/** What a group task's Repositories section shows of one member. */
export interface MemberRow {
    repository: string;
    task: string;
    branch: string;
    worktree: string;
    /** Its setup, in a few words: set up, setting up, failed with why. */
    setup: string;
    /** Whether its setup failed or was cut short, which the row marks. */
    failed: boolean;
    /** The member task itself, which the row opens. */
    member: MemberTask;
}

/** How a member task's setup stands, in a few words, and whether that is a failure. */
export function memberSetupSaid(task: Pick<Task, "setup" | "setting_up" | "setup_reason">): {
    said: string;
    failed: boolean;
} {
    switch (setupState(task)) {
        case "running":
            return { said: "Setting up…", failed: false };
        case "elsewhere":
            return { said: "Setting up in another Swarmed…", failed: false };
        case "interrupted":
            return { said: "Setup was interrupted", failed: true };
        case "failed":
            return {
                said: `Setup failed: ${task.setup_reason ?? "it did not finish"}`,
                failed: true,
            };
        default:
            return { said: "Set up", failed: false };
    }
}

/** The rows of group task `taskId`'s Repositories section, one per member, in the group's order. */
export function memberRows(projects: Project[], taskId: number): MemberRow[] {
    return membersOf(projects, taskId).map((member) => {
        const { repository, task } = member;
        const { said, failed } = memberSetupSaid(task);
        return {
            repository: repository.name,
            task: task.name,
            branch: task.branch,
            worktree: task.worktree_path,
            setup: said,
            failed,
            member,
        };
    });
}

/**
 * The one branch a group task's members are on, as they were made; `null` while it has none to
 * show, or if they differ, which the core never makes but a member's own move can.
 */
export function sharedBranch(members: MemberTask[]): string | null {
    const branches = new Set(members.map((member) => member.task.branch));
    const [only] = [...branches];
    return branches.size === 1 && only !== undefined ? only : null;
}

/** What a member task's row and panel say of the group task it belongs to. */
export function memberOfSaid(home: GroupTask, words: Words): string {
    return `Part of the ${words.terms.group} ${words.terms.task} ${home.group.name}/${home.task.name}`;
}

/** Why a group cannot be added as it is filled in, before the core is asked; `null` if it can. */
export function groupAddProblem(
    projects: Project[],
    name: string,
    members: string[],
    words: Words,
): string | null {
    const trimmed = name.trim();
    if (trimmed === "") {
        return `Name the ${words.terms.group}.`;
    }
    if (projects.some((project) => project.name === trimmed)) {
        return `Something is called ${trimmed} already.`;
    }
    if (new Set(members).size < GROUP_MEMBERS_AT_LEAST) {
        return `Tick at least ${GROUP_MEMBERS_AT_LEAST} ${words.terms.repositories}.`;
    }
    return null;
}

/** `members` with `name` ticked or unticked, in the order the repositories are listed in. */
export function memberTicked(
    listed: string[],
    members: string[],
    name: string,
    ticked: boolean,
): string[] {
    const kept = new Set(members);
    if (ticked) {
        kept.add(name);
    } else {
        kept.delete(name);
    }
    return listed.filter((one) => kept.has(one));
}

/** Names as a sentence lists them: "fsum", "fsum and storefront", "a, b and c". */
export function namesSaid(names: string[]): string {
    const last = names.at(-1);
    if (names.length < 2 || last === undefined) {
        return names.join("");
    }
    return `${names.slice(0, -1).join(", ")} and ${last}`;
}

/** What a group's row says under the pointer: what it is and which repositories it names. */
export function groupSaid(group: Pick<Project, "name" | "members">, words: Words): string {
    return `The ${words.terms.group} ${group.name}: ${group.members.join(", ")}`;
}
