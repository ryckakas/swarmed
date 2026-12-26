import type {
    AgentEvent,
    BackgroundCount,
    Project,
    Session,
    SessionEvent,
    SessionStatus,
    Task,
} from "./api/types";
import { waitsOnAfter } from "./deciding";
import { addedUp } from "./inBackground";
import { mentionsAsWords } from "./mentions";
import { isSettingUp } from "./setup";
import { snoozed as isSnoozed, statusSeen, unreadSeen, wakesSnoozed } from "./snooze";

// Pure functions over the project tree, kept apart from the store so they can be tested.

/** The tree with one session's status replaced. Untouched branches keep their identity. */
export function withSessionStatus(
    projects: Project[],
    sessionId: number,
    status: SessionStatus,
): Project[] {
    return mapSession(projects, sessionId, (session) => ({ ...session, status }));
}

/** The tree with one session replaced by a newer copy of itself. */
export function withSession(projects: Project[], session: Session): Project[] {
    return mapSession(projects, session.id, () => session);
}

/** The tree without one session. */
export function withoutSession(projects: Project[], sessionId: number): Project[] {
    const inTask = (task: Task) => ({
        ...task,
        sessions: task.sessions.filter((session) => session.id !== sessionId),
    });
    return projects.map((project) => ({ ...project, tasks: project.tasks.map(inTask) }));
}

/** How long a title taken from a message may be; the same limit the core uses. */
const TITLE_CHARS = 60;

/**
 * The title the core gives a session from its first message: the first line, shortened, with
 * what it mentions by a token read as the token's words.
 */
export function titleFrom(message: string): string {
    const line = (mentionsAsWords(message).split("\n")[0] ?? "").trim();
    return line.length <= TITLE_CHARS ? line : `${line.slice(0, TITLE_CHARS - 1)}…`;
}

function mapSession(
    projects: Project[],
    sessionId: number,
    change: (session: Session) => Session,
): Project[] {
    const inSession = (session: Session) => (session.id === sessionId ? change(session) : session);
    const inTask = (task: Task) =>
        task.sessions.some((session) => session.id === sessionId)
            ? { ...task, sessions: task.sessions.map(inSession) }
            : task;
    const inProject = (project: Project) =>
        project.tasks.some((task) => task.sessions.some((session) => session.id === sessionId))
            ? { ...project, tasks: project.tasks.map(inTask) }
            : project;
    return projects.map(inProject);
}

/** What an event sets on its session's row by itself, whatever it does to the status. */
function rowChange(event: AgentEvent): ((session: Session) => Session) | null {
    switch (event.type) {
        case "renamed":
            return (session) => ({ ...session, title: event.title });
        case "marked": {
            const mark =
                event.colour === null ? null : { colour: event.colour, label: event.label };
            return (session) => ({ ...session, mark });
        }
        case "supervision_changed":
            return (session) => ({ ...session, supervision: event.supervision });
        case "role_changed":
            return (session) => ({ ...session, role: event.role });
        case "continuation":
            return (session) => ({ ...session, continue_at: event.at });
        case "request_put":
            return (session) => ({
                ...session,
                waits_on: waitsOnAfter(session.waits_on, event, null),
            });
        default:
            return null;
    }
}

/** The tree with what the event says the session has running in the background, if it says. */
function withBackground(projects: Project[], published: SessionEvent): Project[] {
    const background = published.background;
    if (!background) {
        return projects;
    }
    return mapSession(projects, published.session_id, (session) => ({ ...session, background }));
}

/**
 * The tree with when the event says the session was last active, and since when it stands as it
 * does, each if it says: a stored event, and one that changed its status or unread flag.
 */
function withTimes(projects: Project[], published: SessionEvent): Project[] {
    const activeAt = published.active_at ?? null;
    const since = published.status_since ?? null;
    if (activeAt === null && since === null) {
        return projects;
    }
    return mapSession(projects, published.session_id, (session) => ({
        ...session,
        active_at: activeAt ?? session.active_at,
        status_since: since ?? session.status_since,
    }));
}

/**
 * Applies what a published event means for the sidebar: the session's new status, what it has
 * running in the background, when it was active and since when it stands so, a snooze the core
 * took off, and, for the first message of an untitled session, the title the core has just given
 * it.
 */
