// How much of the screen the phone screens fill. An on-screen keyboard covers the page without
// making it smaller, so what stands at the bottom, the message box and what an agent asks, would
// lie under it: the screens are as high as what is left (`visualViewport`), and start where that
// starts, as some browsers push the page up for the keyboard. Zooming in with two fingers shrinks
// the same figures, and must change nothing: the user looks closer at a page that stays as it is.
//
// It also says whether that keyboard is open, for what gives way to it. No browser tells, and
// neither the focus nor a low room does: a field keeps the focus as Back puts the keyboard away,
// and a phone on its side is low without one. What tells it is a room clearly lower than the same
// page had at that width without it, and that something is typed in, or was a moment ago.
//
// Pure, so it can be tested.

/** What of the page can be seen, as a browser says it (`window.visualViewport`). */
export interface Seen {
    /** Its height, in CSS pixels as large as `scale` makes them. */
    height: number;
    /** How far down the page it starts. */
    offsetTop: number;
    /** How far the user zoomed in; 1 for not at all. */
    scale: number;
}

/** Where the screens start and how high they are, in the page's own pixels. */
export interface Room {
    top: number;
    height: number;
}

/** Below this a scale is no zoom of the user's, only a browser's rounding. */
const ZOOMED = 1.01;

/** The room for the screens on a page `whole` high, of which `seen` can be seen. */
export function visibleRoom(seen: Seen, whole: number): Room {
    const height = Math.min(Math.round(seen.height * seen.scale), whole);
    // Zoomed in, it starts wherever the user looks.
    const top = seen.scale < ZOOMED ? Math.round(seen.offsetTop) : 0;
    return { top: Math.max(Math.min(top, whole - height), 0), height };
}

/** What the page is as it is looked at. */
export interface Page {
    width: number;
    /** Its height, which some browsers make lower for the keyboard, and others leave. */
    height: number;
    /** `null` where the browser does not say. */
    seen: Seen | null;
    /**
     * Whether a field has the focus, or had it a moment ago (`KEYBOARD_GOES_MS`): the keyboard is
     * still there then, on its way out.
     */
    typing: boolean;
}

/** The room there is, and what is to be known of the page to tell the next one. */
export interface Look extends Room {
    /** Whether the on-screen keyboard is open. */
    keyboard: boolean;
    width: number;
    /** How high the page is without the keyboard, as far as it was seen at this width. */
    without: number;
}

/**
 * How long, in milliseconds, the keyboard can take to go once nothing is typed in any more. A room
 * that is still as low after that is so without one, as half a screen shared with another app.
 */
export const KEYBOARD_GOES_MS = 1000;

/**
 * How much of the height, in pixels, only a keyboard takes: the lowest, on a phone on its side,
 * takes some 200. An address bar takes some 56, and the bar that offers to fill in a field 64.
 */
const ONLY_A_KEYBOARD = 140;

/** What is there on `page`, after `last` was; `null` for the first look. */
export function look(last: Look | null, page: Page): Look {
    const { width, height: whole, seen, typing } = page;
    const room = seen === null ? { top: 0, height: whole } : visibleRoom(seen, whole);
    // Turned, it is as high as another page.
    const known = typing && last?.width === width ? last.without : 0;
    const without = Math.max(whole, known);
    const keyboard = typing && without - room.height > ONLY_A_KEYBOARD;
    return { ...room, keyboard, width, without };
}

/**
 * Where the foot of the screens is, in words, for the press guard of what stands there
 * (`SafePresses`): that is gone while the keyboard is open, and is back, or somewhere else, under
 * a finger that was on its way to what stood there before.
 */
export function footAt({ top, height, keyboard }: Look): string {
    return `${keyboard ? "over the keyboard" : "at the end"} ${top + height}`;
}
