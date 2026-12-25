import { describe, expect, it } from "vitest";
import {
    type Finger,
    lifted,
    PRESS_FOLLOWS_MS,
    pressMeant,
    pressTold,
    SAFE_AFTER_MS,
    wentDown,
} from "./safePress";

describe("a press on a request that just appeared", () => {
    const since = 5000;

    /** A finger that went down at `down` and was lifted at `up`, alone. */
    function finger(down: number, up: number | null): Finger[] {
        return [{ id: 1, down, up }];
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
        expect(pressMeant(since, [], since + SAFE_AFTER_MS - 1)).toBe(false);
        expect(pressMeant(since, [], since + SAFE_AFTER_MS)).toBe(true);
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
        expect(pressMeant(Number.POSITIVE_INFINITY, [], 9000)).toBe(false);
    });
});

describe("a press with several fingers on the request", () => {
    const since = 5000;
    /** The first on Allow too early, and the second anywhere, late enough. */
    const both = wentDown(
        wentDown([], 1, since + 100, true),
        2,
        since + SAFE_AFTER_MS + 100,
        false,
    );

    it("counts from the first of them, whichever is lifted", () => {
        for (const id of [1, 2]) {
            const up = since + SAFE_AFTER_MS + 200;
            expect(pressMeant(since, lifted(both, id, up), up + 1)).toBe(false);
        }
    });

    it("counts from the second once the first's own press was told", () => {
        const up = since + SAFE_AFTER_MS + 200;
        const second = pressTold(lifted(both, 1, up));
        expect(second.map(({ id }) => id)).toEqual([2]);
        expect(pressMeant(since, lifted(second, 2, up + 100), up + 101)).toBe(true);
    });

    it("counts from the second once the first was lifted long enough ago", () => {
        const up = since + SAFE_AFTER_MS + 200;
        const slidOff = lifted(both, 1, up);
        expect(pressMeant(since, slidOff, up + PRESS_FOLLOWS_MS - 1)).toBe(false);
        expect(pressMeant(since, slidOff, up + PRESS_FOLLOWS_MS)).toBe(true);
    });

    it("is not held to a finger that went without a word, once another is alone there", () => {
        const down = since + SAFE_AFTER_MS + 300;
        const alone = wentDown(wentDown([], 1, since + 100, true), 2, down, true);
        expect(pressMeant(since, lifted(alone, 2, down + 60), down + 61)).toBe(true);
    });
});

describe("a finger lifted", () => {
    const down: Finger[] = [{ id: 1, down: 100, up: null }];

    it("is the one that went down on the request, once", () => {
        expect(lifted(down, 1, 200)).toEqual([{ id: 1, down: 100, up: 200 }]);
        expect(lifted(down, 2, 200)).toEqual(down);
        expect(lifted(lifted(down, 1, 150), 1, 200)[0]?.up).toBe(150);
        expect(lifted([], 1, 200)).toEqual([]);
    });
});
