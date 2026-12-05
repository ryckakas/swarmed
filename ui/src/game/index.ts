/**
 * Swarmed, the game: a small horizontal shooter shown on New brood, and its mascot intro.
 *
 * This folder is walled off from the rest of the app, by the user's wish and by
 * `boundary.test.ts`. Files in `ui/src/game/` import only each other, by relative paths that stay
 * in the folder: no package, no React, nothing of the app. Nothing outside reaches in but through
 * this file, and only by a dynamic `import()` or an `import type`, so the game is a lazy chunk
 * that loads when New brood first shows it and costs the rest of the app nothing. Keeping it so
 * means the game can be changed, or taken out, without touching anything else.
 */

/** The one game of this app run: it keeps its state when its canvas goes, paused. */
export function theGame(): Game {
    return stub;
}

/** A game drawn into a canvas the launcher hands it. */
export interface Game {
    /** Draws into `canvas` (320×180 backing store) and listens to its keys, focus and the
     *  document's visibility. Shows the paused screen, or the title before a first start. */
    attach(canvas: HTMLCanvasElement): void;
    /** Pauses, stops drawing and drops every listener. Safe to call when detached. */
    detach(): void;
    /** Pauses a running game; does nothing otherwise. Never resumes by itself. */
    pause(): void;
}

const stub: Game = {
    attach: () => undefined,
    detach: () => undefined,
    pause: () => undefined,
};

/** Plays the mascot intro into `canvas` (160×24 backing store) and leaves the last frame still;
 *  `still` draws the last frame at once (reduced motion). Returns a stop that cancels it. */
export function playIntro(_canvas: HTMLCanvasElement, _options: { still: boolean }): () => void {
    return () => undefined;
}

/** Logical sizes, for the launcher's CSS sizing. */
export const SCREEN: { width: 320; height: 180 } = { width: 320, height: 180 };
/** The mascot strip's logical size. */
export const MASCOT: { width: 160; height: 24 } = { width: 160, height: 24 };
