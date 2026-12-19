// Groups of the sample repositories, as the core keeps them (`groups.rs`): a group is a project
// with no repository of its own, a task made in it a folder with a member task in each of its
// repositories, on one branch, each worktree in that folder. The README's sample has none: the
// word `group`, typed in any session's box, adds `shop` of storefront and fsum with one task,
// `checkout`, whose fsum member holds uncommitted work, so removing it is refused until forced.
// A member task cannot be removed, put away or brought back alone, as the core refuses it.

import { membersOf } from "../groups";
import type { Api } from "./client";
import type { AccountChoice, EnvironmentChoice, Project, Session, Task, TaskStart } from "./types";

/** The word that adds the sample group. */
export const GROUP_WORD = "group";

/** The sample group, its repositories and its task. */
export const SAMPLE_GROUP = "shop";
export const SAMPLE_GROUP_MEMBERS = ["storefront", "fsum"];
export const SAMPLE_GROUP_TASK = "checkout";

/** The member of the sample group task that holds uncommitted work. */
const UNCOMMITTED_MEMBER = "fsum";

/** What the sample's groups need of the rest of the mock. */
export interface GroupHost {
    projects(): Project[];
    /**
     * A new task of `project` called `name`, as the core writes one down: a free slot and its
     * address, on `branch`, in `worktree`, its setup still to run.
     */
    task(project: Project, name: string, branch: string, worktree: string): Task;
    /** The branch a new task called `name` is made on, by the user's prefix. */
    branch(name: string): string;
    /** A new session in task `taskId`, which nothing has been said to. */
    newSession(taskId: number): Session;
}

/** Where the core keeps a group's tasks: under the worktrees, as the chats' home. */
function groupFolder(name: string): string {
    return `/Users/you/swarmed/${name}`;
}

/** The repository called `name`, or why it cannot be in a group, as the core says it. */
function memberRepository(projects: Project[], name: string): Project {
    const found = projects.find((project) => project.name === name);
    if (!found) {
        throw new Error(`project \`${name}\` not found`);
    }
    if (found.chats || found.group) {
        throw new Error(`\`${name}\` is not a repository, and only a repository can be in a group`);
    }
    return found;
}

/** Adds group `name` of `members`, refused as the core refuses it. */
export function sampleGroupAdd(projects: Project[], name: string, members: string[]): Project {
    if (projects.some((project) => project.name === name)) {
        throw new Error(`project \`${name}\` already exists`);
    }
    const twice = members.find((one, at) => members.indexOf(one) !== at);
    if (twice !== undefined) {
        throw new Error(`\`${twice}\` is named twice: a group names each repository once`);
    }
    for (const member of members) {
        memberRepository(projects, member);
    }
    if (members.length < 2) {
        throw new Error("a group names at least two repositories");
    }
    const group: Project = {
        id: Math.max(0, ...projects.map((project) => project.id)) + 1,
        name,
        repo_path: groupFolder(name),
        chats: false,
        group: true,
        members: [...members],
        tasks: [],
        has_note: false,
        cloud: [],
        pinned: false,
        muted: false,
    };
    projects.push(group);
    return group;
}

/** A group task and its member tasks, as they were made. */
export interface GroupTaskMade {
    task: Task;
    members: { project: string; task: Task }[];
}

/**
 * Makes task `name` in `group`, or the first name after it free in the group and in every
 * member: the folder, and a member task in each of its repositories on one branch, side by side
 * in it. Each is set up as its repository is; nothing is run here.
 */
export function sampleGroupTaskMade(host: GroupHost, group: Project, name: string): GroupTaskMade {
    const projects = host.projects();
    const taken = (candidate: string) =>
        [group.name, ...group.members].some((one) =>
            projects
                .find((project) => project.name === one)
                ?.tasks.some((task) => task.name === candidate),
        );
    // The first name free in the group and in every member, as the core claims one in all.
    let free = name;
    for (let next = 2; taken(free); next += 1) {
        free = `${name}-${next}`;
    }
    return madeIn(host, group, free);
}

/** Makes task `name`, free everywhere, in `group` and each of its repositories. */
function madeIn(host: GroupHost, group: Project, name: string): GroupTaskMade {
    const projects = host.projects();
    const branch = host.branch(name);
    const folder = `${group.repo_path}/${name}`;
    const task: Task = {
        ...host.task(group, name, branch, folder),
        url: null,
        urls: [],
        stack: null,
        browser: false,
    };
    group.tasks.push(task);
    const members = group.members.map((member) => {
        const repository = memberRepository(projects, member);
        const made: Task = {
            ...host.task(repository, name, branch, `${folder}/${member}`),
            group_task: task.id,
        };
        repository.tasks.push(made);
        return { project: member, task: made };
    });
    return { task, members };
}

