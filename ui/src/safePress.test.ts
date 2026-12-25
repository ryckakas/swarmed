import { describe, expect, it } from "vitest";
import { type Finger, lifted, PRESS_FOLLOWS_MS, pressMeant, SAFE_AFTER_MS } from "./safePress";

describe("a press on a request that just appeared", () => {
    const since = 5000;

    /** A finger that went down at `down` and was lifted at `up`. */
    function finger(down: number, up: number | null): Finger {
        return { id: 1, down, up };
    }

    it("is not meant for it while the finger was on its way as it appeared", () => {
        expect(pressMeant(since, finger(since, since + 70), since + 80)).toBe(false);
        const down = since + SAFE_AFTER_MS - 1;
        expect(pressMeant(since, finger(down, down + 60), down + 61)).toBe(false);
    });

    it("counts from when the finger went down, not from when it was lifted", () => {
        // Held for two seconds: begun too early all the same.
        expect(pressMeant(since, finger(since + 100, since + 2100), since + 2101)).toBe(false);
        expect(pressMeant(since, finger(since + 100, null), since + 2100)).toBe(false);
        // Down before the request came, on what stood there.
        expect(pressMeant(since, finger(since - 200, since + 900), since + 900)).toBe(false);
    });

    it("is meant for it once it had been there for a moment", () => {
        const down = since + SAFE_AFTER_MS;
        expect(pressMeant(since, finger(down, down + 70), down + 71)).toBe(true);
    });

    it("counts from when it acted where no finger says when it went down", () => {
        expect(pressMeant(since, null, since + SAFE_AFTER_MS - 1)).toBe(false);
        expect(pressMeant(since, null, since + SAFE_AFTER_MS)).toBe(true);
    });

    it("is not held to a finger that went down too early and was lifted elsewhere", () => {
        const slidOff = lifted(finger(since + 100, null), 1, since + 300);
        // The browser may still tell that finger's own press.
        expect(pressMeant(since, slidOff, since + 300 + PRESS_FOLLOWS_MS - 1)).toBe(false);
        // A screen reader's, which no finger comes with.
        expect(pressMeant(since, slidOff, since + 2000)).toBe(true);
    });

    it("is never meant for one not on screen yet", () => {
        expect(pressMeant(Number.POSITIVE_INFINITY, finger(1000, 1050), 9000)).toBe(false);
        expect(pressMeant(Number.POSITIVE_INFINITY, null, 9000)).toBe(false);
    });
});

describe("a finger lifted", () => {
    const down: Finger = { id: 1, down: 100, up: null };

    it("is the one that went down on the request, once", () => {
        expect(lifted(down, 1, 200)).toEqual({ id: 1, down: 100, up: 200 });
        expect(lifted(down, 2, 200)).toBe(down);
        expect(lifted({ ...down, up: 150 }, 1, 200)?.up).toBe(150);
        expect(lifted(null, 1, 200)).toBeNull();
    });
});
