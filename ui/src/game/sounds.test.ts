import { describe, expect, it } from "vitest";
import { HUM, HUM_LOOP, midi, SOUNDS } from "./sounds";
import { lengthOf, render } from "./synth";

const RATE = 48_000;

/** The longest a sound runs, in seconds: the Brood Mother's fall. */
const LONGEST = 2;

describe("the game's sounds", () => {
    it("pitches notes as MIDI does", () => {
        expect(midi(69)).toBe(440);
        expect(midi(81)).toBeCloseTo(880);
        expect(midi(60)).toBeCloseTo(261.63, 2);
    });

    it("renders every cue within full scale, from silence to silence, briefly", () => {
        for (const [cue, { sound }] of Object.entries(SOUNDS)) {
            const samples = render(sound, RATE);
            expect(samples.length, cue).toBeGreaterThan(0);
            expect(lengthOf(sound), cue).toBeLessThanOrEqual(LONGEST);
            const inScale = samples.every(
                (value) => Number.isFinite(value) && Math.abs(value) <= 1,
            );
            expect(inScale, cue).toBe(true);
            expect(Math.abs(samples[0] ?? 1), cue).toBeLessThan(0.01);
            expect(Math.abs(samples.at(-1) ?? 1), cue).toBeLessThan(0.01);
            const peak = samples.reduce((most, value) => Math.max(most, Math.abs(value)), 0);
            expect(peak, cue).toBeGreaterThan(0.05);
        }
    });

    it("keeps tunes in key and spaces out what is asked for often", () => {
        for (const cue of ["sector", "over", "victory", "pickup", "power", "pause", "resume"]) {
            expect(SOUNDS[cue as keyof typeof SOUNDS].vary, cue).toBe(0);
        }
        for (const cue of [
            "fire",
            "hit",
            "pop",
            "thud",
            "spit",
            "blast",
            "disk",
            "ricochet",
        ] as const) {
            expect(SOUNDS[cue].gap, cue).toBeGreaterThan(0);
        }
        for (const { vary, gap } of Object.values(SOUNDS)) {
            expect(vary).toBeGreaterThanOrEqual(0);
            expect(vary).toBeLessThan(0.1);
            expect(gap).toBeGreaterThanOrEqual(0);
        }
    });

    it("hums with waves that come round whole in its loop, so it repeats with no seam", () => {
        expect(lengthOf(HUM)).toBe(HUM_LOOP);
        for (const voice of HUM) {
            expect([voice.attack, voice.decay, voice.hold]).toEqual([0, 0, HUM_LOOP]);
            expect(voice.to ?? voice.from).toBe(voice.from);
            expect(Number.isInteger(voice.from * HUM_LOOP), String(voice.from)).toBe(true);
            if (voice.vibrato) {
                expect(Number.isInteger(voice.vibrato.rate * HUM_LOOP)).toBe(true);
            }
        }
        const samples = render(HUM, RATE);
        expect(samples).toHaveLength(HUM_LOOP * RATE);
        expect(samples.every((value) => Math.abs(value) <= 1)).toBe(true);
    });
});
