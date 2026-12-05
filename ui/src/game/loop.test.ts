import { afterEach, describe, expect, it, vi } from "vitest";
import { startLoop, stepsFor } from "./loop";
import { LOOP } from "./tuning";

describe("the frame loop", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("runs no step for no time, nor for time running backwards", () => {
        expect(stepsFor(0, 0)).toEqual({ steps: 0, carry: 0 });
        expect(stepsFor(0, -1)).toEqual({ steps: 0, carry: 0 });
        expect(stepsFor(LOOP.step / 2, -1)).toEqual({ steps: 0, carry: LOOP.step / 2 });
    });

    it("runs the whole steps that fit and carries the rest", () => {
        const half = stepsFor(0, LOOP.step * 2.5);
        expect(half.steps).toBe(2);
        expect(half.carry).toBeCloseTo(LOOP.step / 2);
        const added = stepsFor(LOOP.step * 0.6, LOOP.step * 0.6);
        expect(added.steps).toBe(1);
        expect(added.carry).toBeCloseTo(LOOP.step * 0.2);
    });

    it("caps a long gap at its most steps and drops the rest", () => {
        expect(stepsFor(0, 60)).toEqual({ steps: LOOP.maxSteps, carry: 0 });
        expect(stepsFor(0, LOOP.step * (LOOP.maxSteps + 3))).toEqual({
            steps: LOOP.maxSteps,
            carry: 0,
        });
    });

    it("updates by fixed steps, draws once a frame, and asks for nothing once stopped", () => {
        const frames = new Map<number, FrameRequestCallback>();
        let handles = 0;
        vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => {
            handles += 1;
            frames.set(handles, callback);
            return handles;
        });
        vi.stubGlobal("cancelAnimationFrame", (handle: number) => frames.delete(handle));
        const run = (now: number) => {
            const due = [...frames.values()];
            frames.clear();
            for (const callback of due) {
                callback(now);
            }
        };
        const updates: number[] = [];
        let renders = 0;
        const stop = startLoop({
            update: (dt) => updates.push(dt),
            render: () => {
                renders += 1;
            },
        });
        run(1000);
        expect([updates.length, renders]).toEqual([0, 1]);
        run(1000 + LOOP.step * 1000 * 3 + 1);
        expect(updates).toEqual([LOOP.step, LOOP.step, LOOP.step]);
        expect(renders).toBe(2);
        stop();
        expect(frames.size).toBe(0);
    });
});
