import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PRESS_FOLLOWS_MS } from "../safePress";
import { type Down, Fingers, GLIDES_FOR_MS, HOLD_MS, RESTS_WITHIN, SECOND_TAP_MS } from "./hold";

const T = 10_000;

/** A finger going down alone in the middle of the screen, unless `how` says otherwise. */
function finger(how: Partial<Down> = {}): Down {
    return { id: 1, x: 200, y: 400, at: T, alone: true, touches: true, ...how };
}

describe("a long press", () => {
    let fingers: Fingers;
    const held = vi.fn();

    /** Puts a finger down on a row that can be pressed long. */
    function press(how: Partial<Down> = {}) {
        fingers.down(finger(how));
        return fingers.hold(held);
    }

    beforeEach(() => {
        vi.useFakeTimers();
        held.mockReset();
        fingers = new Fingers();
    });
    afterEach(() => {
        vi.useRealTimers();
    });

    it("is one finger that rests for half a second", () => {
        press();
        vi.advanceTimersByTime(HOLD_MS - 1);
        expect(held).not.toHaveBeenCalled();
        vi.advanceTimersByTime(1);
        expect(held).toHaveBeenCalledTimes(1);
        vi.advanceTimersByTime(HOLD_MS * 4);
        expect(held).toHaveBeenCalledTimes(1);
    });

    it("may tremble a little, and no more", () => {
        press();
        fingers.moved(1, 200, 400 + RESTS_WITHIN - 1);
        vi.advanceTimersByTime(HOLD_MS);
        expect(held).toHaveBeenCalledTimes(1);
        held.mockReset();
        press({ at: T + 5000 });
        fingers.moved(1, 200 + RESTS_WITHIN, 400);
        // Nor does it count once it is back where it was.
        fingers.moved(1, 200, 400);
        vi.advanceTimersByTime(HOLD_MS * 2);
        expect(held).not.toHaveBeenCalled();
    });

    it.each([
        ["is lifted, or taken by the browser for scrolling", () => fingers.up(1, T + 200)],
        ["is joined by another", () => fingers.down(finger({ id: 2, alone: false, at: T + 200 }))],
        ["has something scroll under it", () => fingers.scrolled(T + 200)],
    ])("is none where the finger %s", (_what, happens) => {
        press();
        vi.advanceTimersByTime(200);
        happens();
        vi.advanceTimersByTime(HOLD_MS * 2);
        expect(held).not.toHaveBeenCalled();
    });

    it("is none where the finger comes down to stop a list that glides", () => {
        fingers.scrolled(T - GLIDES_FOR_MS + 1);
        press();
        vi.advanceTimersByTime(HOLD_MS * 2);
        expect(held).not.toHaveBeenCalled();
        fingers.up(1, T + 900);
        // Nor is it what the browser itself takes for one: it knows nothing of the glide.
        fingers.scrolled(T + 2000);
        press({ at: T + 2000 + GLIDES_FOR_MS - 1 });
        fingers.asksForMore(T + 2600, held);
        expect(held).not.toHaveBeenCalled();
        press({ at: T + 2000 + GLIDES_FOR_MS });
        vi.advanceTimersByTime(HOLD_MS);
        expect(held).toHaveBeenCalledTimes(1);
    });

    it("is none with a mouse, whose right button asks for the same", () => {
        press({ touches: false });
        vi.advanceTimersByTime(HOLD_MS * 2);
        expect(held).not.toHaveBeenCalled();
        fingers.asksForMore(T + HOLD_MS * 2, held);
        expect(held).toHaveBeenCalledTimes(1);
    });

    it("is called off as the row goes, and by that row alone", () => {
        const first = press();
        first();
        vi.advanceTimersByTime(HOLD_MS);
        expect(held).not.toHaveBeenCalled();
        press({ at: T + 1000 });
        first();
        vi.advanceTimersByTime(HOLD_MS);
        expect(held).toHaveBeenCalledTimes(1);
    });

    it("is one, whichever says so first: the time, or the browser", () => {
        press();
        vi.advanceTimersByTime(HOLD_MS - 100);
        fingers.asksForMore(T + HOLD_MS - 100, held);
        expect(held).toHaveBeenCalledTimes(1);
        vi.advanceTimersByTime(HOLD_MS);
        expect(held).toHaveBeenCalledTimes(1);
        fingers.up(1, T + 1500);

        press({ at: T + 3000 });
        vi.advanceTimersByTime(HOLD_MS);
        expect(held).toHaveBeenCalledTimes(2);
        // What the browser says then lands on the sheet, and is stopped before anything hears it.
        expect(fingers.isStray(T + 3000 + HOLD_MS + 10)).toBe(true);
    });

    it("is what a key or a screen reader asks for, which no finger comes with", () => {
        fingers.asksForMore(T, held);
        expect(held).toHaveBeenCalledTimes(1);
        press();
        fingers.up(1, T + 60);
        fingers.asksForMore(T + 60 + PRESS_FOLLOWS_MS, held);
        expect(held).toHaveBeenCalledTimes(2);
    });

    it("is for the row the finger is on, though the browser gives it to one close by", () => {
        const near = vi.fn();
        press();
        fingers.asksForMore(T + HOLD_MS - 1, near);
        expect(held).toHaveBeenCalledTimes(1);
        // On what cannot be pressed long, it is for nothing.
        fingers.down(finger({ at: T + 2000 }));
        fingers.asksForMore(T + 2000 + HOLD_MS, near);
        vi.advanceTimersByTime(HOLD_MS * 2);
        expect(held).toHaveBeenCalledTimes(1);
        expect(near).not.toHaveBeenCalled();
    });
});

