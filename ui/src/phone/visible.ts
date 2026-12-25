// How much of the screen the phone screens fill. An on-screen keyboard covers the page without
// making it smaller, so what stands at the bottom, the message box and what an agent asks, would
// lie under it: the screens are as high as what is left (`visualViewport`), and start where that
// starts, as some browsers push the page up for the keyboard. Zooming in with two fingers shrinks
// the same figures, and must change nothing: the user looks closer at a page that stays as it is.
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
