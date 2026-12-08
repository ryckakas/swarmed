/**
 * The game's synthesizer: every sound is made here from numbers, as the art is drawn from rows of
 * pixels in `sprites.ts`, so the game ships no sound files.
 *
 * A sound is a few voices played together. A voice is one plain wave (square, triangle, saw, sine
 * or noise) whose pitch slides evenly, in octaves, from `from` to `to` over its length, steps
 * through `notes` (semitones, `step` seconds each) and wobbles by its `vibrato`, while its
 * loudness rises over `attack`, holds for `hold` and falls away over `decay`, softened by a
 * low-pass filter when it has one. Noise is a random level held for one cycle of its pitch, so a
 * low pitch rumbles and a high one hisses, as an old sound chip's did.
 *
 * Rendering is plain arithmetic into an array, with no DOM and no `Math.random`: noise is drawn
 * from the game's seeded generator, so a sound renders the same samples every time and the tests
 * hold them. A sound is kept within full scale: one whose voices add up past it is scaled down
 * whole. Web Audio only plays what this renders (`audio.ts`).
 */

import { type Rng, random, seeded } from "./rng";

/** A voice's waveform. */
export type Wave = "square" | "triangle" | "saw" | "sine" | "noise";

/** A wobble of a voice's pitch: `rate` times a second, by `depth` of the pitch either way. */
export interface Vibrato {
    readonly rate: number;
    readonly depth: number;
}

/** One voice of a sound. Times are in seconds from the sound's start, pitches in Hz. */
export interface Voice {
    readonly wave: Wave;
    /** The pitch at the start; for noise, how often its level changes. */
    readonly from: number;
    /** The pitch at the end; `from` when left out. */
    readonly to?: number;
    /** When the voice starts; 0 when left out. */
    readonly start?: number;
    /** The rise to full loudness; a few milliseconds when left out, so nothing clicks. */
    readonly attack?: number;
    /** How long full loudness holds after the rise. */
    readonly hold?: number;
    /** The fall to silence after the hold. */
    readonly decay: number;
    /** Full loudness, as a share of full scale. */
    readonly volume: number;
    /** The square's share of each cycle spent high; a half when left out. */
    readonly duty?: number;
    readonly vibrato?: Vibrato;
    /** Semitones above the pitch, one after another, each `step` seconds; the last stays. */
    readonly notes?: readonly number[];
    readonly step?: number;
    /** A low-pass filter's cutoff, in Hz. */
    readonly lowpass?: number;
}

/** A sound: its voices, played together. */
export type Sound = readonly Voice[];

/** The rise a voice has when it names none, short enough to be heard as none. */
const CLICK = 0.003;

/** The seed of the first voice's noise; each voice after takes the next. */
const NOISE_SEED = 0x5eed;

/** How far past a whole sample a length may reach and still be read as that sample. */
const FUZZ = 1e-6;

/** A voice's length, from its start: its rise, hold and fall. */
export function voiceLength(voice: Voice): number {
    return (voice.attack ?? CLICK) + (voice.hold ?? 0) + voice.decay;
}

/** A sound's length: until its last voice has fallen silent. */
export function lengthOf(sound: Sound): number {
    return Math.max(0, ...sound.map((voice) => (voice.start ?? 0) + voiceLength(voice)));
}

/** `sound` as mono samples at `rate` a second, within full scale. */
export function render(sound: Sound, rate: number): Float32Array {
    const samples = new Float32Array(samplesIn(lengthOf(sound), rate));
    for (const [index, voice] of sound.entries()) {
        addVoice(samples, voice, rate, seeded(NOISE_SEED + index));
    }
    return withinScale(samples);
}

/**
 * The samples `seconds` take at `rate`, a part counting as one; adding up times in seconds can
 * fall a hair past a whole sample, which does not.
 */
function samplesIn(seconds: number, rate: number): number {
    return Math.ceil(seconds * rate - FUZZ);
}

