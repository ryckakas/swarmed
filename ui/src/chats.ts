// The chats: sessions with no repository. The core keeps them as the tasks of a project of
// their own, under a name no repository can have, and the window lists them apart.

import type { BranchChoices, Project } from "./api/types";
import type { Choice } from "./autocomplete";
import { groupNamed, groupsOf } from "./groups";
import type { Words } from "./wording";

/**
 * The name the core keeps the chats under (`CHATS` in `chats.rs`). A repository's name
 * starts with a letter or a digit, so none is ever called this; what the window calls the
 * chats is a word of the style, never this name.
 */
export const CHATS = ".chats";

/** Where the chats are kept, once there is a chat. */
export function chatsOf(projects: Project[]): Project | undefined {
    return projects.find((project) => project.chats);
}

/**
 * The repositories, without the chats or the groups, neither of which has a repository: what
 * whatever needs one lists (secrets, watches, schedules, actions, accounts).
 */
export function repositoriesOf(projects: Project[]): Project[] {
    return projects.filter((project) => !(project.chats || project.group));
}

/** The repositories and the groups, in the core's order: every project but the chats' home. */
export function placesOf(projects: Project[]): Project[] {
    return projects.filter((project) => !project.chats);
}

/**
 * The projects in the order the sidebar draws them: the chats first, then the repositories and
 * the groups, in the core's order.
 */
export function inSidebarOrder(projects: Project[]): Project[] {
    const chats = chatsOf(projects);
    return chats ? [chats, ...placesOf(projects)] : placesOf(projects);
}

/**
 * The existing branch a new task is asked to start on, or `null` for a new one. A chat has
 * no branch, whatever was picked for a repository before: the core refuses one for it.
 */
export function branchAsked(
    repository: Project | null,
    branch: string,
    newBranch: string,
): string | null {
    return repository && branch !== newBranch ? branch : null;
}

/**
 * The choices of branch a new task in a repository is offered: a new branch, `newBranch`, said
 * as `newLabel` and offered whatever is typed, then each of the `existing` ones by its name.
 */
export function branchChoiceList(
    existing: string[],
    newBranch: string,
    newLabel: string,
): Choice[] {
    const named = existing.map((branch): Choice => ({ value: branch, label: branch }));
    return [{ value: newBranch, label: newLabel, always: true }, ...named];
}

/**
 * The longest base the branch chip of the new-task view shows whole. Whatever the chip shows of
 * a branch (the base, a branch chosen, or a skeleton while the branches are read) takes this
 * name's room exactly (`BRANCH_ROOM`): the chip then keeps its width, and the pickers beside it
 * their lines, whatever base comes and whatever is chosen. `origin/main` leaves some of the room
 * empty; a longer name, such as `origin/develop`, is cut short with an ellipsis, and read whole
 * in the chip's title and its accessible name, as in the list.
 */
export const BRANCH_FITS = "origin/master";

/** How wide the branch chip draws its branch: `BRANCH_FITS`, in `ch` of the chip's mono font. */
export const BRANCH_ROOM = `${BRANCH_FITS.length}ch`;

/**
 * What the branch chip of the new-task view shows of the choice `value`: a quiet word for what
 * it is, then the branch, in its room (`BRANCH_ROOM`), and under the pointer (`title`) the
 * branch's whole name, however much of it the room shows. A new branch, `newBranch`, is said as
 * made from `base`, whole under the pointer; `base` is `null` while the branches are read: so
 * is the name then, drawn as a skeleton that fills the same room, and the pointer finds what
 * the chip waits for.
 */
export function branchShown(
    value: string,
    newBranch: string,
    base: string | null,
    words: Words,
): { prefix: string; name: string | null; title: string } {
    const { branch, branches } = words.terms;
    if (value === newBranch) {
        const prefix = `New ${branch} from`;
        const title = base === null ? `Reading the ${branches}…` : `${prefix} ${base}`;
        return { prefix, name: base, title };
    }
    return { prefix: branch.charAt(0).toUpperCase() + branch.slice(1), name: value, title: value };
}

