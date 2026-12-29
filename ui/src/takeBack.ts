import { create } from "zustand";
import type { Api } from "./api/client";
import type { QueuedMessage } from "./api/types";
import { orLost } from "./foundLate";
import { typedAgain } from "./githubMentions";
import { splitAppContexts } from "./mcpApps";
import { tokensAgain } from "./pastes";
import { type Draft, joined, NO_DRAFT } from "./sending";
import { useStore } from "./store";
import { splitFiles } from "./transcript";
import { findSession } from "./tree";
import { nextTry } from "./tries";

// A message that waits its turn, taken back into the message box to write on it there: what the
// phone screens offer in place of the desktop's edit within the queue, where a box so small would
// stand between the on-screen keyboard and the one to write in.
//
// It is in the box before it leaves the queue, so that a connection lost in between never takes
// it. Until it has left, the queue would send it by itself, and its words a second time from the
// box: it is held, and taking it out is tried again, for as long as the page lasts and whatever it
// shows (`keepTrying`). The core holds one message of a session at a time, and only ever sends the
// first by itself. So of several that are leaving the first is held, and goes last: once it is
// out, the core may send the one after it at once.

/**
 * How often a hold on a waiting message is renewed: well within the core's ten seconds, after
 * which a hold nobody renews lapses.
 */
export const RENEW_MS = 3000;

/** Said while a message is in the box and the queue still has it. */
export const STILL_WAITS =
    "A message you took back is in the message box, but still in the queue too: it may be sent from there. Swarmed tries again every few seconds, or as soon as the Mac can be reached.";

/**
 * Said once the queue no longer has it, though no removal was answered. It was sent, or removed
 * elsewhere, or a removal went through and only its answer was lost: nothing tells which.
 */
export const NO_LONGER_WAITS =
    "A message you took back no longer waits. If the conversation shows it, it was sent, though its words may still be in the message box.";

type QueueApi = Pick<Api, "sessionQueue" | "sessionQueueHold" | "sessionQueueEdit" | "remote">;

/** The messages of each session that are in its message box and have not left its queue yet. */
export const useLeaving = create<Record<number, QueuedMessage[]>>(() => ({}));

/** Puts `back` into session `sessionId`'s message box, before what stands there. */
export function bringBack(sessionId: number, back: Draft) {
    const { drafts, editDraft } = useStore.getState();
    editDraft(sessionId, joined(back, drafts[sessionId] ?? NO_DRAFT));
}

/**
 * Takes waiting message `message` out of session `sessionId`'s queue and back into its message
 * box, with its files and what apps left for the agent with it. Held first, so that the queue
 * does not send it meanwhile: one that went already stays gone, and nothing comes back. Done once
 * it is in the box and taking it out was tried; what failed of that goes on by itself. Rejects
 * only where nothing came back.
 */
export function takeBack(api: QueueApi, sessionId: number, message: QueuedMessage): Promise<void> {
    return inTurn(sessionId, async () => {
        const before = leaving(sessionId);
        if (before.some(({ id }) => id === message.id)) {
            return;
        }
        const waiting = await held(api, sessionId, [...before, message]);
        if (!waiting.some(({ id }) => id === message.id)) {
            return;
        }
        putInBox(sessionId, message);
        useLeaving.setState({ [sessionId]: [...before, message] });
        try {
            await takeOut(api, sessionId, waiting);
        } catch {
            say(STILL_WAITS);
            void keepTrying(api, sessionId);
        }
    });
}

function leaving(sessionId: number): QueuedMessage[] {
    return useLeaving.getState()[sessionId] ?? [];
}

function putInBox(sessionId: number, message: QueuedMessage) {
    const { text, files } = splitFiles(message.text);
    const typed = typedAgain(text);
    const contexts = splitAppContexts(typed).contexts.map((context, at) => ({
        ...context,
        // Which call left it is not sent with it: a name of its own keeps it apart from the others.
        toolUseId: `queued-${message.id}-${at}`,
    }));
    bringBack(sessionId, { ...NO_DRAFT, text: tokensAgain(typed), files });
    useStore.getState().putAppContextsBack(sessionId, contexts);
}

/** What was last begun for each session, which the next waits for. */
const turns = new Map<number, Promise<unknown>>();

