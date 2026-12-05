/**
 * The fixed-step frame loop: 60 updates a second however fast the screen draws.
 *
 * Each animation frame adds the time since the last to what was carried over and runs as many
 * whole steps as fit, then draws once. A frame runs eight steps at most, about an eighth of a
 * second, and drops the rest: after a long gap (the window was away, a slow frame) the game goes
 * on from where it was rather than jumping ahead. The loop runs only while started: an idle game
 * asks for no frames at all.
 */

import { LOOP } from "./tuning";

const MILLISECONDS = 1000;

/** What the loop calls: `update` once a step, `render` once a frame. */
export interface Frame {
    update(dt: number): void;
    render(): void;
}

/** How many steps a frame `elapsed` seconds long runs, and the time it carries to the next. */
export function stepsFor(carry: number, elapsed: number): { steps: number; carry: number } {
    let left = carry + Math.max(0, elapsed);
    let steps = 0;
    while (left >= LOOP.step && steps < LOOP.maxSteps) {
        left -= LOOP.step;
        steps += 1;
    }
    return { steps, carry: steps === LOOP.maxSteps ? 0 : left };
}

/** Starts calling `frame` on every animation frame; returns a stop. */
export function startLoop(frame: Frame): () => void {
    let stopped = false;
    let last: number | null = null;
    let carry = 0;
    let handle = 0;
    const tick = (now: number) => {
        if (stopped) {
            return;
        }
        const elapsed = last === null ? 0 : (now - last) / MILLISECONDS;
        last = now;
        const next = stepsFor(carry, elapsed);
        carry = next.carry;
        for (let index = 0; index < next.steps; index += 1) {
            frame.update(LOOP.step);
        }
        frame.render();
        if (!stopped) {
            handle = requestAnimationFrame(tick);
        }
    };
    handle = requestAnimationFrame(tick);
    return () => {
        stopped = true;
        cancelAnimationFrame(handle);
    };
}