/**
 * Adds the sample group `shop`, with its task `checkout` set up and a session in it, as the
 * word `group` does; nothing if there is one already.
 */
export function addSampleGroup(host: GroupHost) {
    const projects = host.projects();
    if (projects.some((project) => project.name === SAMPLE_GROUP)) {
        return;
    }
    const group = sampleGroupAdd(projects, SAMPLE_GROUP, SAMPLE_GROUP_MEMBERS);
    const { task, members } = sampleGroupTaskMade(host, group, SAMPLE_GROUP_TASK);
    for (const one of [task, ...members.map((member) => member.task)]) {
        one.setup = "ok";
        one.setting_up = null;
    }
    const first = host.newSession(task.id);
    first.title = "Take payment in the storefront through fsum's checksums";
    first.agent_session_id = `mock-${first.id}`;
    task.sessions.push(first);
}

/** What the core says of a task that is part of a group's task, by name. */
function memberRefused(projects: Project[], project: string, name: string): Error | null {
    const repository = projects.find((one) => one.name === project);
    const task = repository?.tasks.find((one) => one.name === name && !one.archived);
    if (!task || task.group_task === null) {
        return null;
    }
    const group = projects.find(
        (one) => one.group && one.tasks.some((t) => t.id === task.group_task),
    );
    const home = group?.tasks.find((one) => one.id === task.group_task);
    const said = group && home ? `${group.name} / ${home.name}` : String(task.group_task);
    return new Error(
        `task \`${name}\` is part of the group's task \`${said}\`: do this to that task`,
    );
}

/** The group's task called `name` of `project`, if `project` is a group. */
function groupTask(projects: Project[], project: string, name: string): Task | null {
    const group = projects.find((one) => one.name === project && one.group);
    return group?.tasks.find((one) => one.name === name && !one.archived) ?? null;
}

/** The repository and name of each member of group task `task`. */
function membersNamed(projects: Project[], task: Task): [string, string][] {
    return membersOf(projects, task.id).map(({ repository, task: member }) => [
        repository.name,
        member.name,
    ]);
}

/**
 * The core's refusal while a pin keeps group task `task` of group `project` (`task_unpinned` in
 * `pinned.rs`): its own pin or that of one of its open sessions, then each member's, by the
 * member's repository. A task put away keeps its pin, which keeps nothing there.
 */
function pinRefused(projects: Project[], project: string, task: Task): Error | null {
    const members = membersOf(projects, task.id);
    const all = [
        { repository: project, task },
        ...members.map((one) => ({ ...one, repository: one.repository.name })),
    ];
    for (const { repository, task: one } of all) {
        if (one.pinned && one.done_at === null) {
            return new Error(`task \`${one.name}\` of \`${repository}\` is pinned: unpin it first`);
        }
        const session = one.sessions.find((listed) => listed.pinned);
        if (session) {
            const title = session.title ? ` ("${session.title}")` : "";
            return new Error(
                `session ${session.id}${title} of task \`${one.name}\` is pinned: unpin it first`,
            );
        }
    }
    return null;
}

/** Throws the core's refusal while a pin keeps group task `task` of `project`, before anything. */
function unpinnedOrThrow(projects: Project[], project: string, task: Task) {
    const refused = pinRefused(projects, project, task);
    if (refused) {
        throw refused;
    }
}

/**
 * Removes group task `task` of group `project` with every member, once each one's work is
 * checked: all refused if one holds uncommitted work, unless forced, and whatever is forced
 * while a pin keeps one of them. Resolves to what the removals passed over.
 */
async function groupTaskRemoved(
    projects: Project[],
    taskRemove: Api["taskRemove"],
    removing: { project: string; task: Task; force: boolean },
): Promise<string[]> {
    const { project, task, force } = removing;
    unpinnedOrThrow(projects, project, task);
    const members = membersNamed(projects, task);
    const dirty = members.find(([repository]) => repository === UNCOMMITTED_MEMBER);
    if (!force && task.name === SAMPLE_GROUP_TASK && dirty) {
        throw new Error(`task \`${dirty[1]}\` in ${dirty[0]} has uncommitted changes`);
    }
    const passed: string[] = [];
    for (const [repository, name] of members) {
        passed.push(...(await taskRemove(repository, name, true)));
    }
    passed.push(...(await taskRemove(project, task.name, true)));
    return passed;
}

/**
 * Takes a group's tasks out with their members before the group itself goes; refuses a
 * repository a group names, until the group is removed.
 */
