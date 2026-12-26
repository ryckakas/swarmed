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

/** A finger that went down on a request. */
export interface Finger {
    /** Which one, as the browser numbers them (`pointerId`). */
    id: number;
    down: number;
    /** `null` while it is on the glass. */
    up: number | null;
}

/**
 * `fingers` once one more, numbered `id`, went down at `down`. `alone` says that no other was on
 * the glass then (`isPrimary`): one noted as still there was lifted without a word, and would
 * speak for every press to come.
 */
export function wentDown(fingers: Finger[], id: number, down: number, alone: boolean): Finger[] {
    const others = alone ? fingers.filter((finger) => finger.up !== null) : fingers;
    return [...pressing(others, down), { id, down, up: null }];
}

/** `fingers` once the one numbered `id` was lifted at `up`, wherever that was. */
export function lifted(fingers: Finger[], id: number, up: number): Finger[] {
    return fingers.map((finger) =>
        finger.id === id && finger.up === null ? { ...finger, up } : finger,
    );
}

/** `fingers` once a press was told: those still on the glass have theirs to come. */
export function pressTold(fingers: Finger[]): Finger[] {
    return fingers.filter((finger) => finger.up === null);
}

/** Those of `fingers` a press at `now` can be of: on the glass, or lifted a moment ago. */
export function pressing(fingers: Finger[], now: number): Finger[] {
    return fingers.filter(({ up }) => up === null || now - up < PRESS_FOLLOWS_MS);
}

/**
 * Whether a press at `now` is meant for the request it lands on, which appeared at `since`: only
 * if it began once the request had been there for a moment. What counts is when its finger went
 * down, not when it was lifted, or a slow press on what stood there before would still allow
 * something. A press does not say which of several `fingers` it is of: the one that went down
 * first speaks for it, so that a second finger put down later excuses no early one. A press with
 * no finger, as from a screen reader or a keyboard, says only when it acted: one lifted long ago
 * pressed nothing, and must not speak for it, or every such press would be refused for good.
 * Every time is an event's own (`timeStamp`), which a page too busy to hear it at once does not
 * change.
 */
export function pressMeant(since: number, fingers: Finger[], now: number): boolean {
    const downs = pressing(fingers, now).map((finger) => finger.down);
    const began = downs.length > 0 ? Math.min(...downs) : now;
    return began - since >= SAFE_AFTER_MS;
}
