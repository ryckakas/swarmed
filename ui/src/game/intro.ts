/**
 * The mascot intro: the hero in the middle of the strip, three skitters running in from the right,
 * a bolt for each and a burst in the strip's right half.
 *
 * `introFrame(t)` is the whole timeline as a pure function of the time, so a test checks it ends
 * and that its last frame has nothing moving. Each bolt meets its skitter where their paths cross,
 * worked out from their speeds rather than tested pixel by pixel. Once it ends the strip stands
 * still: still means nothing runs, and no frame is asked for after the last. With reduced motion
 * the last frame is drawn at once.
 */

import { blit, drawBurst, drawFlame, drawMuzzle } from "./draw";
import { art } from "./sprites";
import { ANIMATION, BOLT, HERO, INTRO, MASCOT, SKITTER } from "./tuning";
import type { Burst, Place } from "./types";

const MILLISECONDS = 1000;

/** What the strip shows at one moment. */
export interface IntroFrame {
    hero: Place & { firing: boolean };
    skitters: (Place & { legs: boolean })[];
    bolts: Place[];
    bursts: Burst[];
    done: boolean;
}

/** Where the timeline starts: at its end when drawn still. */
export function introStart(still: boolean): number {
    return still ? INTRO.length : 0;
}

/** The muzzle a bolt leaves from. */
const MUZZLE = INTRO.heroX + HERO.muzzleX;

/** When skitter `index` is struck: where its path and its bolt's cross. */
export function strikeTime(index: number): number {
    const spawn = INTRO.spawns[index] ?? 0;
    const fire = spawn + INTRO.fireDelay;
    const gap = INTRO.enterX - MUZZLE - BOLT.width;
    return (
        (gap + INTRO.boltSpeed * fire + INTRO.skitterSpeed * spawn) /
        (INTRO.boltSpeed + INTRO.skitterSpeed)
    );
}

/** The strip at `t` seconds. */
export function introFrame(t: number): IntroFrame {
    const frame: IntroFrame = {
        hero: { x: INTRO.heroX, y: INTRO.heroY, firing: false },
        skitters: [],
        bolts: [],
        bursts: [],
        done: t >= INTRO.length,
    };
    for (const [index, spawn] of INTRO.spawns.entries()) {
        addSkitter(frame, t, spawn, index);
    }
    return frame;
}

function addSkitter(frame: IntroFrame, t: number, spawn: number, index: number): void {
    const fire = spawn + INTRO.fireDelay;
    const strike = strikeTime(index);
    const x = (at: number) => INTRO.enterX - INTRO.skitterSpeed * (at - spawn);
    if (t >= fire && t < fire + INTRO.muzzleFlash) {
        frame.hero.firing = true;
    }
    if (t >= spawn && t < strike) {
        const legs = Math.floor((t - spawn) * ANIMATION.legs) % 2 === 0;
        frame.skitters.push({ x: x(t), y: INTRO.skitterY, legs });
    }
    if (t >= fire && t < strike) {
        frame.bolts.push({
            x: MUZZLE + INTRO.boltSpeed * (t - fire),
            y: INTRO.heroY + HERO.muzzleY - BOLT.height / 2,
        });
    }
    if (t >= strike && t < strike + INTRO.burst) {
        frame.bursts.push({
            x: x(strike) + SKITTER.width / 2,
            y: INTRO.skitterY + SKITTER.height / 2,
            kind: "swarm",
            age: t - strike,
            life: INTRO.burst,
        });
    }
}

/** Draws `frame` into a clear strip. */
export function drawIntro(context: CanvasRenderingContext2D, frame: IntroFrame, t: number): void {
    const pictures = art();
    context.clearRect(0, 0, MASCOT.width, MASCOT.height);
    drawFlame(context, frame.hero.x, frame.hero.y, frame.done ? 0 : t);
    blit(context, pictures.plain.hero, frame.hero.x, frame.hero.y);
    if (frame.hero.firing) {
        drawMuzzle(context, frame.hero.x, frame.hero.y);
    }
    for (const skitter of frame.skitters) {
        blit(
            context,
            skitter.legs ? pictures.plain.skitterA : pictures.plain.skitterB,
            skitter.x,
            skitter.y,
        );
    }
    for (const bolt of frame.bolts) {
        blit(context, pictures.plain.bolt, bolt.x, bolt.y);
    }
    for (const burst of frame.bursts) {
        drawBurst(context, burst);
    }
}

/** Plays the intro into `canvas` and leaves its last frame still; returns a stop. */
export function playIntro(canvas: HTMLCanvasElement, options: { still: boolean }): () => void {
    if (canvas.width !== MASCOT.width || canvas.height !== MASCOT.height) {
        canvas.width = MASCOT.width;
        canvas.height = MASCOT.height;
    }
    const context = canvas.getContext("2d");
    if (!context) {
        return () => undefined;
    }
    context.imageSmoothingEnabled = false;
    const show = (t: number) => drawIntro(context, introFrame(t), t);
    const start = introStart(options.still);
    show(start);
    if (start >= INTRO.length) {
        return () => undefined;
    }
    // A stopped run draws nothing more, even from a frame already under way, so a second run on
    // the same canvas (React's StrictMode starts every effect twice) starts on a clean strip.
    let stopped = false;
    let began: number | null = null;
    let handle = 0;
    const tick = (now: number) => {
        if (stopped) {
            return;
        }
        began ??= now;
        const t = Math.min(INTRO.length, (now - began) / MILLISECONDS);
        show(t);
        if (t < INTRO.length) {
            handle = requestAnimationFrame(tick);
        }
    };
    handle = requestAnimationFrame(tick);
    return () => {
        stopped = true;
        cancelAnimationFrame(handle);
    };
}
