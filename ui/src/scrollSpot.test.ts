import { describe, expect, it } from "vitest";
import {
    AT_BOTTOM,
    atBottom,
    byHand,
    FOLLOW_DISTANCE,
    FOLLOWING,
    forgetMoves,
    GLIDE_MS,
    glided,
    type Hand,
    type Held,
    heldSpot,
    inSight,
    type Look,
    letGoSpot,
    movedFrom,
    panned,
    placeFor,
    rowAtTop,
    type ScrollSpot,
    SETTLE_MS,
    scrollKey,
    scrollsUp,
    spotOf,
    USER_MOVE_MS,
    userMoved,
    withoutPlaces,
} from "./scrollSpot";

/**
 * A move from a view that was following or from one at a row of its own: up by the user's
 * hand, up by the browser's, or down.
 */
const up = (following: boolean) => ({ up: true, following, user: true });
const pushedUp = (following: boolean) => ({ up: true, following, user: false });
const down = (following: boolean) => ({ up: false, following, user: false });

describe("a transcript's spot", () => {
    const view = 600;
    const height = 50_000;
    const bottom = height - view;

    it("follows at the bottom, and within the follow distance of it", () => {
        expect(atBottom({ top: bottom, height, view })).toBe(true);
        expect(atBottom({ top: bottom - FOLLOW_DISTANCE + 1, height, view })).toBe(true);
        expect(atBottom({ top: bottom - FOLLOW_DISTANCE, height, view })).toBe(false);
        const row = { number: 7, top: bottom - 10 };
        expect(spotOf({ top: bottom, height, view }, row, down(false))).toEqual(FOLLOWING);
        // A conversation shorter than the view is at its bottom.
        expect(atBottom({ top: 0, height: 300, view })).toBe(true);
    });

    it("stops following at the first pixels of a scroll up, and not right at the bottom", () => {
        const row = { number: 1999, top: bottom - 30 };
        // Scrolled down to within the follow distance: following again.
        expect(spotOf({ top: bottom - 30, height, view }, row, down(false))).toEqual(FOLLOWING);
        // Scrolled up as far, while an answer is written: the user is leaving the bottom.
        expect(spotOf({ top: bottom - 30, height, view }, row, up(true))).toEqual({
            following: false,
            row: 1999,
            offset: 0,
        });
        // A view the browser moved up to the bottom, as rows below went, is at the bottom.
        expect(spotOf({ top: bottom, height, view }, row, pushedUp(false))).toEqual(FOLLOWING);
        expect(spotOf({ top: bottom - 0.5, height, view }, row, up(true))).toEqual(FOLLOWING);
    });

    it("is the row at the top of the view and how far down it, when scrolled up", () => {
        const spot = spotOf({ top: 12_340, height, view }, { number: 412, top: 12_300 }, up(false));
        expect(spot).toEqual({ following: false, row: 412, offset: 40 });
        expect(spotOf({ top: 12_340, height, view }, null, up(false))).toEqual(FOLLOWING);
    });

    it("is the bottom a pixel short of it, as rounded heights and a scaled scroll leave it", () => {
        // At a display's scale, the view stops at 49,399.5 with heights in whole pixels; under a
        // zoom, the rounding can leave the bottom read a pixel or more away.
        const row = { number: 1999, top: bottom - 30 };
        expect(spotOf({ top: bottom - 1, height, view }, row, up(true))).toEqual(FOLLOWING);
        expect(spotOf({ top: bottom - 1.5, height, view }, row, up(true))).toEqual(FOLLOWING);
        expect(spotOf({ top: bottom + 0.5, height, view }, row, up(true))).toEqual(FOLLOWING);
        // Any further up is the user's.
        expect(spotOf({ top: bottom - AT_BOTTOM, height, view }, row, up(true))).toEqual({
            following: false,
            row: 1999,
            offset: 30 - AT_BOTTOM,
        });
    });

    it("keeps following when the browser moves the view up, and not when the user does", () => {
        // At a turn's end the rows at the bottom were swapped, the list was shorter for a moment
        // and the browser held the view within it: 51 pixels from the bottom once it grew again.
        const clamped = { top: 841, height: 1380, view: 488 };
        const row = { number: 20, top: 800 };
        const own: ScrollSpot = { following: false, row: 20, offset: 41 };
        expect(spotOf(clamped, row, pushedUp(true))).toEqual(FOLLOWING);
        expect(spotOf(clamped, row, up(true))).toEqual(own);
        // At a row of its own, the browser's move stands for a spot of its own, as the user's.
        expect(spotOf(clamped, row, pushedUp(false))).toEqual(own);
    });

    it("keeps following when the view moves down, however far the bottom went on", () => {
        // Rows above the view were measured as 130 pixels of the reply arrived below it: the
        // browser moved the view down 6, to keep what it showed in place.
        const row = { number: 1999, top: bottom - 300 };
        const moved = { top: bottom - 124, height, view };
        expect(spotOf(moved, row, down(true))).toEqual(FOLLOWING);
        // From a row of its own, only the follow distance brings it back.
        expect(spotOf(moved, row, down(false))).toEqual({
            following: false,
            row: 1999,
            offset: 176,
        });
    });
});

