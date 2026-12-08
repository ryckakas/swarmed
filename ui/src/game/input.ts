/**
 * Keys to the game's actions, and the keys held.
 *
 * Keys are read by `code`, the key's place on the keyboard, so WASD sits under the left hand on
 * every layout and Shift or Caps Lock change nothing. A key with ⌘, Ctrl or Alt is never the
 * game's: the app's own shortcuts are all such combinations, and they keep working while the game
 * has the keyboard. Every other key is left alone, so only the game's keys are kept from the page
 * (`preventDefault`), which stops them scrolling New brood.
 */

/**
 * What a key does in the game. `halt` is Escape, which pauses but never resumes; `sound` is M,
 * which turns the sound off and on; `previous` and `next` are Q and E, which switch to the gun held
 * before or after the one in hand.
 */
export type Action =
    | "up"
    | "down"
    | "left"
    | "right"
    | "fire"
    | "pause"
    | "halt"
    | "confirm"
    | "sound"
    | "previous"
    | "next";

/** The actions held down while their key is, the rest pressed once. */
export type Held = "up" | "down" | "left" | "right" | "fire";

/** The keys held down, as the simulation reads them. */
export type Input = Record<Held, boolean>;

/** The parts of a keyboard event the game reads. */
export interface KeyLike {
    readonly code: string;
    readonly metaKey: boolean;
    readonly ctrlKey: boolean;
    readonly altKey: boolean;
}

const ACTIONS: Readonly<Record<string, Action>> = {
    ArrowUp: "up",
    KeyW: "up",
    ArrowDown: "down",
    KeyS: "down",
    ArrowLeft: "left",
    KeyA: "left",
    ArrowRight: "right",
    KeyD: "right",
    Space: "fire",
    KeyJ: "fire",
    KeyP: "pause",
    Escape: "halt",
    Enter: "confirm",
    NumpadEnter: "confirm",
    KeyM: "sound",
    KeyQ: "previous",
    KeyE: "next",
};

/** The actions held down while their key is: every other is pressed once. */
const HELD: Readonly<Record<Held, true>> = {
    up: true,
    down: true,
    left: true,
    right: true,
    fire: true,
};

/** The game's action for `key`, or null for a key the game leaves to the page. */
export function actionFor(key: KeyLike): Action | null {
    if (key.metaKey || key.ctrlKey || key.altKey) {
        return null;
    }
    return Object.hasOwn(ACTIONS, key.code) ? (ACTIONS[key.code] ?? null) : null;
}

/** Whether `action` is held rather than pressed once. */
export function isHeld(action: Action): action is Held {
    return Object.hasOwn(HELD, action);
}

/** Nothing held. */
export function noInput(): Input {
    return { up: false, down: false, left: false, right: false, fire: false };
}
