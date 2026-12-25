// When a request that just appeared takes a press. Pure, so it can be tested.

/**
 * How long, in milliseconds, a request takes no press once it stands where it does. Longer than
 * a finger already on its way down takes to land, and than a second tap of a double tap.
 */
export const SAFE_AFTER_MS = 600;

/**
 * How long, in milliseconds, after a finger was lifted a press can still be its own. A browser
 * that waits for a second tap tells a press some 300 after the first.
 */
export const PRESS_FOLLOWS_MS = 400;

/** The last finger that went down on a request. */
export interface Finger {
    /** Which one, as the browser numbers them (`pointerId`). */
    id: number;
    down: number;
    /** `null` while it is on the glass. */
    up: number | null;
}

/** `finger` once the one numbered `id` was lifted at `up`, wherever that was. */
export function lifted(finger: Finger | null, id: number, up: number): Finger | null {
    return finger?.id === id && finger.up === null ? { ...finger, up } : finger;
}

/**
 * Whether a press at `now` is meant for the request it lands on, which appeared at `since`: only
 * if it began once the request had been there for a moment. What counts is when its `finger` went
 * down, not when it was lifted, or a slow press on what stood there before would still allow
 * something. A press with no finger, as from a screen reader or a keyboard, says only when it
 * acted: one lifted long ago pressed nothing, and must not speak for it, or every such press
 * would be refused for good. Every time is an event's own (`timeStamp`), which a page too busy to
 * hear it at once does not change.
 */
export function pressMeant(since: number, finger: Finger | null, now: number): boolean {
    const its = finger !== null && (finger.up === null || now - finger.up < PRESS_FOLLOWS_MS);
    return (its ? finger.down : now) - since >= SAFE_AFTER_MS;
}
