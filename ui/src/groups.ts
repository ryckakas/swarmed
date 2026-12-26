// Groups of repositories: two or more repositories already added, named together. The core keeps
// a group as a project of its own with no repository, as it keeps the chats' home. A task made
// in a group (a group task) is a folder with sessions, as a chat is; each member repository gets
// an ordinary task, its member task, whose worktree is in that folder and whose `group_task` is
// the group task's id. Member tasks are listed under their own repositories, and the core
// refuses to remove, put away or bring back one alone: that goes through its group task. A group
// task's panel shows each member's changes, commits and pull request, a card each, and its
// session hears of the members' pull requests, naming the repository. A turn of a group task's
// session changes files in every member: the core names each by its path in the group task's
// folder, which the window lists by repository (`filesByRepository`). Pure, so it can be tested.

import type { Project, Pull, RemoveTarget, SiblingLink, Task } from "./api/types";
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

/**
 * Whether a task of `project` has changes to show: its own repository's, or for a group's task those
 * of its members. A chat has no repository, and so none.
 */
export function hasChanges(project: Pick<Project, "chats" | "group">): boolean {
    return hasRepository(project) || project.group;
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

/**
 * The group task session `sessionId` works in, if it is one of a group task's open sessions:
 * whose turns and rewinds take every member at once. `null` for any other session.
 */
export function groupTaskOfSession(projects: Project[], sessionId: number): GroupTask | null {
    for (const group of groupsOf(projects)) {
        const task = group.tasks.find((one) =>
            one.sessions.some((session) => session.id === sessionId),
        );
        if (task) {
            return { group, task };
        }
    }
    return null;
}

/**
 * The folder a member's worktree has in its group task's folder: the last part of its path, the
 * repository's name, as the core names it (`folder_of`). A group session's turn names each file
 * by its path in the group task's folder, which starts with it: `storefront/src/x.ts`.
 */
export function memberFolder(task: Pick<Task, "worktree_path">): string {
    return (
        task.worktree_path
            .split("/")
            .filter((part) => part !== "")
            .at(-1) ?? ""
    );
}

/**
 * What stands before a path of task `taskId`'s worktree in what is said to session `sessionId`: a
 * member's folder and a slash, where the session is one of its group's task and works in the
 * folder that holds every member's; nothing for a session of the task's own.
 */
export function folderSeenFrom(projects: Project[], sessionId: number, taskId: number): string {
    const home = groupTaskOfSession(projects, sessionId);
    const member = home && membersOf(projects, home.task.id).find(({ task }) => task.id === taskId);
    const folder = member ? memberFolder(member.task) : "";
    return folder === "" ? "" : `${folder}/`;
}

/** A file of a group session's turn, under its repository's heading. */
export interface RepositoryFile<T> {
    /** The file as the core gave it, its path in the group task's folder, which reads it. */
    file: T;
    /** Its path as shown: without its repository's folder, or whole under no member's. */
    shown: string;
}

/** The files of a group session's turn in one repository. */
export interface RepositoryFiles<T> {
    /** The member's repository; `null` for the files under no member's folder. */
    repository: string | null;
    files: RepositoryFile<T>[];
}

/**
 * The files of a group session's turn, each named by its path in the group task's folder
 * (`storefront/src/x.ts`), split by repository: one list per member with a file, in the group's
 * order (`members`, as `membersOf` gives them), each shown without its folder, then any under no
 * member's folder, shown whole, in a last list of their own.
 */
export function filesByRepository<T extends { path: string }>(
    files: T[],
    members: MemberTask[],
): RepositoryFiles<T>[] {
    const lists: (RepositoryFiles<T> & { repository: string; folder: string })[] = members.map(
        (member) => ({
            repository: member.repository.name,
            folder: `${memberFolder(member.task)}/`,
            files: [],
        }),
    );
    const elsewhere: RepositoryFile<T>[] = [];
    for (const file of files) {
        const list = lists.find(({ folder }) => folder !== "/" && file.path.startsWith(folder));
        if (list) {
            list.files.push({ file, shown: file.path.slice(list.folder.length) });
        } else {
            elsewhere.push({ file, shown: file.path });
        }
    }
    const kept = lists.flatMap(({ repository, files: listed }) =>
        listed.length > 0 ? [{ repository, files: listed }] : [],
    );
    return elsewhere.length > 0 ? [...kept, { repository: null, files: elsewhere }] : kept;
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

/** What a group task's panel shows of one member, at the top of its card. */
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

/**
 * What a member's card says beside its repository's name: its branch, but folded, where its
 * setup is out of sight, a setup that runs, failed or was cut short in its place.
 */
export function memberHeadSaid(
    row: Pick<MemberRow, "branch" | "setup" | "member">,
    folded: boolean,
): { said: string; of: "branch" | "setup" } {
    return folded && setupState(row.member.task) !== "done"
        ? { said: row.setup, of: "setup" }
        : { said: row.branch, of: "branch" };
}

/** What group task `taskId`'s panel shows of each member, in the group's order. */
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

/** What putting a member task away does: its group's task goes, and every member with it. */
export function groupPutAwaySaid(home: GroupTask, words: Words): string {
    return `${memberOfSaid(home, words)}: that one is put away, with every member.`;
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

/** Some of a group session's files, named by repository, and how many more are counted. */
export interface NamedByRepository<T> {
    lists: RepositoryFiles<T>[];
    /** How many of the files are not named, counted after every list. */
    more: number;
}

/**
 * Up to `limit` of a group session's files, by repository (`filesByRepository`), chosen once
 * grouped: the first repositories' in the group's order first, so that those left unnamed are
 * the last ones', counted after every list and never under one.
 */
export function namedByRepository<T extends { path: string }>(
    files: T[],
    members: MemberTask[],
    limit: number,
): NamedByRepository<T> {
    const lists: RepositoryFiles<T>[] = [];
    let named = 0;
    for (const list of filesByRepository(files, members)) {
        const kept = list.files.slice(0, Math.max(0, limit - named));
        if (kept.length > 0) {
            lists.push({ repository: list.repository, files: kept });
            named += kept.length;
        }
    }
    return { lists, more: files.length - named };
}

/** The pull requests of the window, by task id, as the store keeps them (`pulls`). */
export type PullsByTask = Record<number, Pull | null>;

/** The pull request of each member of group task `taskId`, as last read, in the group's order. */
export function memberPulls(
    projects: Project[],
    pulls: PullsByTask,
    taskId: number,
): (Pull | null)[] {
    return membersOf(projects, taskId).map(({ task }) => pulls[task.id] ?? null);
}

/** A pull request as a group names it, by its repository: "storefront#421". */
export function pullNamed(repository: string, number: number): string {
    return `${repository}#${number}`;
}

/** A sibling of a member task, with its pull request. */
export interface SiblingPull {
    repository: string;
    task: Task;
    pull: Pull;
}

/**
 * The open pull requests of member task `task`'s siblings, as last read, in the group's order:
 * those a new one of its own is linked from. None for a task that is no member.
 */
export function openSiblingPulls(
    projects: Project[],
    pulls: PullsByTask,
    task: Pick<Task, "id" | "group_task">,
): SiblingPull[] {
    if (task.group_task === null) {
        return [];
    }
    return membersOf(projects, task.group_task).flatMap(({ repository, task: sibling }) => {
        const pull = pulls[sibling.id] ?? null;
        return sibling.id !== task.id && pull?.state === "open"
            ? [{ repository: repository.name, task: sibling, pull }]
            : [];
    });
}

/** The box that links a new pull request from its siblings': "Link it from api#12 and web#7 too". */
export function linkSiblingsSaid(siblings: SiblingPull[]): string {
    const named = siblings.map(({ repository, pull }) => pullNamed(repository, pull.number));
    return `Link it from ${namesSaid(named)} too`;
}

/**
 * What is said once a new pull request could not be linked from some of its siblings', each
 * with `gh`'s words; `null` when none failed.
 */
export function linkFailuresSaid(links: SiblingLink[], words: Words): string | null {
    const failed = links.filter((link) => link.outcome === "failed");
    if (failed.length === 0) {
        return null;
    }
    const each = failed.map((link) => {
        const named = pullNamed(link.repository, link.number);
        return link.why ? `${named} (${link.why})` : named;
    });
    return `The ${words.terms.pullRequest} is open, but it could not be linked from ${namesSaid(each)}.`;
}

/**
 * What is said once a new pull request opened, but linking it from its siblings' was refused as
 * a whole, with the core's words.
 */
export function linkRefusedSaid(why: string, words: Words): string {
    return `The ${words.terms.pullRequest} is open, but it could not be linked from its siblings: ${why}`;
}

/**
 * The member of group task `taskId` whose pull request, as last read, is at `url`: the one a line
 * of the group task's session about that pull request is of. `null` if none is.
 */
export function memberWithPull(
    projects: Project[],
    pulls: PullsByTask,
    taskId: number,
    url: string,
): MemberTask | null {
    return membersOf(projects, taskId).find(({ task }) => pulls[task.id]?.url === url) ?? null;
}

/** Whose pull request a line of a session's news is of, as last read. */
export interface PullNewsOf {
    /** The repository and the task whose pull request it is: a member's, in a group task's session. */
    project: string;
    task: Task;
    /** In a group task's session, the member's repository, which names the pull request; else `null`. */
    repository: string | null;
    pull: Pull | null;
}

/**
 * The repository a pull request's address names: `storefront` of
 * `https://github.com/example/storefront/pull/421`. `null` for an address of no such shape.
 */
export function repositoryOfPull(url: string): string | null {
    return /^https?:\/\/[^/]+\/[^/]+\/([^/]+)\/pull\/\d+/.exec(url)?.[1] ?? null;
}

/**
 * Whose pull request the line about the one at `url` in a session of task `home` is of: in a
 * group task's session, the member's whose pull request is at that address; else the task's own.
 * In a group task's session, news of a pull request no member keeps is still named by the
 * repository its address names, as the core's notice names it.
 */
export function pullNewsOf(
    projects: Project[],
    pulls: PullsByTask,
    home: { project: Project; task: Task },
    url: string,
): PullNewsOf {
    const { group } = home.project;
    const member = group ? memberWithPull(projects, pulls, home.task.id, url) : null;
    if (member) {
        const { repository, task } = member;
        const pull = pulls[task.id] ?? null;
        return { project: repository.name, task, repository: repository.name, pull };
    }
    const { project, task } = home;
    const repository = group ? repositoryOfPull(url) : null;
    return { project: project.name, task, repository, pull: pulls[task.id] ?? null };
}
