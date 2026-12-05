import { describe, expect, it } from "vitest";
import { introFrame, introStart, strikeTime } from "./intro";
import { INTRO, MASCOT } from "./tuning";

describe("intro", () => {
    it("ends by its length, with every skitter struck and burst before then", () => {
        for (const [index] of INTRO.spawns.entries()) {
            expect(strikeTime(index)).toBeGreaterThan(INTRO.spawns[index] ?? 0);
            expect(strikeTime(index) + INTRO.burst).toBeLessThan(INTRO.length);
        }
        expect(introFrame(INTRO.length - 0.01).done).toBe(false);
        expect(introFrame(INTRO.length).done).toBe(true);
        expect(introFrame(INTRO.length + 5).done).toBe(true);
    });

    it("plays: skitters run in, bolts fly at them, they burst", () => {
        const frames = Array.from({ length: 241 }, (_, index) => introFrame(index / 100));
        expect(frames.some((frame) => frame.skitters.length > 0)).toBe(true);
        expect(frames.some((frame) => frame.bolts.length > 0)).toBe(true);
        expect(frames.some((frame) => frame.bursts.length > 0)).toBe(true);
        expect(frames.some((frame) => frame.hero.firing)).toBe(true);
        for (const frame of frames) {
            for (const skitter of frame.skitters) {
                expect(skitter.y).toBeGreaterThanOrEqual(0);
                expect(skitter.y).toBeLessThan(MASCOT.height);
            }
            for (const bolt of frame.bolts) {
                expect(bolt.x).toBeLessThan(MASCOT.width);
            }
        }
    });

    it("has nothing moving in its last frame", () => {
        const last = introFrame(INTRO.length);
        expect(last.skitters).toEqual([]);
        expect(last.bolts).toEqual([]);
        expect(last.bursts).toEqual([]);
        expect(last.hero.firing).toBe(false);
        expect(introFrame(INTRO.length + 1)).toEqual(last);
    });

    it("starts on its last frame when drawn still", () => {
        expect(introStart(false)).toBe(0);
        expect(introStart(true)).toBe(INTRO.length);
        expect(introFrame(introStart(true))).toEqual(introFrame(INTRO.length));
    });
});