describe("where the view goes when rows change size", () => {
    const spot: ScrollSpot = { following: false, row: 412, offset: 40 };

    /** A look at a view scrolled to `top` and last known at `last`, with its rows' tops by number. */
    function look(top: number, last: number, rows: Record<number, number>, more?: Partial<Look>) {
        const tops = Object.entries(rows).map(([row, at]) => ({ number: Number(row), top: at }));
        return {
            first: false,
            scrolled: { top, height: 50_000, view: 600 },
            last,
            user: false,
            held: false,
            rowAtTop: () => tops.filter((row) => row.top <= top).pop() ?? null,
            rowTop: (number: number) => rows[number] ?? null,
            ...more,
        };
    }

    it("goes to the bottom when following", () => {
        expect(placeFor(FOLLOWING, look(900, 900, {}))).toEqual({ spot: FOLLOWING, top: "bottom" });
    });

    it("comes back to the same row on the first look, wherever its measured top is now", () => {
        // The rows above it had only an estimate, and are taller once measured.
        const first = { first: true };
        expect(placeFor(spot, look(0, 0, { 412: 18_000 }, first))).toEqual({ spot, top: 18_040 });
        // Already there, it stays.
        const there = look(18_040, 0, { 412: 18_000 }, first);
        expect(placeFor(spot, there)).toEqual({ spot, top: null });
        // A row that is gone shows the latest, and follows.
        expect(placeFor(spot, look(0, 0, {}, first))).toEqual({ spot: FOLLOWING, top: "bottom" });
    });

    it("goes the rest of the way once rows below are measured, if the browser held it short", () => {
        // Put at 18,040 on the first look, the view could only go as far as 17,900.
        expect(placeFor(spot, look(17_900, 17_900, { 412: 18_000 }))).toEqual({
            spot,
            top: 18_040,
        });
    });

    it("keeps to its row as rows above it are measured", () => {
        // They were measured 500 pixels taller than their estimate.
        const measured = look(12_340, 12_340, { 412: 12_800 });
        expect(placeFor(spot, measured)).toEqual({ spot, top: 12_840 });
        // Rows below it change nothing.
        expect(placeFor(spot, look(12_340, 12_340, { 412: 12_300 }))).toEqual({ spot, top: null });
        // A row that is gone after the first look leaves the view where it is.
        expect(placeFor(spot, look(12_340, 12_340, {}))).toEqual({ spot, top: null });
        // A browser that kept the view on the row itself has left nothing to do.
        expect(placeFor(spot, look(12_840, 12_340, { 412: 12_800 }))).toEqual({ spot, top: null });
    });

    it("never takes back a scroll the user made in a frame where a reply grew", () => {
        // The view stood 40 pixels down row 412, at 12,340. In one frame the user scrolled 40
        // pixels up and a piece of the reply below made the list taller. Going by the spot as
        // it was, the view would be put back at 12,340.
        const rows = { 411: 12_250, 412: 12_300 };
        const scrolled = look(12_300, 12_340, rows, { user: true });
        const there: ScrollSpot = { following: false, row: 412, offset: 0 };
        expect(placeFor(spot, scrolled)).toEqual({ spot: there, top: null });
        // Its scroll event came first and was taken in: the same.
        expect(placeFor(there, look(12_300, 12_300, rows))).toEqual({ spot: there, top: null });
    });

    it("keeps following when the browser moves the view down as rows are measured", () => {
        // What a session just opened did: put at the bottom, 82.5 at a display scale of 2, the
        // view was moved down 6.5 by the browser as rows above it were measured, while the
        // rows in view were measured 99.5 pixels taller. 99 from the bottom, past the follow
        // distance, it was taken as the user's scroll, and stopped following.
        const measured = { top: 89, height: 644, view: 456 };
        const opened = look(89, 82.5, { 3: 40 }, { scrolled: measured });
        expect(placeFor(FOLLOWING, opened)).toEqual({ spot: FOLLOWING, top: "bottom" });
    });

    it("takes no move of less than a pixel for a scroll, though a reply grew since", () => {
        // What sending did at a display scale of 2: put at the bottom, 188.5, the view stood
        // at 188 once the browser rounded it, by when the message sent made the list 82 pixels
        // taller. Taken as a scroll up, it was the user leaving the bottom.
        const sent = { top: 188, height: 726, view: 456 };
        const rounded = look(188, 188.5, { 3: 40 }, { scrolled: sent });
        expect(placeFor(FOLLOWING, rounded)).toEqual({ spot: FOLLOWING, top: "bottom" });
        expect(movedFrom(188.5, 188)).toBe(false);
        expect(movedFrom(188.5, 187.5)).toBe(true);
    });

    it("stops following when the user scrolls up while a reply is written", () => {
        // At the bottom, 49,400, the user scrolled up 10 pixels as the reply grew 24.
        const scrolled = { top: 49_390, height: 50_024, view: 600 };
        const growing = look(49_390, 49_400, { 1999: 49_380 }, { scrolled, user: true });
        expect(placeFor(FOLLOWING, growing)).toEqual({
            spot: { following: false, row: 1999, offset: 10 },
            top: null,
        });
    });

    it("keeps following when the browser held the view in a list shorter for a moment", () => {
        // What a turn's end did in WebKit: put at the bottom, 872, the view was held at 841 as
        // the activity rows went and the turn's end row came, and that was told only once the
        // row was drawn at its estimate, the list 20 pixels taller than before. Taken as the
        // user's scroll up, following ended, and what came after arrived below the view.
        const scrolled = { top: 841, height: 1380, view: 488 };
        const ended = look(841, 872, { 20: 800 }, { scrolled });
        expect(placeFor(FOLLOWING, ended)).toEqual({ spot: FOLLOWING, top: "bottom" });
        // The same move by the user's hand leaves the bottom.
        const own: ScrollSpot = { following: false, row: 20, offset: 41 };
        expect(placeFor(FOLLOWING, { ...ended, user: true })).toEqual({ spot: own, top: null });
        // A view at a row of its own that the browser moved stands where it was moved, as before.
        expect(placeFor(spot, ended)).toEqual({ spot: own, top: null });
    });
});

