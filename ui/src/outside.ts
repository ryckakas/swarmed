import type { Changes, Goes, OutsideSession, OutsideSessions } from "./api/types";
import { shortAge } from "./cleanup";
import { agentName } from "./providerIcons";

// What the lists of conversations started outside Swarmed show of each (`OutsideSessionsDialog`,
// and the new-task screen's From a terminal card): the core lists those no session holds, a page
// at a time, a repository's or every one of Claude Code's on this machine, each with the folder
// it ran in and where it goes (`outside.rs`). One from a task's worktree is moved into its task;
// one from anywhere else is carried on as a copy, the one in the terminal left as it was. Pure,
// so it can be tested.

/**
 * Whose conversations a list holds: a repository's, from any of its folders, or every one of
 * Claude Code's on this machine.
 */
export type OutsideScope = { project: string } | { everywhere: true };

/** The repository a list is of, as the core is asked for it; `null` for the whole machine. */
export function scopeProject(scope: OutsideScope): string | null {
    return "project" in scope ? scope.project : null;
}

/** What a list is known by, so that one's conversations never show under another's name. */
export function scopeKey(scope: OutsideScope): string {
    return "project" in scope ? `project:${scope.project}` : "everywhere";
}

/** What a repository's list says when there is none to take in. */
export const NO_OUTSIDE =
    "No conversation started outside Swarmed in this repository: none a session here does not hold already.";

/** What the list of every conversation on this machine says when there is none to take in. */
export const NO_OUTSIDE_ANYWHERE =
    "No conversation of Claude Code's on this machine that a session here does not hold already.";

/** What a list says when there is none to take in. */
export function noOutsideSaid(scope: OutsideScope): string {
    return "project" in scope ? NO_OUTSIDE : NO_OUTSIDE_ANYWHERE;
}

/** The dialog's title: whose conversations it lists. */
export function outsideHeading(scope: OutsideScope): string {
    return "project" in scope
        ? `From a terminal, in ${scope.project}`
        : "From a terminal, on this machine";
}

/** What the dialog says first, of what it lists and what taking one in does. */
export function outsideLead(scope: OutsideScope): string {
    const said =
        "One from a task's worktree moves into its task. One from anywhere else goes on here as a copy, and the one in the terminal stays as it was. Either shows what was said, and carries on with your next message.";
    return "project" in scope
        ? `Conversations started in a terminal or another app in any folder of ${scope.project}, which no session here holds. ${said}`
        : `Claude Code's conversations from every folder on this machine, which no session here holds. ${said} A copy from a repository Swarmed lacks adds it; one from a folder in no repository goes into a new chat.`;
}

/** What a row says of a conversation moved in while it is open in a terminal: refused then. */
export const OPEN_ELSEWHERE = "Open in a terminal: close it there to take it in.";

/** What a row says of a conversation copied while it is open in a terminal: it may stay so. */
export const OPEN_COPIED = "Open in a terminal: it stays open there, and a copy goes on here.";

/** How many characters of a first message stand for a conversation that has no title. */
const SAID_CHARS = 120;

/**
 * Whether a conversation is open elsewhere, as it stood when the agents were asked: `open` while
 * it was, such as in a terminal, which the core checks again on a move; `unknown` where its agent
 * cannot tell (an ACP agent), when the user is asked to close it there first; `free` where it is
 * known to be closed.
 */
export type OutsideState = "free" | "open" | "unknown";

/** Whether a conversation is open elsewhere, as its agent said. */
export function outsideState(conversation: Pick<OutsideSession, "open_elsewhere">): OutsideState {
    if (conversation.open_elsewhere === null) {
        return "unknown";
    }
    return conversation.open_elsewhere ? "open" : "free";
}

/**
 * Whether taking a conversation in carries it on as a copy, the one it came from left as it was,
 * rather than moving it: any from a folder other than a task's worktree.
 */
export function isCopy(goes: Goes): boolean {
    return goes.kind !== "task";
}

/** Whether taking a conversation in makes a new task, into which a folder's changes may go. */
export function intoNewTask(goes: Goes): boolean {
    return goes.kind === "new_task" || goes.kind === "new_repository";
}

/** Whether any of `sessions` goes into a new task, so that its changes can be left out. */
export function anyIntoNewTask(sessions: Pick<OutsideSession, "goes">[]): boolean {
    return sessions.some((conversation) => intoNewTask(conversation.goes));
}

/**
 * What a row says of whether the conversation is open elsewhere: for a move, that it must be
 * closed there first, where it was open or its agent cannot tell; for a copy, that it may stay
 * open there.
 */
export function outsideNote(conversation: OutsideSession): string | null {
    const state = outsideState(conversation);
    if (isCopy(conversation.goes)) {
        return state === "open" ? OPEN_COPIED : null;
    }
    switch (state) {
        case "open":
            return OPEN_ELSEWHERE;
        case "unknown":
            return `${agentName(conversation.agent)} cannot say whether it is still open in a terminal: close it there first.`;
        case "free":
            return null;
    }
}

/**
 * Where a conversation goes when it is taken in, in words that follow the folder it ran in:
 * "moves into invoice-export", "a copy into a new task of storefront".
 */
export function goesSaid(goes: Goes): string {
    switch (goes.kind) {
        case "task":
            return `moves into ${goes.task}`;
        case "in_task":
            return `a copy into ${goes.task}`;
        case "new_task":
            return `a copy into a new task of ${goes.project}`;
        case "new_repository":
            return `a copy into a new task, adding the repository at ${goes.repository}`;
        case "chat":
            return "a copy into a new chat";
    }
}

/**
 * The repository and task a take-in names, as where it goes, for the core to refuse it should
 * it go elsewhere by then: both for a task, the repository for a new task of it, neither for one
 * that adds its repository or goes into a chat.
 */
