import { describe, expect, it } from "vitest";
import { FOLLOWING, type Hand, type ScrollSpot, USER_MOVE_MS } from "./scrollSpot";
import { latest } from "./useScrollSpot";

/**
 * A scroller scrolled to `top`, holding `height` pixels with `view` of them in view, which keeps
 * `scrollTop` within bounds as a browser does.
 */
function scroller(top: number, height: number, view: number) {
    let at = top;
    return {
        get scrollTop() {
            return at;
        },
        set scrollTop(to: number) {
            at = Math.min(Math.max(to, 0), height - view);
        },
        scrollHeight: height,
        style: { overflowAnchor: "" },
    };
}

describe("going to the latest message", () => {
    // The user clicked in the transcript at 10,000, scrolled up to a row of their own: the
    // pointer let go still counts as their hand when they ask for the latest.
    const now = 10_000;
    const up: ScrollSpot = { following: false, key: 20, offset: 34 };
    const clicked = (): Hand => ({ until: now + USER_MOVE_MS, held: false, framed: false });

    it("puts the view at the bottom and follows what arrives", () => {
        const view = scroller(434, 994, 456);
        const kept = latest(view, { spot: up, last: 434 }, clicked());
        expect(view.scrollTop).toBe(538);
        expect(view.style.overflowAnchor).toBe("none");
        // Where the view came to, which the browser kept within bounds.
        expect(kept).toEqual({ spot: FOLLOWING, last: 538 });
    });

    it("forgets what the hand did before, in the very hand the listeners write to", () => {
        // Otherwise a click on Approve plan would still be the user's hand when WebKit tells of
        // the clamp the prompt left as it went, and following would end.
        const hand = clicked();
        latest(scroller(434, 994, 456), { spot: up, last: 434 }, hand);
        expect(hand.until).toBe(0);
    });

    it("keeps a button held and a pointer resting on a frame", () => {
        const hand = { ...clicked(), held: true, framed: true };
        latest(scroller(434, 994, 456), { spot: up, last: 434 }, hand);
        expect(hand).toEqual({ until: 0, held: true, framed: true });
    });

    it("forgets the hand when the transcript is not drawn, and keeps where the view was", () => {
        const hand = clicked();
        expect(latest(null, { spot: up, last: 434 }, hand)).toEqual({ spot: FOLLOWING, last: 434 });
        expect(hand.until).toBe(0);
    });
});
