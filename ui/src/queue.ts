// What the queue of waiting messages says about itself. Pure, so it can be tested.

import type { QueuedMessage } from "./api/types";
import type { Draft } from "./sending";
import { type Words, wordsFor } from "./wording";

/** The edit of a waiting message under way: what its box holds, and what it was opened with. */
export interface QueueEdit {
    draft: Draft;
    /** To tell an edit that changed nothing. */
    opened: Draft;
}

/** The edits of waiting messages under way, by session and then by the message's id. */
export type QueueEdits = Record<number, Record<number, QueueEdit>>;

/** `edits` with message `message` of session `id`'s now `edit`, or over with `null`. */
export function withQueueEdit(
    edits: QueueEdits,
    id: number,
    message: number,
    edit: QueueEdit | null,
): QueueEdits {
    const { [message]: _was, ...rest } = edits[id] ?? {};
    const { [id]: _all, ...others } = edits;
    const now = edit === null ? rest : { ...rest, [message]: edit };
    return Object.keys(now).length === 0 ? others : { ...others, [id]: now };
}

/**
 * `edits` with what the open edit of message `message` holds now `draft`, or over with `null`. The
 * same for one not open: an image pasted into it can arrive after it closed.
 */
export function queueEditChanged(
    edits: QueueEdits,
    id: number,
    message: number,
    draft: Draft | null,
): QueueEdits {
    const edit = edits[id]?.[message];
    if (edit === undefined) {
        return edits;
    }
    return withQueueEdit(edits, id, message, draft === null ? null : { ...edit, draft });
}

/**
 * Whether an edit leaves the message as it was opened: the same words, the same files and no image
 * pasted in. White space around the words is no part of them: a message is sent without it.
 */
export function queueEditUnchanged({ draft, opened }: QueueEdit): boolean {
    const sameFiles =
        opened.files.length === draft.files.length &&
        opened.files.every((file, at) => draft.files[at] === file);
    return draft.text.trim() === opened.text.trim() && sameFiles && draft.images.length === 0;
}

/** The edits once session `id`'s queue holds `queue`: that of a message no longer in it goes. */
export function editsQueued(
    edits: QueueEdits,
    id: number,
    queue: QueuedMessage[] | undefined,
): QueueEdits {
    const waiting = new Set((queue ?? []).map((message) => message.id));
    const gone = Object.keys(edits[id] ?? {}).filter((message) => !waiting.has(Number(message)));
    return gone.reduce((kept, message) => withQueueEdit(kept, id, Number(message), null), edits);
}

/**
 * The queue's heading: how many messages wait, and when the first goes. While one of them is
 * open for editing (`edits`, by message) and it is the first, the queue sends nothing by itself,
 * so it says that instead.
 */
export function queueHeading(
    queue: QueuedMessage[],
    busy: boolean,
    edits: Record<number, unknown>,
    words: Words = wordsFor("plain"),
): string {
    const count = queue.length === 1 ? "1 message waiting" : `${queue.length} messages waiting`;
    if (queue[0] !== undefined && edits[queue[0].id] !== undefined) {
        return `${count}, the first sent once you finish editing it`;
    }
    return busy ? `${count}, sent when the ${words.terms.agent} is done` : count;
}

/** How many changes of session `sessionId`'s queue were heard, by session. */
export function changesHeard(heard: Record<number, number>, sessionId: number): number {
    return heard[sessionId] ?? 0;
}

/** `heard`, with one more change of session `sessionId`'s queue heard. */
export function oneMoreHeard(
    heard: Record<number, number>,
    sessionId: number,
): Record<number, number> {
    return { ...heard, [sessionId]: changesHeard(heard, sessionId) + 1 };
}

/**
 * The queues once the core answered that session `sessionId`'s queue holds `messages`, asked
 * when `asked` changes of it had been heard: as they were if one was heard since. Every change
 * is published, so that one is as new as the answer or newer, and an answer can reach the
 * window after an event published later.
 */
export function queuesAnswered(
    queues: Record<number, QueuedMessage[]>,
    heard: Record<number, number>,
    answer: { sessionId: number; messages: QueuedMessage[]; asked: number },
): Record<number, QueuedMessage[]> {
    const { sessionId, messages, asked } = answer;
    return changesHeard(heard, sessionId) === asked ? { ...queues, [sessionId]: messages } : queues;
}