/** How loud `voice` is `time` seconds after it starts, from 0 to 1. */
export function envelope(voice: Voice, time: number): number {
    const attack = voice.attack ?? CLICK;
    if (time < attack) {
        return time / attack;
    }
    const falling = time - attack - (voice.hold ?? 0);
    if (falling <= 0) {
        return 1;
    }
    const left = 1 - falling / voice.decay;
    return left > 0 ? left * left : 0;
}

function addVoice(samples: Float32Array, voice: Voice, rate: number, rng: Rng): void {
    const offset = Math.round((voice.start ?? 0) * rate);
    const length = samplesIn(voiceLength(voice), rate);
    const oscillator = new Oscillator(voice, rate, length, rng);
    const count = Math.min(length, samples.length - offset);
    for (let index = 0; index < count; index += 1) {
        const time = index / rate;
        const value = oscillator.next(time) * envelope(voice, time) * voice.volume;
        samples[offset + index] = (samples[offset + index] ?? 0) + value;
    }
}

/** A voice's wave, sample by sample: its phase, its slide, its noise level and its filter. */
class Oscillator {
    private readonly voice: Voice;
    private readonly rate: number;
    private readonly rng: Rng;
    /** How far through its cycle the wave is, from 0 to 1. */
    private phase = 0;
    /** The pitch the slide has reached. */
    private slide: number;
    /** What the slide is multiplied by each sample. */
    private readonly glide: number;
    /** The noise's level, held for a cycle. */
    private level: number;
    /** The filter's output, and how far it moves toward its input each sample (1 for none). */
    private filtered = 0;
    private readonly smoothing: number;

    constructor(voice: Voice, rate: number, length: number, rng: Rng) {
        this.voice = voice;
        this.rate = rate;
        this.rng = rng;
        this.slide = voice.from;
        this.glide = length > 1 ? ((voice.to ?? voice.from) / voice.from) ** (1 / (length - 1)) : 1;
        this.level = random(rng) * 2 - 1;
        this.smoothing =
            voice.lowpass === undefined ? 1 : 1 - Math.exp((-2 * Math.PI * voice.lowpass) / rate);
    }

    /** The wave's next sample, `time` seconds into the voice. */
    next(time: number): number {
        const raw = this.voice.wave === "noise" ? this.level : shape(this.voice, this.phase);
        this.filtered += this.smoothing * (raw - this.filtered);
        this.phase += this.pitch(time) / this.rate;
        if (this.phase >= 1) {
            this.phase -= Math.floor(this.phase);
            this.level = this.voice.wave === "noise" ? random(this.rng) * 2 - 1 : 0;
        }
        this.slide *= this.glide;
        return this.filtered;
    }

    private pitch(time: number): number {
        const { notes, step, vibrato } = this.voice;
        const note = notes && step ? notes[Math.min(notes.length - 1, Math.floor(time / step))] : 0;
        const wobble = vibrato ? vibrato.depth * Math.sin(2 * Math.PI * vibrato.rate * time) : 0;
        return this.slide * 2 ** ((note ?? 0) / 12) * (1 + wobble);
    }
}

/** A tonal wave's level at `phase` through its cycle. */
function shape(voice: Voice, phase: number): number {
    switch (voice.wave) {
        case "square":
            return phase < (voice.duty ?? 1 / 2) ? 1 : -1;
        case "triangle":
            return 1 - 4 * Math.abs(phase - 1 / 2);
        case "saw":
            return 2 * phase - 1;
        case "sine":
            return Math.sin(2 * Math.PI * phase);
        default:
            return 0;
    }
}

/** `samples`, scaled down whole if any goes past full scale. */
function withinScale(samples: Float32Array): Float32Array {
    let peak = 0;
    for (const value of samples) {
        peak = Math.max(peak, Math.abs(value));
    }
    if (peak > 1) {
        for (let index = 0; index < samples.length; index += 1) {
            samples[index] = (samples[index] ?? 0) / peak;
        }
    }
    return samples;
}
