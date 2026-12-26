// Everything that waits for the user, across all repositories, in the order to deal with it.
// Pure, so it can be tested.

import type { AgentEvent, Project, Session } from "./api/types";
import { shortAge } from "./cleanup";
import { standing } from "./deciding";
import { type KeyHint, keyCaps, writtenHotkey } from "./hotkeys";
import { questionsOf } from "./questions";
import { snoozed } from "./snooze";
import { type Item, PLAN_TOOL, summarize, toItems } from "./transcript";

/** Why a session is in the inbox. */
export type InboxKind = "waiting" | "errored" | "unread";

/** The kinds, most urgent first: a question blocks an agent, a failure ended one. */
export const INBOX_KINDS: InboxKind[] = ["waiting", "errored", "unread"];

export interface InboxItem {
    session: Session;
    /** The repository and task the session belongs to, to tell same-named sessions apart. */
    project: string;
    task: string;
    kind: InboxKind;
}

/** Why a session waits for the user, if it does. */
function kindOf(session: Session): InboxKind | null {
    const stands = standing(session);
    if (stands === "waiting" || stands === "errored") {
        return stands;
    }
    return stands === "idle" && session.unread ? "unread" : null;
}

/**
 * The sessions that wait for the user: those that ask for a decision, then those that failed,
 * then those with an answer nobody has looked at. Within a kind, in the sidebar's order. One
 * snoozed at `now`, in milliseconds since 1970, is left out until it wakes.
 */
export function inbox(projects: Project[], now: number): InboxItem[] {
    const items = projects.flatMap((project) =>
        project.tasks
            .filter((task) => !task.archived)
            .flatMap((task) =>
                task.sessions.flatMap((session): InboxItem[] => {
                    const kind = snoozed(session, now) ? null : kindOf(session);
                    return kind ? [{ session, project: project.name, task: task.name, kind }] : [];
                }),
            ),
    );
    return INBOX_KINDS.flatMap((kind) => items.filter((item) => item.kind === kind));
}

/** What the count over the sidebar says, in the style's words for each part. */
export interface InboxCount {
    /** Sessions that wait for a decision, or whose agent failed: either way, the user's turn. */
    needYou: number;
    /** Sessions done with an answer nobody has looked at. */
    unread: number;
}

/**
 * What the count over the sidebar says, which opens the inbox: what `inbox` lists, so the two
 * never disagree, but the sessions `onScreen`, in every pane. The window that shows the count
 * shows those sessions too, and marks them read as it comes forward (`readIfSeen` in
 * `store.ts`): counted, a click on the count would bring the window forward, take the count away
 * and land on nothing, or open an inbox with nothing in it. A session whose agent works on with
 * its earlier answer unread is not counted, as the inbox does not list it; the Dock's count is
 * another matter.
 */
export function inboxCount(
    projects: Project[],
    now: number,
    onScreen: readonly number[],
): InboxCount {
    const items = inbox(projects, now).filter((item) => !onScreen.includes(item.session.id));
    const unread = items.filter((item) => item.kind === "unread").length;
    return { needYou: items.length - unread, unread };
}

/**
 * The keys the inbox's footer lists, from the tables of shortcuts: moving and opening, and
 * allowing only where a row offers it.
 */
export function inboxKeys(allows: boolean): KeyHint[] {
    const moving = {
        keys: [[...keyCaps("arrowup"), ...keyCaps("arrowdown")].join("")],
        does: "move",
    };
    const opening = { keys: keyCaps("enter"), does: "open" };
    const allowing = { keys: [writtenHotkey("allow")], does: "allow a tool request" };
    return allows ? [moving, opening, allowing] : [moving, opening];
}

/** A session, with the repository and task it belongs to. */
export type PlacedSession = Omit<InboxItem, "kind">;

/**
 * The sessions the new-task screen offers to go back to, `limit` at most: those that wait for
 * the user first, as the inbox lists them, then every other open one of tasks neither removed nor
 * put away, the one active last first, in the sidebar's order where two were active at once. One
 * snoozed at `now` is left out.
 */
export function pickUpSessions(projects: Project[], now: number, limit: number): PlacedSession[] {
    const waiting = inbox(projects, now);
    const listed = new Set(waiting.map((item) => item.session.id));
    const others = projects.flatMap((project): PlacedSession[] =>
        project.tasks
            .filter((task) => !task.archived && task.done_at === null)
            .flatMap((task) =>
                task.sessions
                    .filter((session) => !(listed.has(session.id) || snoozed(session, now)))
                    .map((session) => ({ session, project: project.name, task: task.name })),
            ),
    );
    // A sort keeps the order of equals.
    others.sort((one, other) => other.session.active_at - one.session.active_at);
    return [...waiting, ...others].slice(0, limit);
}

