import { describe, expect, it } from "vitest";
import { onScreen, poppedOut, sessionOfWindow, windowClosed } from "./windows";

describe("sessionOfWindow", () => {
    it("reads the session from a session window's address", () => {
        expect(sessionOfWindow("?session=42")).toBe(42);
        expect(sessionOfWindow("?theme=dark&session=7")).toBe(7);
    });

    it("finds none in the main window's, or in one that names no session", () => {
        expect(sessionOfWindow("")).toBeNull();
        expect(sessionOfWindow("?session=")).toBeNull();
        expect(sessionOfWindow("?session=0")).toBeNull();
        expect(sessionOfWindow("?session=-3")).toBeNull();
        expect(sessionOfWindow("?session=4x")).toBeNull();
        expect(sessionOfWindow("?session=1e3")).toBeNull();
        expect(sessionOfWindow("?session=99999999999999999999")).toBeNull();
    });
});

describe("poppedOut", () => {
    it("takes the session out of its pane and lists it as windowed", () => {
        expect(poppedOut([1, 2, 3], 1, [], 2)).toEqual({
            panes: [1, 3],
            focused: 1,
            windowed: [2],
        });
    });

    it("passes the focus to a neighbour when the focused session pops out", () => {
        expect(poppedOut([1, 2, 3], 2, [9], 2)).toEqual({
            panes: [1, 3],
            focused: 1,
            windowed: [9, 2],
        });
        expect(poppedOut([1, 2], 1, [], 1)).toMatchObject({ panes: [2], focused: 2 });
    });

    it("leaves no pane when the only session pops out", () => {
        expect(poppedOut([5], 5, [], 5)).toEqual({ panes: [], focused: null, windowed: [5] });
    });

    it("pops out a session in no pane, and lists one windowed already once", () => {
        expect(poppedOut([1], 1, [], 4)).toEqual({ panes: [1], focused: 1, windowed: [4] });
        expect(poppedOut([1], 1, [4], 4).windowed).toEqual([4]);
    });
});

describe("windowClosed", () => {
    it("drops the session whose window closed", () => {
        expect(windowClosed([4, 5], 4)).toEqual([5]);
    });

    it("keeps the same list when the session had no window", () => {
        const windowed = [4, 5];
        expect(windowClosed(windowed, 6)).toBe(windowed);
    });
});

describe("onScreen", () => {
    it("counts the panes and the windowed sessions, each once", () => {
        expect(onScreen([1, 2], [3])).toEqual([1, 2, 3]);
        expect(onScreen([1], [1, 3])).toEqual([1, 3]);
        expect(onScreen([], [])).toEqual([]);
    });
});