/** Runs `job` once what was begun for the session before is over: each looks, holds and removes. */
function inTurn(sessionId: number, job: () => Promise<void>): Promise<void> {
    const turn = (turns.get(sessionId) ?? Promise.resolve()).then(job, job);
    turns.set(sessionId, turn);
    return turn;
}

/**
 * Which of `messages` still wait, in the queue's order, with the first of them held. Told by their
 * words too: a Swarmed started again on the Mac counts its messages from one again, and one
 * changed elsewhere is not the one in the box.
 */
async function held(
    api: QueueApi,
    sessionId: number,
    messages: QueuedMessage[],
): Promise<QueuedMessage[]> {
    const queue = api.sessionQueue(sessionId);
    await useStore.getState().queueAnswer(sessionId, queue);
    const waiting = (await queue).filter((queued) =>
        messages.some(({ id, text }) => id === queued.id && text === queued.text),
    );
    const [first] = waiting;
    if (first === undefined || (await api.sessionQueueHold(sessionId, first.id))) {
        return waiting;
    }
    return held(api, sessionId, waiting.slice(1));
}

/**
 * Takes `waiting`, whose first is held, out of the queue: that one last. Ends as soon as an answer
 * was lost: the hold lapses long before that can be found out, so the queue is read and held anew
 * before the next of them is taken out.
 */
async function takeOut(api: QueueApi, sessionId: number, waiting: QueuedMessage[]) {
    for (const message of waiting.toReversed()) {
        const { queueAnswer } = useStore.getState();
        const gone = orLost(api, api.sessionQueueEdit(sessionId, message.id, "", []));
        await queueAnswer(sessionId, gone);
        left(sessionId, [message]);
    }
}

/** Notes that `gone` are out of the session's queue, and says nothing more of waiting ones. */
function left(sessionId: number, gone: QueuedMessage[]) {
    const still = leaving(sessionId).filter((message) => !gone.some(({ id }) => id === message.id));
    useLeaving.setState({ [sessionId]: still });
    if (Object.values(useLeaving.getState()).every((messages) => messages.length === 0)) {
        unsay(STILL_WAITS);
    }
}

/** The sessions `keepTrying` is at work for. */
const trying = new Set<number>();

/**
 * Renews the hold and tries again to take out what is leaving the session's queue, until all of
 * it has left. One try at a time, and none while the link is down: the first thing after that, as
 * the hold may have lapsed meanwhile.
 */
async function keepTrying(api: QueueApi, sessionId: number) {
    if (trying.has(sessionId)) {
        return;
    }
    trying.add(sessionId);
    while (leaving(sessionId).length > 0) {
        await nextTry(RENEW_MS);
        // What fails is said already, and tried again.
        await inTurn(sessionId, () => tryAgain(api, sessionId)).catch(() => undefined);
    }
    trying.delete(sessionId);
}

/**
 * Goes on taking `messages` out of the session's queue, which a page before this one took back: they
 * are in its box, and were not known to have left the queue as that page ended.
 */
export async function goOnTakingOut(api: QueueApi, sessionId: number) {
    try {
        await inTurn(sessionId, () => tryAgain(api, sessionId));
    } catch {
        say(STILL_WAITS);
        await keepTrying(api, sessionId);
    }
}

async function tryAgain(api: QueueApi, sessionId: number) {
    const messages = leaving(sessionId);
    if (findSession(useStore.getState().projects, sessionId) === undefined) {
        // Closed, and its queue with it.
        left(sessionId, messages);
        return;
    }
    const waiting = await held(api, sessionId, messages);
    const gone = messages.filter((message) => !waiting.some(({ id }) => id === message.id));
    if (gone.length > 0) {
        left(sessionId, gone);
        say(NO_LONGER_WAITS);
    }
    await takeOut(api, sessionId, waiting);
}

/** The lines of what the window says went wrong, without `line`. */
function linesWithout(problem: string | null, line: string): string[] {
    return (problem?.split("\n") ?? []).filter((said) => said !== line);
}

/** Says `line` under what the window says went wrong already, once. */
function say(line: string) {
    useStore.setState(({ problem }) => ({
        problem: [...linesWithout(problem, line), line].join("\n"),
    }));
}

/** Takes `line` away again, and nothing else that is said. */
function unsay(line: string) {
    useStore.setState(({ problem }) => ({
        problem: linesWithout(problem, line).join("\n") || null,
    }));
}
