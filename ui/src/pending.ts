import type { AgentEvent, SessionEvent } from "./api/types";
import { questionsOf, SKIPPED } from "./questions";
import { type Item, PLAN_TOOL, toItems } from "./transcript";

// Which request the shortcuts answer, and whether plan feedback still belongs to it. Pure,
// so the same pending-request rules govern display, delivery and tests.

/** A request a shortcut answers, and what the agent is told if the answer is no. */
export interface ShortcutRequest {
    requestId: string;
    refusal: string;
}

const DECLINED = "The user declined this action.";

/** The particular plan the user wants to discuss before approving it. */
export interface PlanRevision {
    requestId: string;
}

/** Whether revision feedback still belongs to the latest open request, which must be a plan. */
export function revisionPending(
    events: AgentEvent[] | undefined,
    revision: PlanRevision | undefined,
): boolean {
    if (revision === undefined) {
        return false;
    }
    const request = toItems(events ?? []).findLast((item) => item.kind === "permission");
    return (
        request?.kind === "permission" &&
        request.toolName === PLAN_TOOL &&
        request.requestId === revision.requestId
    );
}

/** Revision intents after a session event, dropping one whose plan no longer waits. */
export function revisionsAfter(
    revisions: Record<number, PlanRevision>,
    events: AgentEvent[] | undefined,
    published: SessionEvent,
): Record<number, PlanRevision> {
    const id = published.session_id;
    const revision = revisions[id];
    if (revision === undefined || revisionPending([...(events ?? []), published.event], revision)) {
        return revisions;
    }
    const kept = { ...revisions };
    delete kept[id];
    return kept;
}

/**
 * The request the allow shortcut, or with `allow` false the deny shortcut, would answer: the
 * last one still open in the transcript. Questions the agent puts to the user cannot be
 * allowed by a key, since allowing them without answers tells the agent nothing; denying
 * them is what Skip on the question does, and says the same.
 */
export function shortcutRequest(items: Item[], allow: boolean): ShortcutRequest | null {
    const request = items.findLast((item) => item.kind === "permission");
    if (request?.kind !== "permission") {
        return null;
    }
    const asks = questionsOf(request.toolName, request.input) !== null;
    if (asks && allow) {
        return null;
    }
    return { requestId: request.requestId, refusal: asks ? SKIPPED : DECLINED };
}
