/**
 * Keys to the game's actions, and the keys held.
 *
 * Keys are read by `code`, the key's place on the keyboard, so WASD sits under the left hand on
 * every layout and Shift or Caps Lock change nothing. A key with ⌘, Ctrl or Alt is never the
 * game's: the app's own shortcuts are all such combinations, and they keep working while the game
 * has the keyboard. Every other key is left alone, so only the game's keys are kept from the page
 * (`preventDefault`), which stops them scrolling New brood.
 *
 * The one key that moves between layouts is Z: on a German (QWERTZ) keyboard the key labelled Z
 * sends `KeyY`, so the medkit takes `KeyY` as well as `KeyZ`, and "H or Z" heals on either.
 */

/**
 * What a key does in the game. `secondary` is K or X, held, which fires the super weapon kept;
 * `shield` is L or C, which raises a spare shield; `medkit` is H or Z, which uses a medkit. `halt`
 * is Escape, which pauses but never resumes; `sound` is M, which turns the sound off and on;
 * `previous` and `next` are Q and E, which switch to the gun held before or after the one in hand;
 * `mode` is F, which switches the held gun's mode, for a gun that has more than one; `restart` is
 * R, which starts a new run, asking first while there is one to lose.
 */
export type Action =
    | "up"
    | "down"
    | "left"
    | "right"
    | "fire"
    | "secondary"
    | "shield"
    | "medkit"
    | "pause"
    | "halt"
    | "confirm"
    | "sound"
    | "previous"
    | "next"
    | "mode"
    | "restart";

/** The actions held down while their key is, the rest pressed once. */
export type Held = "up" | "down" | "left" | "right" | "fire" | "secondary";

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
    KeyK: "secondary",
    KeyX: "secondary",
    KeyL: "shield",
    KeyC: "shield",
    KeyH: "medkit",
    KeyZ: "medkit",
    KeyY: "medkit",
    KeyP: "pause",
    Escape: "halt",
    Enter: "confirm",
    NumpadEnter: "confirm",
    KeyM: "sound",
    KeyQ: "previous",
    KeyE: "next",
    KeyF: "mode",
    KeyR: "restart",
};

/** The actions held down while their key is: every other is pressed once. */
const HELD: Readonly<Record<Held, true>> = {
    up: true,
    down: true,
    left: true,
    right: true,
    fire: true,
    secondary: true,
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
    return { up: false, down: false, left: false, right: false, fire: false, secondary: false };
}
