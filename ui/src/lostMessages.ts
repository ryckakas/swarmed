import { create } from "zustand";
import { type Api, LinkError } from "./api/client";
import type { AgentEvent, QueuedMessage } from "./api/types";
import { typedAgain } from "./githubMentions";
import type { AppContext } from "./mcpApps";
import { forgetTokens } from "./pastes";
import { type Draft, NO_DRAFT } from "./sending";
import { useStore } from "./store";
import { bringBack } from "./takeBack";
import { splitFiles } from "./transcript";
import { linkUp } from "./tries";

// Messages sent from the phone screens whose answer never came: the Mac has them, or not. Nothing
// typed may be lost, so each comes back into the message box, which says that the Mac did not say
// whether it got it. Then the conversation and the queue are read again. If either has the message,
// it leaves the box; if neither does, it was not sent, and is there to be sent again. Where that
// cannot be told it stays, and so does what is said of it.

/** A message as it was handed over, and how often its like was there just before. */
export interface Sending {
    text: string;
    files: string[];
    /** `null` where the conversation or the queue was not read then. */
    before: number | null;
    /** Whether a conversation shows it at all: a command that Swarmed does itself, it may not. */
    shown: boolean;
}

/**
 * What is known of a message that came back: nothing until all was read again (`asked`), nor after
 * it (`unsure`); that it was not sent (`missing`), which it may be found to be all the same, as it
 * can be on its way still; or that it was (`there`), though the box holds it, written on since.
 */
export type Known = "asked" | "unsure" | "missing" | "there";

interface Lost {
    sending: Sending;
    /** What of it came back into the box. */
    back: Draft;
    contexts: AppContext[];
    /** Whether the queue was read since. */
    queueRead: boolean;
    known: Known;
}

/** The messages of each session that came back so, for as long as its box holds anything. */
export const useLostMessages = create<Record<number, Lost[]>>(() => ({}));

/** What the box of a session says of the messages that came back to it: the least certain. */
export function knownOf(lost: readonly Pick<Lost, "known">[] | undefined): Known | null {
    const order: Known[] = ["asked", "unsure", "there", "missing"];
    return order.find((known) => lost?.some((one) => one.known === known)) ?? null;
}

/** What is to be kept of a message about to be handed over to session `id`. */
export function sendingOf(id: number, text: string, files: string[], shown: boolean): Sending {
    const { events, queues } = useStore.getState();
    const [said, queue] = [events[id], queues[id]];
    const like = { text, files };
    return { text, files, shown, before: said && queue ? timesIn(like, said, queue) : null };
}

/** Brings `back`, sent as `sending` with no answer, back into session `id`'s box, and looks it up. */
export function messageLost(
    api: Api,
    id: number,
    sending: Sending,
    back: Draft,
    contexts: AppContext[],
) {
    bringBack(id, back);
    useStore.getState().putAppContextsBack(id, contexts);
    const lost: Lost = { sending, back, contexts, queueRead: false, known: "asked" };
    useLostMessages.setState((all) => ({ [id]: [...(all[id] ?? []), lost] }));
    watched();
    // The conversation is read again wherever it is on screen, and else as it is opened.
    useStore.getState().doubtSession(api, id);
    void queueReadAgain(api, id, lost);
}

async function queueReadAgain(api: Api, id: number, lost: Lost) {
    for (let read = false; !read; ) {
        await linkUp();
        read = await useStore
            .getState()
            .queueAnswer(id, api.sessionQueue(id))
            // Refused, as for a session that is gone, it is as if it were not known.
            .then(() => true)
            .catch((error: unknown) => !(error instanceof LinkError));
    }
    changed(id, (one) => (one.back === lost.back ? { ...one, queueRead: true } : one));
    lookedUp(id);
}

/** How many messages of `events` and `queue` are `sent`, told by their words and files. */
function timesIn(
    sent: Pick<Sending, "text" | "files">,
    events: AgentEvent[],
    queue: QueuedMessage[],
): number {
    const words = typedAgain(sent.text).trim();
    const is = (message: string) => {
        const { text, files } = splitFiles(message);
        return files.length === sent.files.length && typedAgain(text).trim() === words;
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
    useLostMessages.setState((all) => ({ [id]: all[id]?.filter((one) => one !== lost) ?? [] }));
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
