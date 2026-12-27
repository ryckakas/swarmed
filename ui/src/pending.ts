import type { AgentEvent, SessionEvent } from "./api/types";
import { type Asking, questionsOf, SKIPPED } from "./questions";
import { type Item, PLAN_TOOL, toItems } from "./transcript";

// Which request the shortcuts answer, and whether plan feedback and half-given answers still
// belong to one that waits. Pure, so the same pending-request rules govern display, delivery and
// tests.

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
 * What an agent, or a command the user sent, asks in the conversation: to allow something, to
 * answer questions, to accept a change to Swarmed's configuration, or to allow a site.
 */
export type RequestItem = Extract<Item, { kind: "permission" | "asked" | "proposal" | "site" }>;

/**
 * Whether an item of a transcript is a request that still waits for the user. The core picks what
 * waits from a stored history by the same rule, over what `toItems` makes of it (`places` in
 * `crates/core/src/sessions/waiting.rs`): change both in one change.
 */
export function isOpenRequest(item: Item): item is RequestItem {
    switch (item.kind) {
        case "permission":
            // It leaves the transcript once it is decided.
            return true;
        case "asked":
            return item.said === null;
        case "proposal":
            return item.accepted === null;
        case "site":
            return item.answer === null;
        default:
            return false;
    }
}

/** What the store holds of what sessions said: conversations, and what cards read of others. */
interface Said {
    events: Record<number, AgentEvent[] | undefined>;
    asked: Record<number, { events: AgentEvent[] } | undefined>;
}

/**
 * What says what session `id` asks, read over the link there is now: its conversation where that
 * was opened, else the few events a card on the phone screens reads. `undefined` until then.
 */
export function askedRead({ events, asked }: Said, id: number): AgentEvent[] | undefined {
    return events[id] ?? asked[id]?.events;
}

/**
 * The requests of a transcript that still wait for the user, the oldest first: what the phone
 * screens dock above the message box, and leave out of the transcript there.
 */
export function openRequests(items: Item[]): RequestItem[] {
    return items.filter(isOpenRequest);
}

/**
 * The few of a session's `events` that say what it waits on: those that opened a request which is
 * still open or say which architect it was put to, and the one its agent ended with, if no message was sent since. The core answers with
 * the same for a session that failed (`sessionEvents` with `waiting`), and without the last for any
 * other.
 */
export function eventsWaiting(events: AgentEvent[]): AgentEvent[] {
    const requests = openRequests(toItems(events));
    const open = new Set(requests.map((item) => item.key));
    const ids = new Set(requests.map((item) => item.requestId));
    const put = (one: AgentEvent) => one.type === "request_put" && ids.has(one.request_id);
    const last = events.findLastIndex(
        (one) => one.type === "exited" || one.type === "user_message",
    );
    return events.filter(
        (one, at) => open.has(at) || put(one) || (at === last && one.type === "exited"),
    );
}

/** The answers half given in each session, by its id and then by the request they answer. */
export type HalfAnswers = Record<number, Record<string, Asking>>;

/**
 * An answer sent from a window elsewhere: which of its request's buttons was pressed, as that names
 * it, and never what was typed. It is on its way, or its answer was lost and the Mac is being asked
 * what came of it, or it is done and its request about to go. Or the Mac said that it did not get
 * it (`not_done`), which the request says until it is answered again.
 */
export interface AnswerGoing {
    pressed: string | boolean;
    is: "sent" | "sought" | "done" | "not_done";
}

/** Whether `going` has its request take no other press. */
export function holdsRequest(going: AnswerGoing | undefined): going is AnswerGoing {
    return going !== undefined && going.is !== "not_done";
}

/** The answers on their way from each session, by its id and then by the request they answer. */
export type AnswersGoing = Record<number, Record<string, AnswerGoing>>;

/**
 * Half-given answers, or answers on their way, once session `id`'s transcript reads `events`: those
 * whose request no longer waits go, however it was answered. `undefined`, a transcript not read,
 * says nothing of its requests and drops nothing: each new link to the events forgets the
 * transcripts, and an answer half given outlasts that.
 */
export function answersWaiting<T>(
    answers: Record<number, Record<string, T>>,
    id: number,
    events: AgentEvent[] | undefined,
): Record<number, Record<string, T>> {
    const held = answers[id];
    if (held === undefined || events === undefined) {
        return answers;
    }
    const waiting = new Set(openRequests(toItems(events)).map((item) => item.requestId));
    return onlyThose(answers, id, held, (requestId) => waiting.has(requestId));
}

/** `answers` with those alone of session `id`, `held`, that `stays` says; the same if all do. */
function onlyThose<T>(
    answers: Record<number, Record<string, T>>,
    id: number,
    held: Record<string, T>,
    stays: (requestId: string, answer: T) => boolean,
): Record<number, Record<string, T>> {
    const kept = Object.entries(held).filter(([requestId, answer]) => stays(requestId, answer));
    if (kept.length === Object.keys(held).length) {
        return answers;
    }
    const { [id]: _gone, ...others } = answers;
    return kept.length === 0 ? others : { ...others, [id]: Object.fromEntries(kept) };
}

/** `answersWaiting` after a session event, which may have settled the request of one. */
export function answersAfter<T>(
    answers: Record<number, Record<string, T>>,
    events: AgentEvent[] | undefined,
    published: SessionEvent,
): Record<number, Record<string, T>> {
    const id = published.session_id;
    if (answers[id] === undefined || events === undefined) {
        return answers;
    }
    return answersWaiting(answers, id, [...events, published.event]);
}

/**
 * The answers on their way once what session `id` asks was read anew: `answersWaiting`, without
 * those that are done. A request that still waits by then can be answered again.
 */
export function goingAfterRead(
    going: AnswersGoing,
    id: number,
    events: AgentEvent[],
): AnswersGoing {
    const waiting = answersWaiting(going, id, events);
    const held = waiting[id];
    return held === undefined
        ? waiting
        : onlyThose(waiting, id, held, (_, answer) => answer.is !== "done");
}

/**
 * `going` with how the answer to `requestId` stands, or without it. One that is not there any more
 * stays gone: its request went, or its session.
 */
export function goingStands(
    going: AnswersGoing,
    id: number,
    requestId: string,
    is: AnswerGoing["is"] | null,
): AnswersGoing {
    const held = going[id];
    const answer = held?.[requestId];
    if (held === undefined || answer === undefined) {
        return going;
    }
    return is === null
        ? onlyThose(going, id, held, (other) => other !== requestId)
        : { ...going, [id]: { ...held, [requestId]: { ...answer, is } } };
}

/** `answers` with where session `id`'s user is among the questions of `requestId`. */
export function answerHeld(
    answers: HalfAnswers,
    id: number,
    requestId: string,
    asking: Asking,
): HalfAnswers {
    return { ...answers, [id]: { ...answers[id], [requestId]: asking } };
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
