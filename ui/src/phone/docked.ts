import type { RequestItem } from "../pending";

// What the dock shows of the open requests. Pure, so it can be tested.

/**
 * The place in `requests` of the one the user went to (`chosen`, by its id), or the first, which
 * waits longest, while they went to none or that one was answered.
 */
export function shownAt(requests: readonly RequestItem[], chosen: string | null): number {
    return Math.max(
        requests.findIndex((request) => request.requestId === chosen),
        0,
    );
}

/** A field and the ring round it, in pixels. */
const TO_TYPE = 64;

/** The buttons of a request, in pixels. */
export interface Buttons {
    /** All of them together, in as many rows as they need. */
    height: number;
    /** The tallest one. */
    tallest: number;
}

/**
 * Whether a request's buttons stay in view while the rest of it scrolls under them in the dock,
 * which is `room` high. Only while its title and one full line of what is asked, which ends
 * `read` below its top, stand above them: nobody allows what they could not have seen. In several
 * rows, which large text makes of them, only while they leave as much as they take, too. And a
 * field being typed in goes before both. Not in view, they come after the request, as one scrolls.
 */
export function buttonsHeld(
    buttons: Buttons,
    room: number,
    read: number,
    typing: boolean,
): boolean {
    const inOneRow = buttons.height < 2 * buttons.tallest;
    const needed = Math.max(read, typing ? TO_TYPE : 0, inOneRow ? 0 : buttons.height);
    return room - buttons.height >= needed;
}

/**
 * Where in `asked`, what a request asks as it is drawn, the first thing that says something is. A
 * tool's input is drawn as JSON, whose first lines can be a brace and a name alone: what counts is
 * the first value.
 */
export function firstSaid(asked: string): number {
    const before = /^(?:[\s{[]|"(?:[^"\\]|\\.)*":)*/.exec(asked)?.[0].length ?? 0;
    return Math.min(before, Math.max(asked.length - 1, 0));
}
