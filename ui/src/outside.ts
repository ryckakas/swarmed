import type { OutsideSession, OutsideSessions } from "./api/types";
import { shortAge } from "./cleanup";
import { agentName } from "./providerIcons";

// What the list of conversations started outside Swarmed shows of each (`OutsideSessionsDialog`):
// the core lists those of a repository's task worktrees that agents hold and no session does
// (`outside.rs`). Pure, so it can be tested.

/** What the list says when there is none to take in. */
export const NO_OUTSIDE =
    "No conversation started outside Swarmed in this repository's tasks: none a session here does not hold already.";

/** What a row says of a conversation still open in a terminal, which cannot be taken in. */
export const OPEN_ELSEWHERE = "Open in a terminal: close it there to take it in.";

/** How many characters of a first message stand for a conversation that has no title. */
const SAID_CHARS = 120;

/**
 * Whether a conversation can be taken in, as it stood when the agents were asked: `open` while it
 * was open elsewhere, such as in a terminal, which the core checks again on Take in; `unknown`
 * where its agent cannot tell (an ACP agent), when the user is asked to close it there first;
 * `free` where it is known to be closed.
 */
export type OutsideState = "free" | "open" | "unknown";

/** Whether a conversation can be taken in, as its agent said. */
export function outsideState(conversation: Pick<OutsideSession, "open_elsewhere">): OutsideState {
    if (conversation.open_elsewhere === null) {
        return "unknown";
    }
    return conversation.open_elsewhere ? "open" : "free";
}

/** What a row says of whether its agent can tell that the conversation is closed elsewhere. */
export function outsideNote(conversation: OutsideSession): string | null {
    switch (outsideState(conversation)) {
        case "open":
            return OPEN_ELSEWHERE;
        case "unknown":
            return `${agentName(conversation.agent)} cannot say whether it is still open in a terminal: close it there first.`;
        case "free":
            return null;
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
 * A row's quieter line: its agent, the task it ran in, when it last changed (from `now`, in
 * seconds since 1970) and how many messages it holds, each where it is known, apart by dots. A
 * dot keeps to the part before it, so that a line that wraps never starts with one.
 */
export function outsideLine(conversation: OutsideSession, now: number): string {
    const { changed_at, messages } = conversation;
    return [
        agentName(conversation.agent),
        conversation.task,
        ...(changed_at === null ? [] : [changedSaid(changed_at, now)]),
        ...(messages === null ? [] : [messagesSaid(messages)]),
    ].join("\u00a0· ");
}

/** When a conversation last changed, seen from `now`, both in seconds since 1970: "20 min ago". */
function changedSaid(at: number, now: number): string {
    const age = shortAge(at, now);
    return age === "now" ? "changed just now" : `changed ${age} ago`;
}

/** How many conversations there are, beside the dialog's heading. */
export function outsideCount(list: OutsideSessions): string {
    const count = list.sessions.length;
    return `${count} ${count === 1 ? "conversation" : "conversations"}`;
}

/**
 * The dialog's quieter line while the agents are asked again on Refresh, the list staying as it
 * is. The first time the skeleton says it: a line there would take the title's room as it comes.
 */
export function outsideReading(list: OutsideSessions | null, reading: boolean): string | null {
    return reading && list !== null ? "Asking again…" : null;
}

/** What a session's transcript says where what was said outside Swarmed ends. */
export function takenInSaid(agent: string): string {
    return `Taken in from ${agentName(agent)}. What stands above was said outside Swarmed; your next message carries it on here.`;
}

/** What stands over a message typed outside Swarmed, before its conversation was taken in. */
export const TYPED_OUTSIDE = "Typed outside Swarmed";
