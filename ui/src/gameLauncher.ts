import type { Style } from "./api/types";
import { isSwarm } from "./appearance";
import { focusIsFree } from "./focus";
import type { MASCOT, SCREEN } from "./game";
import type { KeyHint } from "./hotkeys";

// What New brood decides about the game it offers (`GameLauncher.tsx`). The game itself is in
// `game/`, reached only lazily: its sizes are repeated here, typed by its own constants, so the
// launcher can reserve their room before the game arrives and a change there fails here.

/** The game's screen, in its own pixels. */
export const SCREEN_SIZE: typeof SCREEN = { width: 320, height: 180 };

/** The mascot strip, in its own pixels; it is drawn at twice that. */
export const MASCOT_SIZE: typeof MASCOT = { width: 160, height: 24 };

/** The largest step the game is drawn at: beyond it, it would crowd out the box. */
const LARGEST = 3;

/** The share of the window's height the game may take, so the box stays in sight under it. */
const HEIGHT_SHARE = 0.5;

/**
 * How many screen pixels each of the game's pixels takes: a whole number, so its pixels stay
 * square and sharp, as large as fits `width` and half the window's height, from 1 to 3.
 */
export function gameScale(width: number, windowHeight: number): number {
    const across = Math.floor(width / SCREEN_SIZE.width);
    const down = Math.floor((HEIGHT_SHARE * windowHeight) / SCREEN_SIZE.height);
    return Math.max(1, Math.min(LARGEST, across, down));
}

/** Whether New brood offers the game: only with the swarm's words, never with plain ones. */
export function mascotShown(style: Style | undefined): boolean {
    return isSwarm(style);
}

/**
 * Whether the game, attached once the user unfolded it, takes the keyboard: only while the
 * keyboard is still where the unfolding left it, on the mascot (`mascot`) or nowhere. Its code
 * can arrive after the click, and whatever the user moved on to by then, the box most likely,
 * keeps the keys typed into it.
 */
export function takesKeyboard(active: unknown, mascot: unknown, body: unknown): boolean {
    return active === mascot || focusIsFree(active, body);
}

/** The keys the game's panel lists over it, in the order the game's title lists them. */
export const GAME_KEYS: KeyHint[] = [
    { keys: ["←↑↓→", "WASD"], does: "move" },
    { keys: ["Space", "J"], does: "fire" },
    { keys: ["K", "X"], does: "super" },
    { keys: ["L", "C"], does: "shield" },
    { keys: ["H", "Z"], does: "medkit" },
    { keys: ["Q", "E"], does: "switch gun" },
    { keys: ["F"], does: "gun mode" },
    { keys: ["P"], does: "pause" },
    { keys: ["R"], does: "restart" },
    { keys: ["M"], does: "sound" },
];
