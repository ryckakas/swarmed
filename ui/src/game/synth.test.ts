import { describe, expect, it } from "vitest";
import { envelope, lengthOf, render, type Voice, voiceLength } from "./synth";

const RATE = 8000;

/** How many times `samples` cross from below zero to above it. */
function upwardCrossings(samples: Float32Array): number {
    let count = 0;
    for (let index = 1; index < samples.length; index += 1) {
        if ((samples[index - 1] ?? 0) < 0 && (samples[index] ?? 0) >= 0) {
            count += 1;
        }
    }
    return count;
}

/** The largest step from one sample to the next. */
function largestStep(samples: Float32Array): number {
    let largest = 0;
    for (let index = 1; index < samples.length; index += 1) {
        largest = Math.max(largest, Math.abs((samples[index] ?? 0) - (samples[index - 1] ?? 0)));
    }
    return largest;
}

/** A square held at full loudness for `seconds`, with no rise or fall. */
function held(from: number, seconds: number, more: Partial<Voice> = {}): Voice {
    return { wave: "square", from, attack: 0, hold: seconds, decay: 0, volume: 1, ...more };
}

describe("the synthesizer", () => {
    it("lasts until the last voice has fallen silent, from where it starts", () => {
        const voice: Voice = {
            wave: "sine",
            from: 440,
            attack: 0.1,
            hold: 0.2,
            decay: 0.3,
            volume: 1,
        };
        expect(voiceLength(voice)).toBeCloseTo(0.6);
        expect(lengthOf([voice, { ...voice, start: 0.5 }])).toBeCloseTo(1.1);
        expect(render([voice], RATE)).toHaveLength(Math.ceil(0.6 * RATE));
        expect(lengthOf([])).toBe(0);
    });

    it("rises over the attack, holds, then falls away to silence", () => {
        const voice: Voice = {
            wave: "sine",
            from: 440,
            attack: 0.1,
            hold: 0.2,
            decay: 0.3,
            volume: 1,
        };
        expect(envelope(voice, 0)).toBe(0);
        expect(envelope(voice, 0.05)).toBeCloseTo(0.5);
        expect(envelope(voice, 0.2)).toBe(1);
        expect(envelope(voice, 0.45)).toBeCloseTo(0.25);
        expect(envelope(voice, 0.6)).toBe(0);
        expect(envelope({ ...voice, decay: 0 }, 0.35)).toBe(0);
    });

    it("starts every voice softly unless it says otherwise, so none clicks", () => {
        const samples = render([{ wave: "square", from: 440, decay: 0.1, volume: 1 }], RATE);
        expect(Math.abs(samples[0] ?? 1)).toBe(0);
        expect(Math.abs(samples[1] ?? 0)).toBeLessThan(0.1);
    });

    it("plays its pitch, slides it, and steps it through notes", () => {
        expect(upwardCrossings(render([held(100, 1)], RATE))).toBeCloseTo(100, -1);
        const sliding = render([held(400, 1, { to: 100 })], RATE);
        const first = upwardCrossings(sliding.subarray(0, RATE / 10));
        const last = upwardCrossings(sliding.subarray(RATE - RATE / 10));
        // Each tenth of a second's average pitch: about 373 Hz at first, 107 Hz at last.
        expect(first / last).toBeGreaterThan(3);
        expect(first / last).toBeLessThan(4);
        const stepped = render([held(100, 1, { notes: [0, 12], step: 0.5 })], RATE);
        const low = upwardCrossings(stepped.subarray(0, RATE / 2));
        const high = upwardCrossings(stepped.subarray(RATE / 2));
        expect(high / low).toBeCloseTo(2, 0);
    });

    it("renders noise the same every time, and each voice's its own", () => {
        const noise: Voice = { wave: "noise", from: 4000, decay: 0.1, volume: 0.5 };
        expect(render([noise], RATE)).toEqual(render([noise], RATE));
        const pair = render([noise, { ...noise, volume: 0 }], RATE);
        const swapped = render([{ ...noise, volume: 0 }, noise], RATE);
        expect(pair).not.toEqual(swapped);
    });

    it("softens a voice through its low-pass filter", () => {
        const plain = render([held(200, 0.1)], RATE);
        const filtered = render([held(200, 0.1, { lowpass: 300 })], RATE);
        expect(largestStep(plain)).toBeCloseTo(2);
        expect(largestStep(filtered)).toBeLessThan(0.5);
    });

    it("scales a sound down whole when its voices add up past full scale", () => {
        const loud = render([held(100, 0.1), held(100, 0.1)], RATE);
        expect(Math.max(...loud)).toBeCloseTo(1);
        expect(Math.min(...loud)).toBeCloseTo(-1);
        const quiet = render([held(100, 0.1, { volume: 0.3 })], RATE);
        expect(Math.max(...quiet)).toBeCloseTo(0.3);
    });
});