export function applySessionEvent(tree: Project[], published: SessionEvent): Project[] {
    const { session_id: id, status, event } = published;
    const projects = withTimes(withBackground(tree, published), published);
    const change = rowChange(event);
    if (change !== null) {
        return mapSession(projects, id, change);
    }
    const firstMessage = event.type === "user_message" ? event.text : null;
    // Only what the user wrote wakes it: not a message another session left, nor one sent as a
    // usage limit reset.
    const woken = wakesSnoozed(event, status);
    if (status === null && firstMessage === null && !woken) {
        return projects;
    }
    // Writing to a session starts something new: its mark was about what came before, and it
    // goes on now rather than when a usage limit resets.
    const written = firstMessage === null ? {} : { mark: null, continue_at: null };
    return mapSession(projects, id, (session) => ({
        ...session,
        unread: unreadAfter(session.unread, published),
        status: status ?? session.status,
        waits_on: waitsOnAfter(session.waits_on, event, status),
        ...written,
        snoozed_until: woken ? null : session.snoozed_until,
        title:
            session.title === "" && firstMessage !== null ? titleFrom(firstMessage) : session.title,
    }));
}

/** A session as the sidebar lists it, with how many steps it is set in under the ones it works for. */
export interface NestedSession {
    session: Session;
    depth: number;
}

/**
 * The session `session` works for, if that one is listed among `sessions`, its task's: the
 * sidebar lists it under that one. One whose parent is gone, closed or in another task has none
 * here.
 */
export function parentHere(sessions: Session[], session: Session): number | null {
    const parent = session.parent;
    const listed =
        parent !== null && parent !== session.id && sessions.some((s) => s.id === parent);
    return listed ? parent : null;
}

/**
 * The session `session` works for when the sidebar does not list it under that one: a session
 * of another task, or a closed one. `null` when it works for none, or is listed under it.
 */
export function parentElsewhere(sessions: Session[], session: Session): number | null {
    return parentHere(sessions, session) === null ? session.parent : null;
}

/**
 * A task's sessions in the order the sidebar lists them: each session that works for another
 * comes right after that one, one step deeper, with the others that work for it, to any depth,
 * instead of at the end where its age alone would put it. One whose parent is gone, closed or
 * in another task stays in line. Each level keeps the order of `sessions`.
 */
export function nestedSessions(sessions: Session[]): NestedSession[] {
    const under = (parent: number | null) =>
        sessions.filter((session) => parentHere(sessions, session) === parent);
    const listed: NestedSession[] = [];
    const seen = new Set<number>();
    // Who works for whom is a tree, so nothing is reached twice; a cycle written into the
    // database by hand has no top, and is left out rather than followed for ever.
    const walk = (session: Session, depth: number) => {
        if (seen.has(session.id)) {
            return;
        }
        seen.add(session.id);
        listed.push({ session, depth });
        for (const child of under(session.id)) {
            walk(child, depth + 1);
        }
    };
    for (const top of under(null)) {
        walk(top, 0);
    }
    return listed;
}

/** The ids of the sessions among `sessions` that work for session `id`, however far down. */
function workingUnder(sessions: Session[], id: number): Set<number> {
    const found = new Set<number>();
    let level = [id];
    while (level.length > 0) {
        const above = new Set(level);
        const next = sessions.filter(
            (session) =>
                session.parent !== null && above.has(session.parent) && !found.has(session.id),
        );
        for (const session of next) {
            found.add(session.id);
        }
        level = next.map((session) => session.id);
    }
    return found;
}

/**
 * The sessions `session` can work for, as the core allows: every other open session of its
 * repository, in any task that is not archived, but those that work for it, however far down.
 * Those of its own task first, then the others in the sidebar's order.
 */
export function parentChoices(projects: Project[], session: Session): Session[] {
    const home = findSessionHome(projects, session);
    if (!home) {
        return [];
    }
    const tasks = home.project.tasks.filter((task) => !task.archived);
    const ordered = [home.task, ...tasks.filter((task) => task.id !== home.task.id)];
    const all = ordered.flatMap((task) => nestedSessions(task.sessions).map((one) => one.session));
    const below = workingUnder(all, session.id);
    return all.filter((one) => one.id !== session.id && !below.has(one.id));
}

/** Whether `event` is the agent handing the conversation back: a turn over, or an error. */
export function endsTurn({ event, status }: SessionEvent): boolean {
    return event.type === "turn_done" || (event.type === "exited" && status === "errored");
}

/** Whether a session is unread after an event: once its agent is done, until the user writes. */
function unreadAfter(unread: boolean, published: SessionEvent): boolean {
    // The core decides, and says so with every event: `null` changes nothing.
    if (published.unread !== undefined) {
        return published.unread ?? unread;
    }
    if (published.event.type === "user_message") {
        return false;
    }
    return unread || endsTurn(published);
}

/**
 * The tree with one session marked as looked at, at `now` in seconds since 1970: the core notes
 * then as when it came to stand so. The window shows it at once; the core then publishes
 * `tree_changed` for a session that was unread, so every front end, a paired device's too,
 * reads the tree again and shows it read.
 */
