import { describe, expect, it } from "vitest";
import { visibleRoom } from "./visible";

describe("visibleRoom", () => {
    const WHOLE = 915;

    it("is the whole page while nothing covers it", () => {
        const seen = { height: 915, offsetTop: 0, scale: 1 };
        expect(visibleRoom(seen, WHOLE)).toEqual({ top: 0, height: 915 });
    });

    it("is what the keyboard leaves", () => {
        const seen = { height: 580.4, offsetTop: 0, scale: 1 };
        expect(visibleRoom(seen, WHOLE)).toEqual({ top: 0, height: 580 });
    });

    it("starts lower where the browser pushed the page up for the keyboard", () => {
        const seen = { height: 580, offsetTop: 200, scale: 1 };
        expect(visibleRoom(seen, WHOLE)).toEqual({ top: 200, height: 580 });
        // Never so low that it would end below the page.
        const pushed = { height: 580, offsetTop: 400, scale: 1 };
        expect(visibleRoom(pushed, WHOLE)).toEqual({ top: 335, height: 580 });
    });

    it("stays as it is while the user zooms in and looks around", () => {
        const twice = { height: 457.5, offsetTop: 300, scale: 2 };
        expect(visibleRoom(twice, WHOLE)).toEqual({ top: 0, height: 915 });
        const uneven = { height: 915 / 1.37, offsetTop: 12, scale: 1.37 };
        expect(visibleRoom(uneven, WHOLE)).toEqual({ top: 0, height: 915 });
        const withKeyboard = { height: 290, offsetTop: 40, scale: 2 };
        expect(visibleRoom(withKeyboard, WHOLE)).toEqual({ top: 0, height: 580 });
    });

    it("takes a browser's rounding of the scale for no zoom", () => {
        const seen = { height: 580, offsetTop: 200, scale: 1.0000001 };
        expect(visibleRoom(seen, WHOLE)).toEqual({ top: 200, height: 580 });
    });
});
