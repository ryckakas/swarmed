/**
 * Swarmed, the game: a small horizontal shooter shown on New brood, and its mascot intro.
 *
 * This folder is walled off from the rest of the app, by the user's wish and by
 * `boundary.test.ts`. Files in `ui/src/game/` import only each other, by relative paths that stay
 * in the folder: no package, no React, nothing of the app. Nothing outside reaches in but through
 * this file, and only by a dynamic `import()` or an `import type`, so the game is a lazy chunk
 * that loads when New brood first shows it and costs the rest of the app nothing. Keeping it so
 * means the game can be changed, or taken out, without touching anything else.
 *
 * Inside, the rules are pure and DOM-free (`world.ts` and what it uses), so Vitest plays them
 * through; drawing (`draw.ts`), the frame loop (`loop.ts`), listening to keys (`game.ts`) and
 * playing sound (`audio.ts`) are the thin layer that touches the page. Sounds are made in code
 * too (`synth.ts`, `sounds.ts`), so the game ships no assets.
 */

import { loadBest } from "./best";
import { createGame } from "./game";
import { loadRun } from "./run";
import { MASCOT as MASCOT_SIZE, SCREEN as SCREEN_SIZE } from "./tuning";
import { newWorld } from "./world";

export { playIntro } from "./intro";

/** A game drawn into a canvas the launcher hands it. */
export interface Game {
    /** Draws into `canvas` (320×180 backing store) and listens to its keys, focus, the
     *  document's visibility and the page going. Shows the paused screen, or the title before a
     *  first start. */
    attach(canvas: HTMLCanvasElement): void;
    /** Pauses, stops drawing and drops every listener. Safe to call when detached. */
    detach(): void;
    /** Pauses a running game; does nothing otherwise. Never resumes by itself. */
    pause(): void;
    /** Whether the sound is on: until the player mutes it, by M or `setSound`. */
    readonly sound: boolean;
    /**
     * Turns the sound on or off, as M does, keeping the choice on this machine. Turning it on
     * from a click is what lets a browser play it, as a key in the game does.
     */
    setSound(on: boolean): void;
    /** Calls `listener` whenever the sound is turned on or off, either way; returns a stop. */
    watchSound(listener: () => void): () => void;
    /**
     * Starts a new run, as R does: during a run, or on the victory screen, it pauses and asks first,
     * answered in the game (Enter starts it, Escape or P go back); on the title or game over it
     * starts at once. Hands the canvas the keyboard, so the answer goes to the game. Does nothing
     * when detached.
     */
    restart(): void;
}

let one: Game | null = null;

/**
 * The one game of this app run: it keeps its state when its canvas goes, paused, and across
 * restarts in `localStorage` (`run.ts`). It starts from the run kept there, paused, when there is
 * one, and at the title otherwise.
 */
export function theGame(): Game {
    one ??= createGame(loadRun() ?? newWorld(Math.floor(Math.random() * 2 ** 32), loadBest()));
    return one;
}

/** Logical sizes, for the launcher's CSS sizing. */
export const SCREEN: { width: 320; height: 180 } = { ...SCREEN_SIZE };
/** The mascot strip's logical size. */
export const MASCOT: { width: 160; height: 24 } = { ...MASCOT_SIZE };