describe("a press that is nobody's", () => {
    let fingers: Fingers;

    beforeEach(() => {
        vi.useFakeTimers();
        fingers = new Fingers();
        fingers.down(finger());
        fingers.hold(() => undefined);
        vi.advanceTimersByTime(HOLD_MS);
    });
    afterEach(() => {
        vi.useRealTimers();
    });

    it("is the lift of a long press, however late", () => {
        expect(fingers.isStray(T + 9000)).toBe(true);
        fingers.up(1, T + 9000);
        expect(fingers.isStray(T + 9001)).toBe(true);
        expect(fingers.isStray(T + 9000 + PRESS_FOLLOWS_MS - 1)).toBe(true);
    });

    it("is not one a screen reader makes once that has passed", () => {
        fingers.up(1, T + 900);
        expect(fingers.isStray(T + 900 + PRESS_FOLLOWS_MS)).toBe(false);
    });

    it("is not the next finger's, even right after the lift", () => {
        fingers.up(1, T + 2000);
        fingers.down(finger({ id: 2, at: T + 2050 }));
        fingers.up(2, T + 2100);
        expect(fingers.isStray(T + 2101)).toBe(false);
    });

    it("stays the long press's while another finger comes down beside it", () => {
        fingers.down(finger({ id: 2, at: T + 2000, alone: false }));
        fingers.up(1, T + 2100);
        expect(fingers.isStray(T + 2101)).toBe(true);
    });

    it("is the second tap of a double tap on what brought or closed a sheet", () => {
        const tap = (at: number) => {
            fingers.down(finger({ id: at, at }));
            fingers.up(at, at + 60);
            const stray = fingers.isStray(at + 61);
            fingers.told();
            return stray;
        };
        expect(tap(T + 3000)).toBe(false);
        fingers.changed(T + 3062);
        expect(tap(T + 3062 + SECOND_TAP_MS - 1)).toBe(true);
        expect(tap(T + 3062 + SECOND_TAP_MS)).toBe(false);
    });

    it("is one whose finger was down as what it lay on went by itself", () => {
        fingers.up(1, T + 600);
        fingers.down(finger({ id: 2, at: T + 5000 }));
        fingers.changed(T + 5040);
        fingers.up(2, T + 5080);
        expect(fingers.isStray(T + 5081)).toBe(true);
        // Told once, nothing more is to come of that finger, and a screen reader is heard.
        fingers.told();
        expect(fingers.isStray(T + 5082)).toBe(false);
    });
});

describe("a tap that stops a glide", () => {
    let fingers: Fingers;
    const box = { of: "the diff" };
    const inBox = (one: unknown) => one === box;

    beforeEach(() => {
        fingers = new Fingers();
    });

    /** Whether a tap whose finger comes down at `at` is nobody's where it lands. */
    function strays(at: number, within = inBox, how: Partial<Down> = {}): boolean {
        fingers.down(finger({ at, ...how }));
        fingers.up(1, at + 60);
        const stray = fingers.isStray(at + 61, within);
        fingers.told();
        return stray;
    }

    it("presses nothing in a box that asked for it, until that has come to rest", () => {
        fingers.stopsOnly(box);
        expect(strays(T)).toBe(false);
        fingers.scrolled(T + 1000, box);
        expect(strays(T + 1000 + GLIDES_FOR_MS - 1)).toBe(true);
        expect(strays(T + 1000 + GLIDES_FOR_MS)).toBe(false);
    });

    it("counts from when its finger came down, however much the box still moves after", () => {
        fingers.stopsOnly(box);
        fingers.scrolled(T, box);
        fingers.down(finger({ at: T + 10 }));
        fingers.scrolled(T + 20, box);
        fingers.up(1, T + 900);
        expect(fingers.isStray(T + 901, inBox)).toBe(true);
        // Nor is a tap refused for what moved only once its finger was down.
        fingers.down(finger({ at: T + 5000 }));
        fingers.scrolled(T + 5010, box);
        fingers.up(1, T + 5060);
        expect(fingers.isStray(T + 5061, inBox)).toBe(false);
    });

    it("is meant while another box moves, as a conversation does by itself under the file", () => {
        fingers.stopsOnly(box);
        fingers.scrolled(T, { of: "the conversation" });
        fingers.scrolled(T);
        expect(strays(T + 1)).toBe(false);
    });

    it("is meant beside the box, and in one that did not ask, or does no longer", () => {
        const over = fingers.stopsOnly(box);
        fingers.scrolled(T, box);
        expect(strays(T + 1, () => false)).toBe(false);
        over();
        fingers.scrolled(T + 1000, box);
        expect(strays(T + 1001)).toBe(false);
    });

    it("is one of a finger or a pen: a mouse, a key and a screen reader always mean it", () => {
        fingers.stopsOnly(box);
        fingers.scrolled(T, box);
        expect(strays(T + 1, inBox, { touches: false })).toBe(false);
        expect(strays(T + 2)).toBe(true);
        // Nothing more is to come of that finger.
        fingers.scrolled(T + 70, box);
        expect(fingers.isStray(T + 71, inBox)).toBe(false);
    });

    it("stays one while another finger comes down beside it", () => {
        fingers.stopsOnly(box);
        fingers.scrolled(T, box);
        fingers.down(finger({ at: T + 10 }));
        fingers.down(finger({ id: 2, at: T + 1000, alone: false }));
        fingers.up(1, T + 1050);
        expect(fingers.isStray(T + 1051, inBox)).toBe(true);
    });
});