export function takenInto(goes: Goes): { project: string | null; task: string | null } {
    switch (goes.kind) {
        case "task":
        case "in_task":
            return { project: goes.project, task: goes.task };
        case "new_task":
            return { project: goes.project, task: null };
        case "new_repository":
        case "chat":
            return { project: null, task: null };
    }
}

/** What a copy into a new task takes of the folder's uncommitted changes, in words. */
function changesSaid(changes: Changes): string {
    return changes === "copied"
        ? "with the folder's uncommitted changes"
        : "without the folder's uncommitted changes";
}

/** What a copy leaves of the conversation it came from. */
const LEFT_AS_IT_WAS = "The one in the terminal stays as it was.";

/** What Take in says it does, where the pointer rests on it, with `changes` as chosen. */
export function takeInTitle(conversation: OutsideSession, changes: Changes): string {
    const { goes } = conversation;
    switch (goes.kind) {
        case "task": {
            const into = `Moves it into ${goes.task} as a session, which carries it on there`;
            return outsideState(conversation) === "open"
                ? `${into}, once it is no longer open in a terminal`
                : into;
        }
        case "in_task":
            return `Carries a copy of it on in ${goes.task}, where its work is already. ${LEFT_AS_IT_WAS}`;
        case "new_task":
            return `Carries a copy of it on in a new task of ${goes.project}, branched where ${conversation.folder} is, ${changesSaid(changes)}. ${LEFT_AS_IT_WAS}`;
        case "new_repository":
            return `Adds the repository at ${goes.repository}, and carries a copy of it on in a new task of it, branched where ${conversation.folder} is, ${changesSaid(changes)}. ${LEFT_AS_IT_WAS}`;
        case "chat":
            return `Carries a copy of it on in a new chat, as ${conversation.folder} is in no repository. ${LEFT_AS_IT_WAS}`;
    }
}

/** Text on one line, its blank space run together, cut to `chars` with an ellipsis. */
function oneLine(text: string, chars: number): string {
    const line = text.replace(/\s+/g, " ").trim();
    return line.length <= chars ? line : `${line.slice(0, chars - 1).trimEnd()}…`;
}

/**
 * What a conversation is called in the list: its title, or else the first message typed in it,
 * on one line, or else the agent's own id for it.
 */
export function outsideTitle(
    conversation: Pick<OutsideSession, "title" | "first_message" | "id">,
): string {
    const title = oneLine(conversation.title ?? "", SAID_CHARS);
    if (title !== "") {
        return title;
    }
    const said = oneLine(conversation.first_message ?? "", SAID_CHARS);
    return said === "" ? conversation.id : said;
}

/** "1 message", "14 messages". */
function messagesSaid(count: number): string {
    return `${count} ${count === 1 ? "message" : "messages"}`;
}

/**
 * A row's quieter line: its agent, when it last changed (from `now`, in seconds since 1970) and
 * how many messages it holds, each where it is known, apart by dots. A dot keeps to the part
 * before it, so that a line that wraps never starts with one.
 */
export function outsideLine(conversation: OutsideSession, now: number): string {
    const { changed_at, messages } = conversation;
    return [
        agentName(conversation.agent),
        ...(changed_at === null ? [] : [changedSaid(changed_at, now)]),
        ...(messages === null ? [] : [messagesSaid(messages)]),
    ].join(" · ");
}

/** When a conversation last changed, seen from `now`, both in seconds since 1970: "20 min ago". */
function changedSaid(at: number, now: number): string {
    const age = shortAge(at, now);
    return age === "now" ? "changed just now" : `changed ${age} ago`;
}

/**
 * How many conversations are listed, beside the dialog's heading: with a `+` while older ones
 * are left to read.
 */
export function outsideCount(list: OutsideSessions): string {
    const count = list.sessions.length;
    if (list.older !== null) {
        return `${count}+ conversations`;
    }
    return `${count} ${count === 1 ? "conversation" : "conversations"}`;
}

/**
 * The dialog's quieter line while the agents are asked again on Refresh, the list staying as it
 * is. The first time the skeleton says it: a line there would take the title's room as it comes.
 */
export function outsideReading(list: OutsideSessions | null, reading: boolean): string | null {
    return reading && list !== null ? "Asking again…" : null;
}

/** The key a conversation is known by in a list: two agents may give the same id. */
export function outsideKey(conversation: Pick<OutsideSession, "agent" | "id">): string {
    return `${conversation.agent}/${conversation.id}`;
}

/**
 * `list` with an older page after it: its conversations after those listed, any listed already
 * left out, its problems after those said, each once, and where the next page goes on from.
 */
export function withOlder(list: OutsideSessions, page: OutsideSessions): OutsideSessions {
    const listed = new Set(list.sessions.map(outsideKey));
    const said = new Set(list.problems);
    return {
        sessions: [
            ...list.sessions,
            ...page.sessions.filter((conversation) => !listed.has(outsideKey(conversation))),
        ],
        problems: [...list.problems, ...page.problems.filter((problem) => !said.has(problem))],
        older: page.older,
    };
}

/**
 * What a session's transcript says where what was said outside Swarmed ends: for a copy, the
 * folder it ran in, `from`, where the one it came from stays as it was.
 */
export function takenInSaid(agent: string, from: string | null): string {
    const taken =
        from === null
            ? `Taken in from ${agentName(agent)}.`
            : `Taken in from ${agentName(agent)} as a copy of the conversation in ${from}; the one there stays as it was.`;
    return `${taken} What stands above was said outside Swarmed; your next message carries it on here.`;
}

/** What stands over a message typed outside Swarmed, before its conversation was taken in. */
export const TYPED_OUTSIDE = "Typed outside Swarmed";