/** The branches a new task can start from, once read, and whether they are still being read. */
export interface BranchesRead {
    choices: BranchChoices | null;
    loading: boolean;
}

/**
 * What a new task in `project` is offered of the branches `read` for a repository, `null`
 * before any were: never another repository's, not even while this one's are read, as they are
 * read again for each; still loading until this one's are; no longer loading, with no
 * branches, where they could not be read (`choices` null); and nothing to load for no project.
 */
export function branchesRead(
    read: { project: string; choices: BranchChoices | null } | null,
    project: string | undefined,
): BranchesRead {
    const mine = read !== null && read.project === project ? read : null;
    return { choices: mine?.choices ?? null, loading: project !== undefined && mine === null };
}

/** Whether `project`, by name, is where the chats are kept. */
export function isChats(project: string): boolean {
    return project === CHATS;
}

/**
 * The repository a new task starts in: the one picked, else the one the view was opened for,
 * such as by a repository's plus. `null` for no repository, which is where New task starts,
 * and for a repository that is gone.
 */
export function newTaskRepository(
    projects: Project[],
    picked: string | null,
    openedFor: string | null,
): Project | null {
    const name = picked ?? openedFor;
    const found = repositoriesOf(projects).find((project) => project.name === name);
    return found ?? null;
}

/**
 * The repository picker's choices: no repository first, then each repository, then each group,
 * said as one (`group`, the style's word for it).
 */
export function repositoryChoices(
    projects: Project[],
    none: string,
    group = "group",
): [string, string][] {
    const repositories = repositoriesOf(projects).map((project): [string, string] => [
        project.name,
        project.name,
    ]);
    const groups = groupsOf(projects).map((project): [string, string] => [
        project.name,
        `${project.name} (${group})`,
    ]);
    return [[CHATS, none], ...repositories, ...groups];
}

/** What a project is called where it is shown: a repository's name, or the chats' heading. */
export function placeName(project: string, words: Words): string {
    return isChats(project) ? words.chats : project;
}

/**
 * Where a new task goes: its repository or its group, if it has either, and the name the core
 * is asked for.
 */
export interface NewTaskPlace {
    repository: Project | null;
    /** The group picked, which takes none of what only a repository has; `null` for none. */
    group: Project | null;
    /** The repository's or the group's name, or `CHATS`. */
    home: string;
    /** The names of the tasks already there, or of the chats. */
    taken: string[];
}

/**
 * Where a new task goes, as `newTaskRepository` picks its repository, or the group picked, or
 * the one the view was opened for, such as by a group's plus.
 */
export function newTaskPlace(
    projects: Project[],
    picked: string | null,
    openedFor: string | null,
): NewTaskPlace {
    const repository = newTaskRepository(projects, picked, openedFor);
    const group = repository ? null : (groupNamed(projects, picked ?? openedFor ?? "") ?? null);
    const there = repository ?? group ?? chatsOf(projects);
    return {
        repository,
        group,
        home: repository?.name ?? group?.name ?? CHATS,
        taken: there?.tasks.map((task) => task.name) ?? [],
    };
}

/**
 * What the new-task view says in its box and under it, and what its Send button is called to a
 * screen reader: for a task, for a task in a group, or for a chat.
 */
export function newTaskSays(words: Words, repository: Project | null, group?: Project | null) {
    if (group) {
        const { task, repositories, branch } = words.terms;
        const hint = `Creates a ${task} for this in each of its ${repositories}, on one ${branch}.`;
        return { placeholder: words.describeTask, hint, send: words.startTask };
    }
    return repository
        ? { placeholder: words.describeTask, hint: words.newTaskHint, send: words.startTask }
        : { placeholder: words.describeChat, hint: words.newChatHint, send: `New ${words.chat}` };
}
