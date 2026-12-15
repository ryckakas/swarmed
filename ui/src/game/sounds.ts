/**
 * Every sound of the game, as voices for the synthesizer (`synth.ts`): the sound design, as
 * `sprites.ts` is the art.
 *
 * They are made in the manner of an old sound chip, square and triangle tones, saws and noise,
 * pitched to the game's own side of things. The hero's are bright and short, each gun its own: a
 * high square that drops for the blaster, a deep thump for the slug gun, a short rising zap for the
 * pulse laser, a hollow pop as the flak cannon lobs a shell and a crackle as it bursts, a warble
 * for the ripple gun, a noisy crackle for the arc caster, a whirr as the disk launcher lets a disk
 * fly and a short metallic ping each time a disk ricochets on; two quick clicks for a switch, and
 * a hiss for a rocket. The swarm's are lower and wetter, its kills a pop, a splat of acid or a
 * crunch by size. The Brood Mother growls on saws with a slow wobble, and everything of the run
 * (a power-up, a new sector, the end) is a short tune in C.
 *
 * Each cue says how it plays as well as how it sounds: `gap` is the least time between two of it,
 * so a cloud of mites dying at once, the beam striking each step, or a disk's long chain of
 * ricochets, sounds as one rather than a roar of copies, and `vary` how far each playing may shift
 * in pitch, either way, so a sound heard over and over does not drone. Tunes do not vary: they
 * would play out of key.
 *
 * The beam is not a cue but a hum (`HUM`), looped for as long as it burns. Its waves are pitched
 * to come round whole within the loop, so it repeats with no seam.
 */

import type { Sound, Voice, Wave } from "./synth";
import type { Cue } from "./types";

/** How a cue plays: its sound, the least time between two of it, and its pitch's spread. */
export interface Played {
    readonly sound: Sound;
    readonly gap: number;
    readonly vary: number;
}

/** A tone a tune is played on: every note of it the same wave, as loud. */
interface Tone {
    readonly wave: Wave;
    readonly volume: number;
    readonly duty?: number;
}

/** A note of a tune: its MIDI number (60 is middle C) and how many beats it lasts. */
type Note = readonly [note: number, beats: number];

/** The pitch of MIDI note `note`: 69 is the A above middle C, at 440 Hz. */
export function midi(note: number): number {
    return 440 * 2 ** ((note - 69) / 12);
}

/** `notes` one after another on `tone`, `beat` seconds a beat, each a voice of its own. */
function tune(tone: Tone, beat: number, notes: readonly Note[], start = 0): Voice[] {
    let at = start;
    return notes.map(([note, beats]) => {
        const length = beats * beat;
        const voice: Voice = {
            ...tone,
            from: midi(note),
            start: at,
            hold: length * 0.55,
            decay: length * 0.6,
        };
        at += length;
        return voice;
    });
}

/** A major arpeggio's steps: root, third, fifth and octave. */
const ARPEGGIO = [0, 4, 7, 12] as const;

/** A sound effect: played whenever asked, at most every `gap`, shifting by up to `vary`. */
function effect(gap: number, vary: number, ...sound: Voice[]): Played {
    return { sound, gap, vary };
}

/** A tune or a signal: played as asked, never shifted. */
function signal(...sound: Voice[]): Played {
    return { sound, gap: 0, vary: 0 };
}

