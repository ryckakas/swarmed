import { describe, expect, it } from "vitest";
import { footAt, type Look, look, type Page, visibleRoom } from "./visible";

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

/** The phone the figures were measured on: its page in Chrome, upright and on its side. */
const UPRIGHT = { width: 412, height: 770 };
const ON_ITS_SIDE = { width: 914, height: 279 };

/** What is there after each of `pages` was looked at in turn. */
function lookAt(...pages: Page[]): Look {
    const last = pages.reduce<Look | null>((before, page) => look(before, page), null);
    if (last === null) {
        throw new Error("nothing was looked at");
    }
    return last;
}

/** `size` with `seen` of its height to be seen, all of it if left out. */
function page(size: { width: number; height: number }, typing: boolean, seen = size.height): Page {
    return { ...size, typing, seen: { height: seen, offsetTop: 0, scale: 1 } };
}

describe("look", () => {
    it("tells the keyboard by the room it takes, upright and on its side", () => {
        const typedIn = lookAt(page(UPRIGHT, false), page(UPRIGHT, true), page(UPRIGHT, true, 477));
        expect(typedIn).toMatchObject({ top: 0, height: 477, keyboard: true });
        expect(lookAt(page(ON_ITS_SIDE, true), page(ON_ITS_SIDE, true, 51)).keyboard).toBe(true);
    });

    it("tells it on a page that is made lower for it, too", () => {
        const lower = page({ width: 412, height: 477 }, true);
        expect(lookAt(page(UPRIGHT, false), lower).keyboard).toBe(true);
        expect(lookAt(page(UPRIGHT, false), lower, page(UPRIGHT, true)).keyboard).toBe(false);
    });

    it("is not told by the focus: a field keeps it as Back puts the keyboard away", () => {
        expect(lookAt(page(ON_ITS_SIDE, true)).keyboard).toBe(false);
        const away = [page(ON_ITS_SIDE, true, 51), page(ON_ITS_SIDE, true)];
        expect(lookAt(...away)).toMatchObject({ height: 279, keyboard: false });
    });

    it("is still open while it goes, with nothing typed in any more", () => {
        // `typing` stays true for a moment after the field was left.
        const going = lookAt(
            page(UPRIGHT, true),
            page(UPRIGHT, true, 477),
            page(UPRIGHT, true, 600),
        );
        expect(going.keyboard).toBe(true);
    });

    it("takes the bars of a browser for no keyboard", () => {
        const address = page(UPRIGHT, true, 770 - 56);
        const andFillsIn = page(UPRIGHT, true, 770 - 56 - 64);
        expect(lookAt(page(UPRIGHT, true), address).keyboard).toBe(false);
        expect(lookAt(page(UPRIGHT, true), address, andFillsIn).keyboard).toBe(false);
    });

    it("starts anew as the phone is turned", () => {
        const turned = lookAt(page(UPRIGHT, true, 477), page(ON_ITS_SIDE, true));
        expect(turned.keyboard).toBe(false);
        expect(lookAt(page(ON_ITS_SIDE, true), page(UPRIGHT, true, 477)).keyboard).toBe(true);
    });

    it("takes a page that is low with nothing typed in as it is, as beside another app", () => {
        const half = { width: 412, height: 380 };
        expect(lookAt(page(UPRIGHT, false), page(half, false)).keyboard).toBe(false);
        expect(lookAt(page(UPRIGHT, false), page(half, false), page(half, true)).keyboard).toBe(
            false,
        );
        // Taken for a keyboard while something is typed in, and set right once nothing is.
        expect(lookAt(page(UPRIGHT, true), page(half, true), page(half, false)).keyboard).toBe(
            false,
        );
    });

    it("is not told by zooming in", () => {
        const seen = { height: 385, offsetTop: 100, scale: 2 };
        expect(lookAt(page(UPRIGHT, true), { ...UPRIGHT, typing: true, seen }).keyboard).toBe(
            false,
        );
    });

    it("has the whole page where the browser does not say what is seen", () => {
        const unsaid = { ...UPRIGHT, typing: true, seen: null };
        expect(lookAt(unsaid)).toMatchObject({ top: 0, height: 770, keyboard: false });
    });
});

describe("footAt", () => {
    const open = lookAt(page(UPRIGHT, true), page(UPRIGHT, true, 477));
    const closed = lookAt(page(UPRIGHT, true));

    it("changes as what stands at the foot comes back, and as it moves", () => {
        expect(footAt(open)).not.toBe(footAt(closed));
        expect(footAt({ ...open, height: 413 })).not.toBe(footAt(open));
        // It comes back in the same place where a low room turns out to have no keyboard.
        expect(footAt({ ...open, keyboard: false })).not.toBe(footAt(open));
    });

    it("stays while nothing there moves", () => {
        expect(footAt(lookAt(page(UPRIGHT, true), page(UPRIGHT, false)))).toBe(footAt(closed));
        expect(footAt({ ...closed, without: 800 })).toBe(footAt(closed));
    });
});
