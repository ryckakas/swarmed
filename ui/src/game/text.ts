/**
 * Every word the game's screens write, in one place, so a test can hold them to the font.
 *
 * Numbers are written with digits and `/`; everything else is here. The guns' names are keyed by
 * their kind, so `TEXT[weapon]` names the gun held.
 */

import { HUD } from "./tuning";

/** The screens' words. */
export const TEXT = {
    title: "SWARMED",
    tagline: "THE SWARM IS COMING",
    start: "ENTER TO START",
    move: "ARROWS OR WASD: MOVE",
    fire: "SPACE OR J: FIRE",
    switch: "Q OR E: SWITCH GUN",
    pause: "P: PAUSE",
    soundOn: "M: SOUND ON",
    soundOff: "M: SOUND OFF",
    paused: "PAUSED",
    resume: "P, ENTER, SPACE OR CLICK TO GO ON",
    sector: "SECTOR",
    wave: "WAVE",
    boss: "BROOD MOTHER",
    over: "YOU'VE GOT SWARMED",
    again: "ENTER TO TRY AGAIN",
    victory: "THE BROOD IS BROKEN!",
    carryOn: "ENTER TO FIGHT ON",
    score: "SCORE",
    best: "BEST",
    newBest: "NEW BEST!",
    stacks: "X",
    blaster: "BLASTER",
    slugGun: "SLUG GUN",
    pulseLaser: "PULSE LASER",
    flakCannon: "FLAK CANNON",
    rippleGun: "RIPPLE GUN",
    arcCaster: "ARC CASTER",
} as const;

/** How many stacks of rapid fire the HUD says the hero has: X1 to X5. */
export function stacksText(stacks: number): string {
    return `${TEXT.stacks}${Math.max(0, Math.floor(stacks))}`;
}

/** The characters numbers are written with. */
export const NUMBER_CHARACTERS = "0123456789/ ";

/** `value` as the HUD writes it: six digits, zero-padded. */
export function scoreText(value: number): string {
    return String(Math.max(0, Math.floor(value))).padStart(HUD.digits, "0");
}
