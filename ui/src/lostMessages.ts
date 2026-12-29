import { create } from "zustand";
import { type Api, LinkError } from "./api/client";
import type { AgentEvent, QueuedMessage } from "./api/types";
import { typedAgain } from "./githubMentions";
import type { Mark } from "./keptDrafts";
import { type AppContext, splitAppContexts } from "./mcpApps";
import { forgetTokens } from "./pastes";
import { type Draft, NO_DRAFT } from "./sending";
import { useStore } from "./store";
import { bringBack } from "./takeBack";
import { splitFiles } from "./transcript";
import { linkUp } from "./tries";

// Messages sent from the phone screens whose answer was lost: the Mac has them, or not. Nothing
// typed may be lost, so each comes back into the message box, which says so.
//
// First the Mac is asked what came of the message (`api/presses.ts`), and Send is off meanwhile. It
// leaves the box where the Mac took it. Where it did not get it, that is said, and it is there to be
// sent again. Only where the Mac cannot say, as an older one, or got it and no longer knows whether
// it took or refused it, are the conversation and the queue read again: looked at before, they would
// say that it is missing while it is on its way still. If either has the message, it leaves the box;
// if neither does, it was not sent. Where that cannot be told it stays, and so does what is said of
// it.

/** A message as it was handed over, and how often its like was there just before. */
export interface Sending {
    text: string;
    files: string[];
    /** `null` where the conversation or the queue was not read then. */
    before: number | null;
    /** Whether a conversation shows it at all: a command that Swarmed does itself, it may not. */
    shown: boolean;
    /** The press it went out by, once that has a name. */
    press?: Mark;
}

/**
 * What is known of a message that came back: nothing while the Mac is asked what came of it
 * (`sought`), nor until all was read again (`asked`), nor after it (`unsure`); that it was not sent,
 * by the Mac's word (`not_done`), or by what was read (`missing`), which it may be found to be all
 * the same, as it can be on its way still; or that it was (`there`), though the box holds it,
 * written on since.
 */
export type Known = "sought" | "asked" | "unsure" | "not_done" | "missing" | "there";

export interface Lost {
    sending: Sending;
    /** What of it came back into the box. */
    back: Draft;
    contexts: AppContext[];
    /** Whether the queue was read since. */
    queueRead: boolean;
    known: Known;
    /** Whether the Mac said that it got it, and no more than that. */
    got: boolean;
}

/** The messages of each session that came back so, for as long as its box holds anything. */
export const useLostMessages = create<Record<number, Lost[]>>(() => ({}));

/** What the box of a session says of the messages that came back to it: the least certain. */
export function knownOf(lost: readonly Pick<Lost, "known">[] | undefined): Known | null {
    const order: Known[] = ["sought", "asked", "unsure", "there", "not_done", "missing"];
    return order.find((known) => lost?.some((one) => one.known === known)) ?? null;
}

/** Whether the Mac said that it got the message `knownOf` speaks of, and no more than that. */
export function isGot(lost: readonly Pick<Lost, "known" | "got">[] | undefined): boolean {
    const known = knownOf(lost);
    return lost?.find((one) => one.known === known)?.got ?? false;
}

/** What is to be kept of a message about to be handed over to session `id`. */
export function sendingOf(id: number, text: string, files: string[], shown: boolean): Sending {
    const { events, queues } = useStore.getState();
    const [said, queue] = [events[id], queues[id]];
    const like = { text, files };
    return { text, files, shown, before: said && queue ? timesIn(like, said, queue) : null };
}

/** A message that comes back: how it was handed over, and what of it the box gets. */
export type CameBack = Pick<Lost, "sending" | "back" | "contexts">;

/**
 * Brings a message whose answer was lost back into session `id`'s box, and looks it up. The same
 * for one the Mac `got` without knowing any more what came of it: it may have refused it.
 */
export function messageLost(api: Api, id: number, message: CameBack, got = false) {
    cameBack(id, message, { known: "asked", got });
    readAgain(api, id, message.back);
}

/** Brings one back whose answer was lost while the Mac is asked what came of it. */
export function messageSought(id: number, message: CameBack) {
    cameBack(id, message, { known: "sought", got: false });
}

