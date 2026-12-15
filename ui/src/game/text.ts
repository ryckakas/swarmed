/**
 * Every word the game's screens write, in one place, so a test can hold them to the font.
 *
 * Numbers are written with digits and `/`; everything else is here. A gun is named in the HUD by
 * its kind, so `TEXT[weapon]` names the gun held, but a gun with modes by its mode, so
 * `TEXT[mode]` names the disk launcher as the hero has it, and it has no name of its own.
 */

import { HUD } from "./tuning";

/** The screens' words. */
export const TEXT = {
    title: "SWARMED",
    tagline: "THE SWARM IS COMING",
    start: "ENTER TO START",
    move: "ARROWS OR WASD: MOVE",
    fire: "SPACE OR J: FIRE",
    secondary: "K OR X: SUPER",
    shield: "L OR C: SHIELD",
    medkit: "H OR Z: MEDKIT",
    switch: "Q OR E: SWITCH GUN",
    mode: "F: GUN MODE",
    pause: "P: PAUSE",
    restart: "R: RESTART",
    soundOn: "M: SOUND ON",
    soundOff: "M: SOUND OFF",
    paused: "PAUSED",
    resume: "P, ENTER, SPACE OR CLICK TO GO ON",
    restartAsk: "RESTART?",
    sure: "ARE YOU SURE? THIS RUN WILL BE LOST",
    answer: "ENTER: RESTART  ESC: GO BACK",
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
    bounce: "BOUNCE DISK",
    pierce: "PIERCE DISK",
} as const;

/**
 * How many of something the HUD says the hero has: the stacks of rapid fire, X1 to X5, and the
 * medkits and spare shields kept, X1 to X3.
 */
export function stacksText(stacks: number): string {
    return `${TEXT.stacks}${Math.max(0, Math.floor(stacks))}`;
}

/** The characters numbers are written with. */
export const NUMBER_CHARACTERS = "0123456789/ ";

/** `value` as the HUD writes it: six digits, zero-padded. */
export function scoreText(value: number): string {
    return String(Math.max(0, Math.floor(value))).padStart(HUD.digits, "0");
}
