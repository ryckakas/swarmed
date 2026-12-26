import { createElement, type EffectCallback } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import { Dialog } from "./Dialog";
import {
    Covered,
    Covering,
    type LiesOver,
    Touch,
    useCovered,
    withCover,
    withoutCover,
} from "./touch";

// No page is there to draw into, and drawn to text no effect runs. What a part does in the commit
// that shows it is what this is about, so those run here as it is drawn.
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    useLayoutEffect: (effect: EffectCallback) => void ran.push(effect()),
}));

/** What the effects run left to be called as their part goes. */
const ran: ReturnType<EffectCallback>[] = [];

function Told() {
    return createElement("i", null, useCovered() ? "covered" : "within reach");
}

const picture = {
    title: "A picture",
    size: "wide" as const,
    onClose: () => undefined,
    children: createElement(Told),
};
const dialog = createElement(Dialog, picture);

describe("a dialog", () => {
    it("tells the phone screens that it lies over them, until it is gone", () => {
        let over: readonly LiesOver[] = [];
        const cover = (by: LiesOver) => {
            over = withCover(over, by);
            return () => {
                over = withoutCover(over, by);
            };
        };
        ran.length = 0;
        renderToStaticMarkup(createElement(Covering, { value: cover }, dialog));
        expect(over).toEqual(["dialog"]);
        for (const gone of ran) {
            gone?.();
        }
        expect(over).toEqual([]);
    });

    it("tells nobody in the desktop's window, and is drawn the same there", () => {
        const there = renderToStaticMarkup(dialog);
        const onPhone = createElement(Covering, { value: () => () => undefined }, dialog);
        expect(renderToStaticMarkup(onPhone)).toBe(there);
    });

    it("covers nothing of what it holds itself", () => {
        const over = createElement(Covered, { value: true }, createElement(Told), dialog);
        expect(renderToStaticMarkup(over)).toMatch(/^<i>covered<\/i>.*<i>within reach<\/i>/);
    });
});

describe("a dialog's own buttons", () => {
    const asks = createElement(Dialog, {
        ...picture,
        aside: createElement("b", null, "aside"),
        actions: createElement("b", null, "Put away"),
    });

    it("take no press in their first moment under a finger, though something lies over it", () => {
        const under = createElement(
            Touch,
            { value: true },
            createElement(Covered, { value: true }, asks),
        );
        // It hears on the page where a finger is lifted.
        const page = { addEventListener: () => undefined, removeEventListener: () => undefined };
        vi.stubGlobal("document", page);
        const html = renderToStaticMarkup(under);
        vi.unstubAllGlobals();
        expect(html.match(/<div class="request-safe"><fieldset/g)).toHaveLength(2);
        // The way out can be pressed at once.
        expect(html).not.toMatch(/request-safe">[^/]*Close/);
    });

    it("stand in nothing of the sort with a pointer", () => {
        expect(renderToStaticMarkup(asks)).not.toContain("request-safe");
    });
});

describe("what lies over the phone screens", () => {
    it("is one less as one of several goes, whichever that is", () => {
        const both = withCover(withCover(withCover([], "sheet"), "dialog"), "dialog");
        expect(withoutCover(both, "dialog")).toEqual(["sheet", "dialog"]);
        expect(withoutCover(both, "sheet")).toEqual(["dialog", "dialog"]);
        expect(withoutCover([], "dialog")).toEqual([]);
    });
});