/** The same for one that stands in the box already, as a page before this one had brought it back. */
export function messageStillSought(id: number, message: CameBack) {
    lostNow(id, message, { known: "sought", got: false });
}

/** The messages of `lost` that may have arrived for all that is known, and are looked for. */
export function stillLookedFor(lost: readonly Lost[] | undefined): Lost[] {
    return lost?.filter(({ known }) => LOOKED_FOR.includes(known)) ?? [];
}

const LOOKED_FOR: readonly Known[] = ["sought", "asked", "unsure"];

function cameBack(id: number, message: CameBack, stands: Pick<Lost, "known" | "got">) {
    bringBack(id, message.back);
    useStore.getState().putAppContextsBack(id, message.contexts);
    lostNow(id, message, stands);
}

function lostNow(id: number, message: CameBack, stands: Pick<Lost, "known" | "got">) {
    const lost: Lost = { ...message, ...stands, queueRead: false };
    useLostMessages.setState((all) => ({ [id]: [...(all[id] ?? []), lost] }));
    watched();
}

/**
 * What came of the message that came `back` to session `id` by `messageSought`: the Mac has it
 * (`there`), or did not get it (`not_done`), or refused it (`refused`). Or it is to be looked up, as
 * the Mac could not say (`unknown`), or not whether it took or refused what it `got`. Whether it
 * still stood in the box: one taken out by hand is nobody's concern.
 */
export function messageFoundOut(
    api: Api,
    id: number,
    back: Draft,
    came: "there" | "not_done" | "refused" | "unknown" | "got",
): boolean {
    const lost = useLostMessages.getState()[id]?.find((one) => one.back === back);
    if (lost === undefined) {
        return false;
    }
    if (came === "refused") {
        forgotten(id, lost);
    } else if (came === "unknown" || came === "got") {
        noted(id, lost, { known: "asked", got: came === "got" });
        readAgain(api, id, back);
    } else {
        const now = noted(id, lost, { known: came });
        if (came === "there") {
            takenOut(id, now);
        }
    }
    return true;
}

/** Notes what is known of `lost`, and nothing else of it. */
function noted(id: number, lost: Lost, stands: Partial<Pick<Lost, "known" | "got">>): Lost {
    const now = { ...lost, ...stands };
    changed(id, (one) => (one === lost ? now : one));
    return now;
}

/** Has session `id`'s conversation and queue read again for the message that came `back`. */
function readAgain(api: Api, id: number, back: Draft) {
    // The conversation is read again wherever it is on screen, and else as it is opened.
    useStore.getState().doubtSession(api, id);
    void queueReadAgain(api, id, back);
}

async function queueReadAgain(api: Api, id: number, back: Draft) {
    for (let read = false; !read; ) {
        await linkUp();
        read = await useStore
            .getState()
            .queueAnswer(id, api.sessionQueue(id))
            // Refused, as for a session that is gone, it is as if it were not known.
            .then(() => true)
            .catch((error: unknown) => !(error instanceof LinkError));
    }
    changed(id, (one) => (one.back === back ? { ...one, queueRead: true } : one));
    lookedUp(id);
}

/**
 * How many messages of `events` and `queue` are `sent`, told by their words and files. Not by what
 * apps left for the agent with it, which a page after this one no longer has.
 */
function timesIn(
    sent: Pick<Sending, "text" | "files">,
    events: AgentEvent[],
    queue: QueuedMessage[],
): number {
    const wordsOf = (message: string) => splitAppContexts(typedAgain(message)).text.trim();
    const words = wordsOf(sent.text);
    const is = (message: string) => {
        const { text, files } = splitFiles(message);
        return files.length === sent.files.length && wordsOf(text) === words;
    };
    const said = events.filter((event) => event.type === "user_message" && is(event.text));
    return said.length + queue.filter(({ text }) => is(text)).length;
}

