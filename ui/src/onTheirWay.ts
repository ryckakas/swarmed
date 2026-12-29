import { create } from "zustand";
import type { NamedPress } from "./api/client";
import type { Mark } from "./keptDrafts";
import type { Sending } from "./lostMessages";
import type { ReviewComment } from "./review";
import type { Draft } from "./sending";

// What the user sent or started and that is not settled yet, with the press it went out by. It has
// left its box, or will as soon as it is there, so nothing else in the page knows its words.
//
// The page needs none of it itself: whoever sends has the words until they are sent, and puts them
// back where that fails. But the phone app is to have them all that time, as Android can end it with
// the page in between (`keepDrafts.ts`). Without its press, a text was not sent so far. With one it
// may have been, and the next page asks what came of it before it is sent again.

/** A message on its way out of a session's box. */
export interface GoingMessage {
    /** What would come back into the box. */
    draft: Draft;
    /** What it is handed over as, once it is, with its press once that has a name. */
    sending?: Sending | undefined;
}

/** Comments on their way to an agent. */
export interface GoingComments {
    comments: ReviewComment[];
    press?: Mark;
    /**
     * Whether they are back among the task's comments, marked as maybe sent, while the host is asked
     * what came of them.
     */
    back?: boolean;
}

/** A start from New, once it was asked for. Its words stay in the box until it is there. */
export interface GoingStart {
    press: Mark;
    /** The task it was asked for as; `null` for a session in a task. */
    name: string | null;
    before: readonly number[];
    words: Draft;
}

interface OnTheirWay {
    /** By session, in the order they were sent. */
    messages: Record<number, GoingMessage[]>;
    /** By task. */
    comments: Record<number, GoingComments[]>;
    /** By `placeKey`: there is one at a time. */
    starts: Record<string, GoingStart>;
}

export const useOnTheirWay = create<OnTheirWay>(() => ({ messages: {}, comments: {}, starts: {} }));

/** `press` as of now. */
export function marked(press: NamedPress): Mark {
    return { ...press, at: Date.now() };
}

/** One of several that are on their way from one place. */
export interface Going<T> {
    /** Notes more of it. */
    now(more: Partial<T>): void;
    /** It is settled, or somebody else has its words now. */
    over(): void;
}

function going<T extends object>(
    lists: "messages" | "comments",
    id: number,
    first: T,
    all: () => Record<number, T[]>,
): Going<T> {
    let one = first;
    const set = (list: T[]) => {
        const { [id]: _, ...others } = all();
        const now = list.length === 0 ? others : { ...others, [id]: list };
        useOnTheirWay.setState({ [lists]: now } as Partial<OnTheirWay>);
    };
    set([...(all()[id] ?? []), one]);
    return {
        now: (more) => {
            const next = { ...one, ...more };
            set((all()[id] ?? []).map((other) => (other === one ? next : other)));
            one = next;
        },
        over: () => set((all()[id] ?? []).filter((other) => other !== one)),
    };
}

/** `draft` leaves session `id`'s box. To be said before the box is emptied: its words are then never in neither. */
export function messageGoes(id: number, draft: Draft): Going<GoingMessage> {
    return going("messages", id, { draft }, () => useOnTheirWay.getState().messages);
}

/** `comments` leave those of task `id`; or are `back` among them, with the `press` they went by. */
export function commentsGo(id: number, comments: GoingComments): Going<GoingComments> {
    return going("comments", id, comments, () => useOnTheirWay.getState().comments);
}

/** The start at the place `key` was asked for; `null` once it is settled. */
export function startGoes(key: string, start: GoingStart | null) {
    const { [key]: before, ...starts } = useOnTheirWay.getState().starts;
    if (start !== null || before !== undefined) {
        useOnTheirWay.setState({ starts: start === null ? starts : { ...starts, [key]: start } });
    }
}