async function groupEmptied(
    projects: Project[],
    taskRemove: Api["taskRemove"],
    name: string,
    force: boolean,
) {
    const naming = projects.find((one) => one.group && one.members.includes(name));
    if (naming) {
        throw new Error(`\`${name}\` is in the group \`${naming.name}\`: remove the group first`);
    }
    const group = projects.find((one) => one.name === name && one.group);
    const tasks = group?.tasks.filter((one) => !one.archived) ?? [];
    for (const task of tasks) {
        unpinnedOrThrow(projects, name, task);
    }
    for (const task of tasks) {
        await groupTaskRemoved(projects, taskRemove, { project: name, task, force });
    }
}

/**
 * Removal as the core does it with groups: a member task is refused, a group task goes with
 * every member once each one's work is checked (all refused if one holds uncommitted work,
 * unless forced, and while a pin keeps the group's task or one of them, forced or not), a group
 * goes with its tasks and leaves its repositories, and a repository a group names is refused
 * until the group is removed.
 */
export function groupsRemoval(
    projects: () => Project[],
    inner: Pick<Api, "projectRemove" | "taskRemove">,
): Pick<Api, "projectRemove" | "taskRemove"> {
    return {
        projectRemove: async (name, force) => {
            await groupEmptied(projects(), inner.taskRemove, name, force);
            return inner.projectRemove(name, force);
        },
        taskRemove: async (project, name, force) => {
            const refused = memberRefused(projects(), project, name);
            if (refused) {
                throw refused;
            }
            const task = groupTask(projects(), project, name);
            return task
                ? groupTaskRemoved(projects(), inner.taskRemove, { project, task, force })
                : inner.taskRemove(project, name, force);
        },
    };
}

/**
 * Putting away and bringing back as the core does it with groups: a member task is refused, and
 * a group task takes every member with it, put away only while no pin keeps it or one of them.
 */
export function groupsPutAway(
    projects: () => Project[],
    inner: Pick<Api, "taskDone" | "taskUndone">,
): Pick<Api, "taskDone" | "taskUndone"> {
    const withMembers = async (
        project: string,
        name: string,
        act: (project: string, name: string) => Promise<string[] | undefined>,
    ) => {
        const refused = memberRefused(projects(), project, name);
        if (refused) {
            throw refused;
        }
        const task = groupTask(projects(), project, name);
        const members = task ? membersNamed(projects(), task) : [];
        const said: string[] = [];
        for (const [repository, member] of members) {
            said.push(...((await act(repository, member)) ?? []));
        }
        said.push(...((await act(project, name)) ?? []));
        return said;
    };
    return {
        taskDone: async (project, name, closeWorkers) => {
            const task = groupTask(projects(), project, name);
            if (task) {
                unpinnedOrThrow(projects(), project, task);
            }
            return withMembers(project, name, (one, task) =>
                inner.taskDone(one, task, closeWorkers),
            );
        },
        taskUndone: async (project, name) => {
            await withMembers(project, name, async (one, task) => {
                await inner.taskUndone(one, task);
                return undefined;
            });
        },
    };
}

/**
 * Makes task `name` of `project` as the core does if `project` is a group, refused for what a
 * group's task cannot take; `null` for anything else, which is made as it always is.
 */
export function groupTaskMake(
    host: GroupHost,
    project: string,
    name: string,
    asked: { branch: string | null; environment: EnvironmentChoice; account: AccountChoice },
): Task | null {
    const group = host.projects().find((one) => one.name === project && one.group);
    if (!group) {
        return null;
    }
    const refused = groupStartRefused(asked.branch, asked.environment, asked.account);
    if (refused) {
        throw refused;
    }
    return sampleGroupTaskMade(host, group, name).task;
}

/**
 * Why the core refuses to start a task in `project` with what was asked, if it is a group and
 * the core does; `null` otherwise.
 */
export function groupStartRefusedIn(
    projects: Project[],
    project: string,
    start: TaskStart,
): Error | null {
    if (!projects.some((one) => one.name === project && one.group)) {
        return null;
    }
    return groupStartRefused(start.branch, start.environment, start.account, start);
}

/**
 * Why the core refuses to make a task in a group with what was asked, if it does: a group's
 * task starts on a new branch, in each repository's own setup, on the main account, from no
 * pull request or issue.
 */
export function groupStartRefused(
    branch: string | null,
    environment: EnvironmentChoice,
    account: AccountChoice,
    start?: Pick<TaskStart, "pull" | "issue" | "tracker_issue">,
): Error | null {
    const refused = (what: string) =>
        new Error(`a group's task cannot take ${what} yet: start it without, or in a repository`);
    if (branch !== null) {
        return refused("an existing branch");
    }
    if (typeof environment === "object") {
        return refused("a named environment");
    }
    if (typeof account === "object") {
        return refused("an account");
    }
    if (start?.pull != null) {
        return refused("a pull request");
    }
    if (start?.issue != null || start?.tracker_issue != null) {
        return refused("an issue");
    }
    return null;
}