describe("what is in sight", () => {
    const view = { top: 100, bottom: 700 };

    it("is what has a part in the view, however little", () => {
        expect(inSight({ top: 200, bottom: 355 }, view)).toBe(true);
        expect(inSight({ top: -54, bottom: 101 }, view)).toBe(true);
        expect(inSight({ top: 699, bottom: 854 }, view)).toBe(true);
    });

    it("is nothing above it, below it or not drawn", () => {
        expect(inSight({ top: -55, bottom: 100 }, view)).toBe(false);
        expect(inSight({ top: 700, bottom: 855 }, view)).toBe(false);
        expect(inSight({ top: 300, bottom: 300 }, view)).toBe(false);
    });
});

describe("a transcript under what fills the screen", () => {
    const view = 600;
    const height = 5000;
    const end = { top: height - view, height, view };
    const row = { number: 20, top: 4380 };
    const there: ScrollSpot = { following: false, row: 20, offset: 20 };
    const held: Held = { following: true, width: 412, height };
    const same = { held, width: 412 };

    it("stands at the row it is at, at the end too, and so follows nothing", () => {
        expect(heldSpot(end, row)).toEqual(there);
        expect(heldSpot({ ...end, top: 4390 }, row)).toEqual({ ...there, offset: 10 });
        // With no row to stand at, there is nothing to come back to but the end.
        expect(heldSpot(end, null)).toEqual(FOLLOWING);
    });

    it("goes back to it from any move, which is never its reader's", () => {
        const rows: Record<number, number> = { 7: 1000, 20: 4380 };
        const look: Look = {
            first: false,
            // Turned on its side for a while, the phone left the list too short for where it was.
            scrolled: { top: 1100, height: 5400, view },
            last: 4400,
            user: true,
            held: true,
            rowAtTop: () => ({ number: 7, top: 1000 }),
            rowTop: (number) => rows[number] ?? null,
        };
        expect(placeFor(there, look)).toEqual({ spot: there, top: 4400 });
        // What arrives below it moves nothing.
        const grown = { ...look, scrolled: { top: 4400, height: 9000, view } };
        expect(placeFor(there, grown)).toEqual({ spot: there, top: null });
    });

    it("follows again once it is let go at the end, where nothing came", () => {
        expect(letGoSpot(end, row, same)).toEqual(FOLLOWING);
        // Scrolled up before, by less than the follow distance, it still is.
        const up = { ...end, top: end.top - 30 };
        const left = { held: { ...held, following: false }, width: 412 };
        expect(letGoSpot(up, row, left)).toEqual({ ...there, offset: -10 });
    });

    it("stays where it is where something came, however little", () => {
        const line = { ...end, height: height + 24 };
        expect(letGoSpot(line, row, same)).toEqual(there);
    });

    it("follows again over the keyboard, open for a moment more over its end", () => {
        const keyboard = { ...end, view: 310 };
        expect(letGoSpot(keyboard, row, same)).toEqual(FOLLOWING);
        // Turned, it is laid out anew: as tall as before says nothing of what came.
        expect(letGoSpot(keyboard, row, { held, width: 914 })).toEqual(there);
        expect(letGoSpot({ ...keyboard, height: height + 24 }, row, same)).toEqual(there);
    });
});

