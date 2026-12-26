// What an architect decides in the user's place for the sessions that work for it, as the window
// shows it: the core puts a request to it (`deciding.rs`), and the user can still answer first.
// Pure, so it can be tested.

import type { AgentEvent, Session, SessionStatus } from "./api/types";
import { QUESTION_TOOL } from "./questions";
import { PLAN_TOOL } from "./transcript";
import type { Words } from "./wording";

/** The architect a request was put to, and what it did if the request came back to the user. */
export interface Architect {
    /** Its session. */
    id: number;
    /** What it did instead of answering: "stopped without an answer". `null` while it has it. */
    gaveUp: string | null;
}

/**
 * How a session stands for the user: as its status says, but at work while an architect has what
 * it waits for, which is not the user's to deal with then. Every mark, count and list of what
 * needs the user goes by this; whether a turn is under way goes by the status itself.
 */
export function standing(session: Pick<Session, "status" | "waits_on">): SessionStatus {
    return session.status === "waiting" && session.waits_on !== null ? "working" : session.status;
}

/**
 * Whom a session waits on once `event` happened, after which its status is `status` if the event
 * changed it: as the core keeps it on the session's row (`waits_on_after`).
 */
export function waitsOnAfter(
    waitsOn: number | null,
    event: AgentEvent,
    status: SessionStatus | null,
): number | null {
    switch (event.type) {
        case "request_put":
            return event.failed === undefined ? event.to : null;
        case "permission_request":
        case "site_asked":
            return null;
        default:
            return status === null || status === "waiting" ? waitsOn : null;
    }
}

/** What a request's prompt says of the architect it was put to; `null` for none. */
export function architectSaid(architect: Architect | null, words: Words): string | null {
    if (architect === null) {
        return null;
    }
    const named = `Its architect, ${words.session} ${architect.id},`;
    return architect.gaveUp === null
        ? `${named} was asked and decides for you. You can answer first.`
        : `${named} ${architect.gaveUp}, so this is yours to answer.`;
}

/** A request once it is decided, as the transcript keeps it. */
export interface DecidedRequest {
    toolName: string;
    allowed: boolean;
    /** The architect that decided it; `null` for the user. */
    by: number | null;
}

/**
 * What a decided request's line says, and whether what was asked for follows it: a plan and
 * questions stand in the conversation already.
 */
export function decidedSaid(
    { toolName, allowed, by }: DecidedRequest,
    words: Words,
): { said: string; withInput: boolean } {
    const who = by === null ? "You" : `Its architect, ${words.session} ${by},`;
    if (toolName === PLAN_TOOL) {
        const did = allowed ? "approved the plan" : "sent the plan back for changes";
        return { said: `${who} ${did}.`, withInput: false };
    }
    if (toolName === QUESTION_TOOL && by !== null) {
        const did = allowed ? "answered the questions" : "refused to answer the questions";
        return { said: `${who} ${did}.`, withInput: false };
    }
    return { said: `${who} ${allowed ? "allowed" : "denied"} ${toolName}:`, withInput: true };
}