/** The hero's guns, besides the blaster, and switching between them. */
const GUNS = {
    slug: effect(
        0.1,
        0.04,
        { wave: "sine", from: 150, to: 48, decay: 0.2, volume: 0.32 },
        { wave: "square", duty: 0.3, from: 220, to: 70, decay: 0.1, volume: 0.09, lowpass: 1800 },
        { wave: "noise", from: 1400, to: 200, decay: 0.09, volume: 0.16, lowpass: 1600 },
    ),
    pulse: effect(
        0.05,
        0.03,
        { wave: "square", duty: 0.125, from: 620, to: 2400, decay: 0.07, volume: 0.09 },
        { wave: "sine", from: 1250, to: 3100, decay: 0.05, volume: 0.06 },
    ),
    lob: effect(
        0.08,
        0.05,
        { wave: "sine", from: 440, to: 170, decay: 0.09, volume: 0.22 },
        { wave: "triangle", from: 210, to: 120, decay: 0.07, volume: 0.12 },
        { wave: "noise", from: 2000, decay: 0.02, volume: 0.05, lowpass: 3000 },
    ),
    flak: effect(
        0.06,
        0.06,
        { wave: "noise", from: 6000, to: 700, decay: 0.16, volume: 0.22, lowpass: 7000 },
        { wave: "noise", from: 1200, to: 300, decay: 0.1, volume: 0.16, lowpass: 2000 },
        { wave: "square", from: 900, to: 260, decay: 0.05, volume: 0.05 },
    ),
    ripple: effect(
        0.05,
        0.04,
        {
            wave: "triangle",
            from: 720,
            to: 980,
            decay: 0.09,
            volume: 0.12,
            vibrato: { rate: 32, depth: 0.14 },
        },
        { wave: "sine", from: 1450, to: 1050, decay: 0.06, volume: 0.05 },
    ),
    zap: effect(
        0.06,
        0.05,
        { wave: "noise", from: 9000, to: 2800, decay: 0.1, volume: 0.16, lowpass: 9000 },
        {
            wave: "square",
            duty: 0.2,
            from: 1800,
            to: 620,
            decay: 0.08,
            volume: 0.07,
            vibrato: { rate: 45, depth: 0.2 },
        },
    ),
    disk: effect(
        0.1,
        0.04,
        {
            wave: "saw",
            from: 160,
            to: 520,
            decay: 0.18,
            volume: 0.12,
            vibrato: { rate: 38, depth: 0.12 },
            lowpass: 2400,
        },
        { wave: "square", duty: 0.25, from: 330, to: 880, decay: 0.12, volume: 0.05 },
        { wave: "noise", from: 3200, to: 1400, decay: 0.1, volume: 0.06, lowpass: 4200 },
    ),
    ricochet: effect(
        0.07,
        0.06,
        { wave: "triangle", from: 2700, to: 2450, decay: 0.08, volume: 0.13 },
        { wave: "square", from: 4050, decay: 0.045, volume: 0.035, lowpass: 7000 },
        { wave: "noise", from: 11_000, decay: 0.01, volume: 0.04 },
    ),
    switch: effect(
        0.05,
        0,
        { wave: "square", from: 2400, hold: 0.006, decay: 0.012, volume: 0.1 },
        { wave: "square", from: 3000, start: 0.045, hold: 0.006, decay: 0.014, volume: 0.1 },
    ),
} as const satisfies Partial<Record<Cue, Played>>;

/** The hero's weapons: the blaster, and the super weapons. */
const WEAPONS = {
    fire: effect(
        0.05,
        0.04,
        { wave: "square", duty: 0.25, from: 1500, to: 480, decay: 0.075, volume: 0.11 },
        { wave: "noise", from: 9000, decay: 0.02, volume: 0.035 },
    ),
    rocket: effect(
        0.08,
        0.05,
        {
            wave: "noise",
            from: 2400,
            to: 500,
            attack: 0.02,
            decay: 0.3,
            volume: 0.24,
            lowpass: 3000,
        },
        { wave: "square", from: 300, to: 900, decay: 0.14, volume: 0.07 },
    ),
    blast: effect(
        0.06,
        0.06,
        { wave: "noise", from: 1100, to: 70, decay: 0.5, volume: 0.3, lowpass: 2000 },
        { wave: "sine", from: 120, to: 38, decay: 0.32, volume: 0.28 },
    ),
} as const satisfies Partial<Record<Cue, Played>>;

/** The swarm struck, killed, and what it does. */
const SWARM = {
    hit: effect(
        0.06,
        0.05,
        { wave: "triangle", from: 2000, to: 1300, decay: 0.035, volume: 0.13 },
        { wave: "noise", from: 10_000, decay: 0.012, volume: 0.05 },
    ),
    pop: effect(
        0.035,
        0.08,
        { wave: "noise", from: 5000, to: 900, decay: 0.1, volume: 0.22, lowpass: 6000 },
        { wave: "square", from: 760, to: 130, decay: 0.09, volume: 0.11 },
    ),
    splat: effect(
        0.05,
        0.06,
        { wave: "noise", from: 1800, to: 260, decay: 0.22, volume: 0.26, lowpass: 2400 },
        { wave: "sine", from: 340, to: 90, decay: 0.16, volume: 0.24 },
        { wave: "triangle", from: 700, to: 1500, start: 0.02, decay: 0.06, volume: 0.07 },
    ),
    crunch: effect(
        0.06,
        0.05,
        { wave: "noise", from: 1400, to: 140, decay: 0.32, volume: 0.32, lowpass: 2600 },
        { wave: "square", duty: 0.3, from: 240, to: 55, decay: 0.26, volume: 0.13 },
        { wave: "sine", from: 95, to: 42, decay: 0.24, volume: 0.28 },
    ),
    spit: effect(
        0.08,
        0.07,
        { wave: "sine", from: 260, to: 760, attack: 0.004, decay: 0.08, volume: 0.13 },
        { wave: "noise", from: 3500, decay: 0.03, volume: 0.04, lowpass: 5000 },
    ),
    tell: effect(
        0.15,
        0,
        { wave: "square", from: 1320, hold: 0.035, decay: 0.03, volume: 0.08 },
        { wave: "square", from: 1320, start: 0.09, hold: 0.035, decay: 0.04, volume: 0.08 },
    ),
    hatch: effect(
        0.12,
        0.05,
        { wave: "sine", from: 210, to: 480, decay: 0.07, volume: 0.13 },
        { wave: "sine", from: 260, to: 560, start: 0.07, decay: 0.08, volume: 0.11 },
    ),
} as const satisfies Partial<Record<Cue, Played>>;