describe("the user's hand on a transcript", () => {
    /** No hand on the view: nothing held, nothing under the pointer, nothing turned lately. */
    const off = { until: 0, held: false, framed: false };

    it("is on it while a pointer is held, and for a while after a wheel, a key or letting go", () => {
        const until = 1000 + USER_MOVE_MS;
        expect(byHand({ ...off, held: true }, 10_000)).toBe(true);
        expect(byHand({ ...off, until }, 1000)).toBe(true);
        expect(byHand({ ...off, until }, until - 1)).toBe(true);
        expect(byHand({ ...off, until }, until)).toBe(false);
        expect(byHand(off, 0)).toBe(false);
    });

    it("is on it while the pointer rests on a view's frame, whose wheel is not heard", () => {
        expect(byHand({ ...off, framed: true }, 10_000)).toBe(true);
    });

    it("tells the user's move from the browser's only right after rows changed", () => {
        // Rows changed at 10,000: the bottom rows were swapped at a turn's end.
        const changed = 10_000;
        // No hand on the view just after: the browser moved it.
        expect(userMoved(off, changed, changed + 16)).toBe(false);
        expect(userMoved(off, changed, changed + SETTLE_MS - 1)).toBe(false);
        // A hand on it: the user's, however soon.
        expect(userMoved({ ...off, held: true }, changed, changed + 16)).toBe(true);
        expect(userMoved({ ...off, until: changed + 400 }, changed, changed + 16)).toBe(true);
        // Nothing changed for longer: the browser had no cause to move it, so the user did,
        // with a key that never reached the transcript or by assistive technology.
        expect(userMoved(off, changed, changed + SETTLE_MS)).toBe(true);
        expect(userMoved(off, Number.NEGATIVE_INFINITY, changed)).toBe(true);
    });

    describe("once the latest is asked for", () => {
        // At the bottom, following, the user clicked Approve plan: the pointer was let go on the
        // transcript at 10,000. 77 milliseconds later the prompt row left, the list was shorter
        // for a moment and the browser held the view within it. WebKit told of that only once
        // the list grew again, at 10,300, 104 pixels from the bottom.
        const press = 10_000;
        const clicked = { ...off, until: press + USER_MOVE_MS };
        const changed = press + 77;
        const told = press + 300;
        const clamped = { top: 434, height: 994, view: 456 };
        const row = { number: 20, top: 400 };

        it("is told of the clamp inside the click's moment and the rows' alike", () => {
            expect(told).toBeLessThan(clicked.until);
            expect(told - changed).toBeLessThan(SETTLE_MS);
        });

        it("would take the clamp a prompt left for the user's scroll, without the ask", () => {
            // The click still counts as the user's hand, so the move up ends following.
            const user = userMoved(clicked, changed, told);
            expect(user).toBe(true);
            const move = { up: true, following: true, user };
            expect(spotOf(clamped, row, move)).toEqual({ following: false, row: 20, offset: 34 });
        });

        it("forgets the click, so the clamp is the browser's and the view follows", () => {
            // Answering the prompt asked for the latest, before WebKit told of the clamp.
            const user = userMoved(forgetMoves(clicked), changed, told);
            expect(user).toBe(false);
            expect(spotOf(clamped, row, { up: true, following: true, user })).toEqual(FOLLOWING);
        });

        it("keeps a button held and a pointer resting on a frame", () => {
            // Nothing would tell of either again while the pointer stays where it is.
            const held = forgetMoves({ ...clicked, held: true });
            const framed = forgetMoves({ ...clicked, framed: true });
            expect(held).toEqual({ until: 0, held: true, framed: false });
            expect(byHand(held, told)).toBe(true);
            expect(byHand(framed, told)).toBe(true);
        });

        it("counts a wheel turned after it again", () => {
            const asked = forgetMoves(clicked);
            // The user turned the wheel up at 10,200, after the ask.
            const wheeled = { ...asked, until: press + 200 + USER_MOVE_MS };
            expect(userMoved(asked, changed, told)).toBe(false);
            expect(userMoved(wheeled, changed, told)).toBe(true);
        });
    });

    describe("once a fold is opened at the bottom", () => {
        // What WebKit did (#755): at the bottom, following, put at 1,457 in a list 2,000 pixels
        // tall, the user opened the folded tool call at its end. The pointer was let go at
        // 10,000 and the fold told of its opening (`toggle`) a millisecond later; its body was
        // drawn then, for the first time. At 10,003 WebKit told of a scroll to 1,421, the view
        // up by exactly the fold's line, 36 pixels, in a list grown to 2,042 by the body: before
        // the ResizeObserver heard of that growth, and three seconds after rows last changed,
        // when the call came.
        const press = 10_000;
        const clicked = { ...off, until: press + USER_MOVE_MS };
        const lastChanged = press - 3_000;
        const toggled = press + 1;
        const told = press + 3;
        const moved = { top: 1421, height: 2042, view: 543 };
        const row = { number: 8, top: 794 };
        const left = { following: false, row: 8, offset: 627 };

        it("would take WebKit's move for the user's, after a click or a key", () => {
            // Clicked: the pointer let go still counts as the user's hand.
            const user = userMoved(clicked, lastChanged, told);
            expect(user).toBe(true);
            expect(spotOf(moved, row, { up: true, following: true, user })).toEqual(left);
            // Opened from the keyboard: no hand, but no rows changed lately as far as was heard.
            expect(userMoved(off, lastChanged, told)).toBe(true);
        });

        it("forgets the click and counts the rows changed, so the view follows", () => {
            // The fold told of its opening before WebKit told of the move (`watchFolds`).
            const user = userMoved(forgetMoves(clicked), toggled, told);
            expect(user).toBe(false);
            expect(spotOf(moved, row, { up: true, following: true, user })).toEqual(FOLLOWING);
            expect(userMoved(off, toggled, told)).toBe(false);
        });

        it("still leaves the bottom for a wheel turned up after it", () => {
            const opened = forgetMoves(clicked);
            // The user turned the wheel up at 10,100, after the fold opened.
            const wheeled = { ...opened, until: press + 100 + USER_MOVE_MS };
            const user = userMoved(wheeled, toggled, press + 140);
            expect(user).toBe(true);
            expect(spotOf(moved, row, { up: true, following: true, user })).toEqual(left);
        });
    });

    it("moves the view up with the keys that scroll up", () => {
        expect(scrollsUp("ArrowUp", false)).toBe(true);
        expect(scrollsUp("PageUp", false)).toBe(true);
        expect(scrollsUp("Home", false)).toBe(true);
        expect(scrollsUp(" ", true)).toBe(true);
        // Space alone, and the keys that scroll down, move it down.
        expect(scrollsUp(" ", false)).toBe(false);
        expect(scrollsUp("ArrowDown", true)).toBe(false);
        expect(scrollsUp("PageDown", false)).toBe(false);
        expect(scrollsUp("End", false)).toBe(false);
        expect(scrollsUp("a", true)).toBe(false);
    });
});