export function withRead(projects: Project[], sessionId: number, now: number): Project[] {
    return mapSession(projects, sessionId, (session) =>
        session.unread ? { ...session, unread: false, status_since: now } : session,
    );
}

/**
 * How many sessions hold an answer nobody has looked at, at `now` in milliseconds since 1970: a
 * snoozed one does not count until it wakes.
 */
export function countUnread(projects: Project[], now: number): number {
    return projects
        .flatMap((project) => project.tasks)
        .filter((task) => !task.archived)
        .flatMap((task) => task.sessions)
        .filter((session) => unreadSeen(session, now)).length;
}

/** Whether any session of a project holds an answer nobody has looked at, snoozed ones aside. */
export function projectUnread(project: Project, now: number): boolean {
    return countUnread([project], now) > 0;
}

export function findSession(projects: Project[], sessionId: number | null): Session | undefined {
    return projects
        .flatMap((project) => project.tasks)
        .flatMap((task) => task.sessions)
        .find((session) => session.id === sessionId);
}

/** The id of the task a session belongs to. */
export function taskIdOf(projects: Project[], sessionId: number): number | undefined {
    return findSession(projects, sessionId)?.task_id;
}

/** Events after which a task's files may differ: a tool finished, or the turn did. */
export function mayHaveEdited(event: SessionEvent["event"]): boolean {
    const done = event.type === "sub" ? event.event : event;
    return (
        done.type === "tool_result" || done.type === "turn_done" || done.type === "worktree_moved"
    );
}

/**
 * The name of the repository a session works in; `undefined` for a chat or a group's session,
 * which have none.
 */
export function repositoryOf(projects: Project[], session: Session): string | undefined {
    const project = findSessionHome(projects, session)?.project;
    return project && !(project.chats || project.group) ? project.name : undefined;
}

/** The task a session belongs to, with its project. */
export function findSessionHome(
    projects: Project[],
    session: Session,
): { project: Project; task: Task } | undefined {
    for (const project of projects) {
        const task = project.tasks.find((candidate) => candidate.id === session.task_id);
        if (task) {
            return { project, task };
        }
    }
    return undefined;
}

/** How many sessions are in a turn: at work, or waiting for a decision within it. */
export function countBusy(projects: Project[]): number {
    return projects
        .flatMap((project) => project.tasks)
        .flatMap((task) => task.sessions)
        .filter((session) => session.status === "working" || session.status === "waiting").length;
}

/** The statuses, the most urgent first. */
const URGENCY: SessionStatus[] = ["waiting", "errored", "working", "idle"];

/**
 * The one status that best describes `sessions` at `now`: the most urgent among them, a snoozed
 * one counting as idle unless it works.
 */
function mostUrgent(sessions: Session[], now: number): SessionStatus | null {
    const seen = sessions.map((session) => statusSeen(session, now));
    return URGENCY.find((status) => seen.includes(status)) ?? null;
}

/** The one status that best describes a task: the most urgent among its sessions. */
export function taskStatus(task: Task, now: number): SessionStatus | null {
    return mostUrgent(task.sessions, now);
}

/** The one status that best describes a repository: the most urgent among its open tasks. */
export function projectStatus(project: Project, now: number): SessionStatus | null {
    const sessions = project.tasks.filter((task) => !task.archived).flatMap((t) => t.sessions);
    return mostUrgent(sessions, now);
}

/** Whether any session of a task holds an answer nobody has looked at, snoozed ones aside. */
export function taskUnread(task: Task, now: number): boolean {
    return task.sessions.some((session) => unreadSeen(session, now));
}

/**
 * What a task's sessions have running in the background, added up. Beside an idle status it
 * ranks above idle: sub-agents at work first, then commands left running (`backgroundShown`).
 */
export function taskBackground(task: Task): BackgroundCount {
    return addedUp(task.sessions.map((session) => session.background));
}

/** What a repository's open tasks have running in the background, added up. */
export function projectBackground(project: Project): BackgroundCount {
    return addedUp(project.tasks.filter((task) => !task.archived).map(taskBackground));
}

/**
 * What a folded task still shows of its sessions in its heading at `now`: how many are open and
 * how many of those are snoozed, the one status that best describes them, whether one holds an
 * unread answer, and what they have running in the background. A snoozed session counts as idle
 * and read, but its work and its background still count.
 */
export function foldedSummary(
    task: Task,
    now: number,
): {
    count: number;
    snoozed: number;
    status: SessionStatus | null;
    unread: boolean;
    background: BackgroundCount;
} {
    return {
        count: task.sessions.length,
        snoozed: task.sessions.filter((session) => isSnoozed(session, now)).length,
        status: taskStatus(task, now),
        unread: taskUnread(task, now),
        background: taskBackground(task),
    };
}