/** The Brood Mother. */
const BOSS = {
    roar: signal(
        {
            wave: "saw",
            from: 74,
            to: 52,
            attack: 0.15,
            hold: 0.5,
            decay: 0.9,
            volume: 0.3,
            vibrato: { rate: 6, depth: 0.05 },
            lowpass: 900,
        },
        {
            wave: "square",
            duty: 0.3,
            from: 148,
            to: 98,
            attack: 0.2,
            hold: 0.4,
            decay: 0.8,
            volume: 0.1,
            vibrato: { rate: 5.3, depth: 0.06 },
            lowpass: 1300,
        },
        {
            wave: "noise",
            from: 380,
            to: 200,
            attack: 0.3,
            hold: 0.2,
            decay: 1,
            volume: 0.16,
            lowpass: 700,
        },
    ),
    thud: effect(
        0.1,
        0.05,
        { wave: "square", from: 190, to: 95, decay: 0.06, volume: 0.14, lowpass: 2000 },
        { wave: "noise", from: 2600, decay: 0.03, volume: 0.07 },
    ),
    windup: effect(
        0.3,
        0,
        {
            wave: "saw",
            from: 60,
            to: 260,
            attack: 0.05,
            hold: 0.35,
            decay: 0.25,
            volume: 0.22,
            vibrato: { rate: 14, depth: 0.07 },
            lowpass: 1600,
        },
        {
            wave: "noise",
            from: 400,
            to: 1800,
            attack: 0.4,
            decay: 0.25,
            volume: 0.12,
            lowpass: 2600,
        },
    ),
    fall: signal(
        { wave: "noise", from: 800, to: 40, hold: 0.1, decay: 1.6, volume: 0.45, lowpass: 1600 },
        { wave: "sine", from: 95, to: 26, decay: 1.1, volume: 0.42 },
        { wave: "square", from: 420, to: 40, decay: 0.9, volume: 0.1, lowpass: 1400 },
        {
            wave: "noise",
            from: 1500,
            to: 120,
            start: 0.28,
            decay: 0.7,
            volume: 0.32,
            lowpass: 2400,
        },
    ),
} as const satisfies Partial<Record<Cue, Played>>;

/** The hero hurt, and the barrier struck and broken. */
const HERO = {
    hurt: effect(
        0.1,
        0,
        {
            wave: "square",
            from: 560,
            to: 85,
            decay: 0.3,
            volume: 0.24,
            vibrato: { rate: 32, depth: 0.16 },
        },
        { wave: "noise", from: 2800, to: 400, decay: 0.22, volume: 0.2 },
    ),
    clang: effect(
        0.1,
        0.03,
        { wave: "triangle", from: 840, to: 800, decay: 0.32, volume: 0.16 },
        { wave: "square", from: 1680, decay: 0.24, volume: 0.06, lowpass: 5000 },
        { wave: "square", from: 2380, decay: 0.16, volume: 0.05, lowpass: 5000 },
        { wave: "noise", from: 9000, decay: 0.025, volume: 0.08 },
    ),
    shatter: signal(
        { wave: "noise", from: 7000, to: 1500, decay: 0.45, volume: 0.22, lowpass: 7000 },
        { wave: "triangle", from: 840, to: 380, decay: 0.38, volume: 0.15 },
        { wave: "square", from: midi(103), decay: 0.12, volume: 0.05 },
        { wave: "square", from: midi(100), start: 0.05, decay: 0.12, volume: 0.05 },
        { wave: "square", from: midi(96), start: 0.1, decay: 0.14, volume: 0.05 },
    ),
} as const satisfies Partial<Record<Cue, Played>>;

/**
 * Power-ups: one appearing, one taken or a medkit used, and a super weapon or a gun taken or a
 * spare shield raised.
 */