describe("a finger on the transcript", () => {
    const still: Hand = { until: 0, held: false, framed: false };

    it("has its hand on the view for as long as it pans, however long that is", () => {
        // A finger's moves come a few times a second once the browser scrolls by itself.
        let hand = still;
        for (let now = 1000; now <= 9000; now += 200) {
            hand = panned(hand, now);
            expect(byHand(hand, now + 199)).toBe(true);
        }
    });

    it("keeps it there through the glide it leaves the view in, until the first gap", () => {
        let hand = panned(still, 1000);
        // Let go of: only the view's own scrolls tell of it from here on, for three seconds.
        for (let now = 1016; now <= 4000; now += 16) {
            hand = glided(hand, now);
            expect(byHand(hand, now)).toBe(true);
        }
        expect(byHand(hand, 4000 + GLIDE_MS)).toBe(false);
        // What moves the view after it is not the reader's.
        const later = 4000 + GLIDE_MS + 1;
        expect(glided(hand, later)).toBe(hand);
        expect(byHand(glided(hand, later), later)).toBe(false);
    });

    it("never makes a scroll of its own, nor one after a wheel, a hand on the view", () => {
        expect(glided(still, 1000)).toBe(still);
        const wheeled: Hand = { ...still, until: 1000 + USER_MOVE_MS };
        expect(glided(wheeled, 1400)).toBe(wheeled);
    });

    it("lets go when what it moved is no longer on screen", () => {
        const hand = forgetMoves(panned(still, 1000));
        expect(byHand(glided(hand, 1016), 1016)).toBe(false);
    });
});

