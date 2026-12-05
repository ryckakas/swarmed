/**
 * The best score, kept on this machine in `localStorage` under `swarmed.game.best`.
 *
 * A score is the user's own, not something to sync, so it stays in the browser's storage as other
 * machine-local flags of the window do. Storage may be missing or refuse (a private window, a
 * full disk): every access is in a try, and the game plays on from 0 without it.
 */

const KEY = "swarmed.game.best";

/** The best score kept, or 0 when there is none or it cannot be read. */
export function loadBest(): number {
    try {
        const value = Number(globalThis.localStorage.getItem(KEY));
        return Number.isFinite(value) && value > 0 ? Math.floor(value) : 0;
    } catch {
        return 0;
    }
}

/**
 * Keeps `score` as the best, unless a higher one is kept already: another window may have beaten
 * this one's best since it last read it. A refusal is let go: the score is only lost.
 */
export function saveBest(score: number): void {
    try {
        const best = Math.max(loadBest(), Math.floor(score));
        globalThis.localStorage.setItem(KEY, String(best));
    } catch {
        // No storage: the best lives on only in this run.
    }
}