/** What is known of `lost` now that `events` and `queue` were read. */
function knownNow(lost: Lost, events: AgentEvent[], queue: QueuedMessage[]): Lost {
    const { sending } = lost;
    if (!sending.shown || lost.known === "there") {
        return lost.known === "asked" ? { ...lost, known: "unsure" } : lost;
    }
    const times = timesIn(sending, events, queue);
    if (sending.before === null) {
        // None at all, it is not there; one there may be from before.
        return times === 0
            ? { ...lost, known: "missing", sending: { ...sending, before: 0 } }
            : { ...lost, known: "unsure" };
    }
    return { ...lost, known: times > sending.before ? "there" : "missing" };
}

/** Goes through what came back to session `id`, with what is read of it by now. */
function lookedUp(id: number) {
    const { events, queues } = useStore.getState();
    const [said, queue] = [events[id], queues[id] ?? []];
    if (said === undefined) {
        return;
    }
    const before = useLostMessages.getState()[id] ?? [];
    const now = before.map((one) => (one.queueRead ? knownNow(one, said, queue) : one));
    useLostMessages.setState({ [id]: now });
    // Once each: what one wrote on is one's own from then on, whatever it comes to say.
    for (const one of now.filter((each, at) => each.known !== before[at]?.known)) {
        if (one.known === "there") {
            takenOut(id, one);
        }
    }
}

/** Takes `lost` out of session `id`'s box again, unless it was written on there. */
function takenOut(id: number, lost: Lost) {
    const { drafts, appContexts, editDraft, keepAppContext } = useStore.getState();
    const left = draftWithout(drafts[id] ?? NO_DRAFT, lost.back);
    if (left === null) {
        return;
    }
    forgotten(id, lost);
    editDraft(id, left);
    forgetTokens(lost.back.text);
    for (const context of lost.contexts) {
        if (appContexts[id]?.includes(context)) {
            keepAppContext(id, context.toolUseId, null);
        }
    }
}

/**
 * `draft` without what came `back` into it (`joined` in `sending.ts`), or `null` where that was
 * written on: what is typed is never taken for what was sent. For New's box too, which keeps the
 * words of a start until it is there.
 */
export function draftWithout(draft: Draft, back: Draft): Draft | null {
    const rest: Draft = {
        text: draft.text,
        files: draft.files.filter((file) => !back.files.includes(file)),
        images: draft.images.filter((image) => !back.images.includes(image)),
        drawing: draft.drawing === back.drawing ? undefined : draft.drawing,
        // None was sent, as nothing is while photos are made: these were added since.
        making: draft.making,
    };
    if (back.text.trim() === "") {
        return rest;
    }
    // Between the lines that stand between two parts of a box, or at its ends.
    const [box, part] = [`\n\n${draft.text}\n\n`, `\n\n${back.text}\n\n`];
    const at = box.indexOf(part);
    if (at === -1) {
        return null;
    }
    const others = [box.slice(2, at), box.slice(at + part.length, -2)];
    return { ...rest, text: others.filter((other) => other !== "").join("\n\n") };
}

/** What was said of `lost` is said no more, though it may stand in the box. */
function forgotten(id: number, lost: Lost) {
    useLostMessages.setState((all) => ({ [id]: all[id]?.filter((one) => one !== lost) ?? [] }));
}

function changed(id: number, change: (lost: Lost) => Lost) {
    useLostMessages.setState((all) => ({ [id]: all[id]?.map(change) ?? [] }));
}

let unwatch: (() => void) | null = null;

/** Follows the conversations, the queues and the boxes for as long as a message is looked for. */
function watched() {
    unwatch ??= useStore.subscribe((state, before) => {
        const read = state.events !== before.events || state.queues !== before.queues;
        if (!read && state.drafts === before.drafts) {
            return;
        }
        for (const id of sessionsLost()) {
            if (state.drafts[id] === undefined) {
                // Sent again, or taken out by hand; or the session is gone.
                useLostMessages.setState({ [id]: [] });
            } else if (read) {
                lookedUp(id);
            }
        }
        if (sessionsLost().length === 0) {
            unwatch?.();
            unwatch = null;
        }
    });
}

/** The sessions with a message that came back so. */
function sessionsLost(): number[] {
    return Object.entries(useLostMessages.getState())
        .filter(([, lost]) => lost.length > 0)
        .map(([id]) => Number(id));
}