describe("the rows of a transcript", () => {
    it("finds the row at the top of the view by halving", () => {
        // 2,000 rows, 30 pixels apart, from 16 down.
        const tops = Array.from({ length: 2000 }, (_, index) => 16 + index * 30);
        let asked = 0;
        const topOf = (index: number) => {
            asked += 1;
            return tops[index] ?? 0;
        };
        expect(rowAtTop(tops.length, topOf, 16 + 1234 * 30 + 5)).toBe(1234);
        expect(asked).toBeLessThanOrEqual(12);
        expect(rowAtTop(tops.length, topOf, 16 + 1234 * 30)).toBe(1234);
        expect(rowAtTop(tops.length, topOf, 0)).toBe(0);
        expect(rowAtTop(tops.length, topOf, 1e9)).toBe(1999);
        expect(rowAtTop(0, topOf, 100)).toBe(0);
    });
});

describe("the spots kept", () => {
    it("are kept per session, and per sub-agent under its session", () => {
        expect(scrollKey(12)).toBe("12");
        expect(scrollKey(12, "toolu_01")).toBe("12/toolu_01");
    });

    it("go with their sessions, sub-agents' included, and stay the same object otherwise", () => {
        const up: ScrollSpot = { following: false, row: 3, offset: 0 };
        const scrolls = { "12": up, "12/toolu_01": up, "120": up, "7": FOLLOWING };
        expect(withoutPlaces(scrolls, [12])).toEqual({ "120": up, "7": FOLLOWING });
        expect(withoutPlaces(scrolls, [99])).toBe(scrolls);
    });
});
