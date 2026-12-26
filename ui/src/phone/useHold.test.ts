import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Covered } from "../components/touch";
import { drawnAgain, forgotten } from "../testHooks";
import { Fingers, HOLD_MS, SECOND_TAP_MS } from "./hold";
import { heardOn, OnGlass, useMovedBy, useStopsOnly } from "./useHold";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

const T = 10_000;

describe("what the page hears of the fingers", () => {
    let page: EventTarget;
    let fingers: Fingers;
    let end: () => void;
    const held = vi.fn();

    /** Tells the page of `type` at `at`, and answers whether that went on to what it is for. */
    function told(type: string, at: number, more: object = {}): boolean {
        const event = new Event(type, { bubbles: true, cancelable: true });
        Object.defineProperty(event, "timeStamp", { value: at });
        page.dispatchEvent(Object.assign(event, more));
        expect(event.defaultPrevented).toBe(event.cancelBubble);
        return !event.defaultPrevented;
    }

    const finger = { pointerId: 1, clientX: 200, clientY: 400, isPrimary: true };
    const touch = { ...finger, pointerType: "touch" };

    beforeEach(() => {
        vi.useFakeTimers();
        held.mockReset();
        page = new EventTarget();
        fingers = new Fingers();
        end = heardOn(page, fingers);
    });
    afterEach(() => {
        end();
        vi.useRealTimers();
    });

    const PRESSES = ["mousedown", "click", "contextmenu"];

    it.each(PRESSES)("stops a %s that is nobody's, and lets one that is meant go on", (press) => {
        told("pointerdown", T, touch);
        told("pointerup", T + 60, touch);
        expect(told(press, T + 61)).toBe(true);
        // The second tap of a double tap, on what the first one brought.
        fingers.changed(T + 62);
        told("pointerdown", T + 200, touch);
        told("pointerup", T + 260, touch);
        expect(told(press, T + 261)).toBe(false);
        const later = T + 62 + SECOND_TAP_MS;
        told("pointerdown", later, touch);
        told("pointerup", later + 60, touch);
        expect(told(press, later + 61)).toBe(true);
    });

    it("expects no more of a finger once its click was told: a screen reader's goes on", () => {
        told("pointerdown", T, touch);
        fingers.changed(T + 40);
        told("pointerup", T + 60, touch);
        expect(told("mousedown", T + 61)).toBe(false);
        expect(told("click", T + 62)).toBe(false);
        expect(told("click", T + 63)).toBe(true);
    });

    it.each(PRESSES)("stops a %s in a box whose glide its finger stopped", (press) => {
        const tap = (at: number, how = touch) => {
            told("pointerdown", at, how);
            told("pointerup", at + 60, how);
            return told(press, at + 61);
        };
        const over = fingers.stopsOnly(page);
        told("scroll", T);
        expect(tap(T + 20)).toBe(false);
        told("scroll", T + 1000);
        expect(tap(T + 1020, { ...finger, pointerType: "mouse" })).toBe(true);
        over();
        told("scroll", T + 2000);
        expect(tap(T + 2020)).toBe(true);
    });

    /** Whether a finger that rests on a row is a long press though `happens` on its way there. */
    function holds(happens: () => void, how = touch): boolean {
        told("pointerdown", T, how);
        fingers.hold(held);
        vi.advanceTimersByTime(200);
        happens();
        vi.advanceTimersByTime(HOLD_MS);
        return held.mock.calls.length > 0;
    }

    it("takes a finger at rest for a long press, though it trembles", () => {
        const trembles = { ...touch, clientX: 203 };
        expect(holds(() => told("pointermove", T + 200, trembles))).toBe(true);
    });

    it.each([
        ["pointercancel", touch],
        ["pointerup", touch],
        ["pointermove", { ...touch, clientY: 440 }],
        ["scroll", {}],
    ])("calls it off by a %s", (type, more) => {
        expect(holds(() => told(type, T + 200, more))).toBe(false);
    });

    it("takes no mouse for one", () => {
        const mouse = { ...finger, pointerType: "mouse" };
        expect(holds(() => undefined, mouse)).toBe(false);
    });

    it("hears nothing any more once that is over", () => {
        const heard = ["down", "moved", "up", "scrolled", "isStray", "told"] as const;
        const calls = heard.map((what) => vi.spyOn(fingers, what));
        end();
        const lifts = ["pointerdown", "pointermove", "pointerup", "pointercancel", "scroll"];
        for (const type of [...lifts, ...PRESSES]) {
            told(type, T, touch);
        }
        expect(calls.flatMap((call) => call.mock.calls)).toEqual([]);
    });
});

function List({ moved }: { moved: string }) {
    useMovedBy(moved);
    return null;
}

describe("a list that moves by itself", () => {
    const changed = vi.fn();
    const fingers = Object.assign(new Fingers(), { changed });

    /** Draws the list with `moved` in it, under a conversation or a sheet if `covered`. */
    const drawn = (moved: string, covered = false) =>
        drawnAgain(
            createElement(
                Covered,
                { value: covered },
                createElement(OnGlass, { value: fingers }, createElement(List, { moved })),
            ),
        );

    beforeEach(() => {
        forgotten();
        changed.mockReset();
    });

    it("says so each time it moved, and not as it is first drawn", () => {
        drawn("7");
        drawn("7");
        expect(changed).not.toHaveBeenCalled();
        drawn("7 9");
        expect(changed).toHaveBeenCalledTimes(1);
        drawn("7 9");
        drawn("9");
        expect(changed).toHaveBeenCalledTimes(2);
    });

    it("says nothing while something lies over it, nor of that once it is gone", () => {
        drawn("7");
        drawn("7", true);
        drawn("9", true);
        drawn("9");
        expect(changed).not.toHaveBeenCalled();
        drawn("");
        expect(changed).toHaveBeenCalledTimes(1);
    });
});

/** Asks for it for `box`, as a part does that has drawn it. */
function Box({ box }: { box: HTMLElement }) {
    useStopsOnly({ current: box });
    return null;
}

describe("a box whose glide a tap only stops", () => {
    it("asks for it for as long as it is drawn", () => {
        const over = vi.fn();
        const stopsOnly = vi.fn(() => over);
        const fingers = Object.assign(new Fingers(), { stopsOnly });
        const box = {} as HTMLElement;
        forgotten();
        drawnAgain(createElement(OnGlass, { value: fingers }, createElement(Box, { box })));
        expect(stopsOnly).toHaveBeenCalledExactlyOnceWith(box);
        expect(over).not.toHaveBeenCalled();
        forgotten();
        expect(over).toHaveBeenCalledTimes(1);
    });
});