/**
 * Since when a session has stood as it does, in seconds since 1970: when its status or unread
 * flag last changed, or, where that is not known (a session an older Swarmed made), when it was
 * last active.
 */
export function standsSince(session: Pick<Session, "status_since" | "active_at">): number {
    return session.status_since ?? session.active_at;
}

/**
 * How long an inbox row's session has waited, failed or held its answer at `now`, in
 * milliseconds since 1970, in a few letters: "20 min", "2h".
 */
export function waitedSaid(
    session: Pick<Session, "status_since" | "active_at">,
    now: number,
): string {
    return shortAge(standsSince(session), now / 1000);
}

/** What a session that needs the user waits on, as its row in the inbox says it. */
export interface WaitingOn {
    /** What the latest open request asks, in a few words: "Allow Bash?", "Approve this plan?". */
    ask: string;
    /** What a tool request is about, on one line: its command, file or arguments. */
    detail: string | null;
    /**
     * The request Allow answers, where the latest is a plain tool request: never a question,
     * a plan, a proposed change, a command's choices or a site, which only their own card
     * answers.
     */
    allow: string | null;
    /** How many requests wait in all, the latest among them. */
    count: number;
}

type Open = Extract<Item, { kind: "permission" | "proposal" | "asked" | "site" }>;

/** Whether an item is a request still waiting for the user. */
function isOpen(item: Item): item is Open {
    switch (item.kind) {
        case "permission":
            return true;
        case "proposal":
            return item.accepted === null;
        case "asked":
            return item.said === null;
        case "site":
            return item.answer === null;
        default:
            return false;
    }
}

/** What one open request asks, and whether Allow may answer it. */
function asked(item: Open): Omit<WaitingOn, "count"> {
    if (item.kind === "proposal") {
        const ask =
            item.secret === null ? "Proposes a change to the settings" : "Asks for a secret";
        return { ask, detail: item.title, allow: null };
    }
    if (item.kind === "asked") {
        return { ask: `Choices of /${item.command}`, detail: null, allow: null };
    }
    if (item.kind === "site") {
        return { ask: "Asks to open a new site", detail: item.host, allow: null };
    }
    const questions = questionsOf(item.toolName, item.input);
    if (questions) {
        const ask =
            questions.length === 1 ? "Asks a question" : `Asks ${questions.length} questions`;
        return { ask, detail: questions[0]?.question ?? null, allow: null };
    }
    if (item.toolName === PLAN_TOOL) {
        return { ask: "Approve this plan?", detail: null, allow: null };
    }
    const detail = summarize(item.input);
    return { ask: `Allow ${item.toolName}?`, detail, allow: item.requestId };
}

/**
 * What session `session` waits on after `events`: the latest request still open, and how many
 * wait. An interactive helper waits on a prompt in its own terminal, which only that answers.
 * Nothing where no open request is found, as before its events are read.
 */
export function waitingOn(session: Session, events: AgentEvent[]): WaitingOn | null {
    if (session.interactive) {
        return { ask: "Waits for you in its terminal", detail: null, allow: null, count: 1 };
    }
    const open = toItems(events).filter(isOpen);
    const latest = open.at(-1);
    return latest ? { ...asked(latest), count: open.length } : null;
}

/** How many requests wait, as a row says before the latest: "1 request", "3 requests". */
export function requestsSaid(waiting: WaitingOn): string {
    return waiting.count === 1 ? "1 request" : `${waiting.count} requests`;
}

/**
 * How the agent stopped, as the conversation says it (`exitNotice`): its first line for a row,
 * and all of it. Nothing where it ended with no error code.
 */
export function errorSaid(events: AgentEvent[]): { line: string; all: string } | null {
    const at = events.findLastIndex((event) => event.type === "exited");
    if (at === -1) {
        return null;
    }
    const notice = toItems(events.slice(0, at + 1)).find(
        (item) => item.key === at && item.kind === "notice",
    );
    if (notice?.kind !== "notice") {
        return null;
    }
    return { line: notice.text.split("\n")[0] ?? notice.text, all: notice.text };
}