const POWER_UPS = {
    drop: effect(
        0.1,
        0,
        { wave: "sine", from: midi(91), decay: 0.09, volume: 0.1 },
        { wave: "sine", from: midi(96), start: 0.06, decay: 0.14, volume: 0.1 },
    ),
    pickup: signal(
        {
            wave: "square",
            from: midi(72),
            notes: ARPEGGIO,
            step: 0.045,
            hold: 0.15,
            decay: 0.08,
            volume: 0.12,
        },
        {
            wave: "triangle",
            from: midi(60),
            notes: ARPEGGIO,
            step: 0.045,
            hold: 0.15,
            decay: 0.08,
            volume: 0.1,
        },
    ),
    power: signal(
        {
            wave: "square",
            duty: 0.25,
            from: midi(67),
            notes: [...ARPEGGIO, 16, 19, 24],
            step: 0.04,
            hold: 0.28,
            decay: 0.14,
            volume: 0.11,
        },
        {
            wave: "triangle",
            from: midi(55),
            notes: [...ARPEGGIO, 16, 19, 24],
            step: 0.04,
            hold: 0.28,
            decay: 0.14,
            volume: 0.1,
        },
        {
            wave: "sine",
            from: midi(91),
            to: midi(103),
            start: 0.22,
            decay: 0.2,
            volume: 0.05,
            vibrato: { rate: 18, depth: 0.03 },
        },
    ),
} as const satisfies Partial<Record<Cue, Played>>;

/** The beat of the run's tunes, in seconds. */
const BEAT = 0.08;

/** The run: a sector's banner, its end either way, and pausing. */
const RUN = {
    sector: signal(
        ...tune({ wave: "square", volume: 0.12 }, BEAT, [
            [67, 1],
            [72, 1],
            [76, 1],
            [79, 4],
        ]),
        { wave: "triangle", from: midi(48), start: BEAT * 3, hold: 0.15, decay: 0.2, volume: 0.16 },
    ),
    over: signal(
        ...tune({ wave: "square", volume: 0.12 }, BEAT * 1.25, [
            [67, 2],
            [66, 2],
            [65, 2],
            [64, 6],
        ]),
        ...tune({ wave: "triangle", volume: 0.14 }, BEAT * 1.25, [
            [55, 2],
            [54, 2],
            [53, 2],
            [52, 6],
        ]),
    ),
    victory: signal(
        ...tune({ wave: "square", volume: 0.11 }, BEAT, [
            [72, 1],
            [76, 1],
            [79, 1],
            [84, 2],
            [79, 1],
            [84, 4],
        ]),
        ...tune({ wave: "triangle", volume: 0.09 }, BEAT, [
            [64, 1],
            [67, 1],
            [72, 1],
            [76, 2],
            [72, 1],
            [76, 4],
        ]),
        ...tune({ wave: "triangle", volume: 0.14 }, BEAT, [
            [48, 3],
            [55, 3],
            [48, 4],
        ]),
    ),
    pause: signal({
        wave: "square",
        from: midi(81),
        notes: [0, -5],
        step: 0.06,
        hold: 0.09,
        decay: 0.05,
        volume: 0.09,
    }),
    resume: signal({
        wave: "square",
        from: midi(81),
        notes: [-5, 0],
        step: 0.06,
        hold: 0.09,
        decay: 0.05,
        volume: 0.09,
    }),
} as const satisfies Partial<Record<Cue, Played>>;

/** How every cue plays. */
export const SOUNDS: Readonly<Record<Cue, Played>> = {
    ...WEAPONS,
    ...GUNS,
    ...SWARM,
    ...BOSS,
    ...HERO,
    ...POWER_UPS,
    ...RUN,
};

/** The loop the hum plays, in seconds: every wave of it comes round a whole number of times. */
export const HUM_LOOP = 0.25;

/**
 * The beam's hum, looped while it burns: two saws a beat apart, throbbing four times a second, a
 * thin square over them and a sizzle of noise.
 */
export const HUM: Sound = [
    { wave: "saw", from: 112, attack: 0, hold: HUM_LOOP, decay: 0, volume: 0.09 },
    { wave: "saw", from: 116, attack: 0, hold: HUM_LOOP, decay: 0, volume: 0.09 },
    {
        wave: "square",
        duty: 0.25,
        from: 448,
        attack: 0,
        hold: HUM_LOOP,
        decay: 0,
        volume: 0.05,
        vibrato: { rate: 8, depth: 0.02 },
    },
    { wave: "noise", from: 7000, attack: 0, hold: HUM_LOOP, decay: 0, volume: 0.03 },
];