/**
 * Whether a task says it has no sessions. Not with closed ones, whose line says how it stands:
 * "nothing spawned yet" would be untrue there. Not while it is set up either, when its progress
 * shows in its place.
 */
export function saysNoSessions(task: Task): boolean {
    return task.sessions.length === 0 && task.closed === 0 && !isSettingUp(task);
}

/** `ids` with `id` added if it was missing, removed if it was there. */
export function toggledId(ids: number[], id: number): number[] {
    return ids.includes(id) ? ids.filter((existing) => existing !== id) : [...ids, id];
}

/** `ids` holding `id`, once and last, or without it. */
export function withId(ids: number[], id: number, held: boolean): number[] {
    const others = withoutIds(ids, [id]);
    return held ? [...others, id] : others;
}

/** `ids` without any of `gone`; the same list if it held none of them. */
export function withoutIds(ids: number[], gone: number[]): number[] {
    return ids.some((id) => gone.includes(id)) ? ids.filter((id) => !gone.includes(id)) : ids;
}

/**
 * The folded tasks with the one that holds session `sessionId` unfolded, so the session
 * opened has its row in view. The same list if that task was not folded, or is not known yet.
 */
export function unfoldedFor(folded: number[], projects: Project[], sessionId: number): number[] {
    const taskId = taskIdOf(projects, sessionId);
    return taskId === undefined ? folded : withoutIds(folded, [taskId]);
}

/**
 * The tasks of `ids` that are still listed, such as the folded ones or those whose Browser
 * pane is open: one removed or archived, here or anywhere else, is forgotten with what was
 * remembered of it. The same list if all of them are.
 */
export function stillListed(ids: number[], projects: Project[]): number[] {
    const listed = new Set(
        projects
            .flatMap((project) => project.tasks)
            .filter((task) => !task.archived)
            .map((task) => task.id),
    );
    return withoutIds(
        ids,
        ids.filter((id) => !listed.has(id)),
    );
}

/**
 * The folded tasks once the tree went from `before` to `after`: a task whose last open session
 * went, closed or deleted, here or anywhere else, is folded, since all it would show is that it
 * has none. Only as that happens, so a task the user unfolds again stays unfolded; never a task
 * `before` did not hold (the first read, a new task), nor one being set up, whose progress shows
 * under it. The same list if no task was left without a session.
 */
export function foldedWhenEmptied(folded: number[], before: Project[], after: Project[]): number[] {
    const had = new Set(
        before
            .flatMap((project) => project.tasks)
            .filter((task) => task.sessions.length > 0)
            .map((task) => task.id),
    );
    const emptied = after
        .flatMap((project) => project.tasks)
        .filter((task) => had.has(task.id) && task.sessions.length === 0 && !isSettingUp(task))
        .map((task) => task.id)
        .filter((id) => !folded.includes(id));
    return emptied.length === 0 ? folded : [...folded, ...emptied];
}

/**
 * Turns what someone types into a task name the core accepts: lowercase letters, digits,
 * `-`, `_` and `.`, starting with a letter or digit. Anything else becomes a dash.
 */
export function taskNameFrom(typed: string): string {
    return typed
        .toLowerCase()
        .replace(/[^a-z0-9._-]+/g, "-")
        .replace(/\.{2,}/g, ".")
        .replace(/^[-_.]+|[-_.]+$/g, "")
        .slice(0, 64);
}

/** How long a task name taken from a prompt may be. */
const PROMPT_NAME_CHARS = 40;

/** A task name for a prompt: its first line as a name, cut at a word where possible. */
export function taskNameForPrompt(prompt: string): string {
    const name = taskNameFrom(prompt.split("\n")[0] ?? "");
    if (name.length <= PROMPT_NAME_CHARS) {
        return name || "task";
    }
    const cut = name.slice(0, PROMPT_NAME_CHARS);
    const lastDash = cut.lastIndexOf("-");
    return (lastDash > PROMPT_NAME_CHARS / 2 ? cut.slice(0, lastDash) : cut).replace(/[-_.]+$/, "");
}

/** `name`, or `name-2`, `name-3` and so on if tasks with that name already exist. */
export function uniqueTaskName(name: string, taken: string[]): string {
    if (!taken.includes(name)) {
        return name;
    }
    for (let suffix = 2; ; suffix += 1) {
        const candidate = `${name}-${suffix}`;
        if (!taken.includes(candidate)) {
            return candidate;
        }
    }
}
