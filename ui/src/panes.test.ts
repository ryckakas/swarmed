import { describe, expect, it } from "vitest";
import {
    arrangementOf,
    besideCaller,
    besideFocused,
    focusedAlone,
    MOST_PANES,
    nextArrangement,
    opened,
    paneLayout,
    paneStepped,
    panesRead,
    panesWritten,
    splitToggled,
    statusShown,
    withoutSessions,
} from "./panes";

describe("opened", () => {
    it("focuses a session already in a pane, and moves nothing", () => {
        const panes = [1, 2, 3];
        expect(opened(panes, 1, 3)).toBe(panes);
    });

    it("puts any other in the focused pane's place", () => {
        expect(opened([1, 2, 3], 2, 9)).toEqual([1, 9, 3]);
    });

    it("is the one pane when nothing is on screen", () => {
        expect(opened([], null, 9)).toEqual([9]);
    });
});

describe("besideFocused", () => {
    it("opens after the focused pane", () => {
        expect(besideFocused([1, 2, 3], 1, 9)).toEqual([1, 9, 2, 3]);
        expect(besideFocused([1, 2], 2, 9)).toEqual([1, 2, 9]);
    });

    it("takes the focused pane's place when there is no room", () => {
        const full = [1, 2, 3, 4];
        expect(full).toHaveLength(MOST_PANES);
        expect(besideFocused(full, 3, 9)).toEqual([1, 2, 9, 4]);
    });

    it("opens plainly with no pane, and keeps one already on screen where it is", () => {
        expect(besideFocused([], null, 9)).toEqual([9]);
        const panes = [1, 2];
        expect(besideFocused(panes, 1, 2)).toBe(panes);
    });
});

describe("besideCaller", () => {
    it("adds the new session after the caller's pane", () => {
        expect(besideCaller([1, 2], 1, 9)).toEqual([1, 9, 2]);
        expect(besideCaller([5], 5, 9)).toEqual([5, 9]);
    });

    it("changes nothing when the caller is not on screen, there is no room, or it is there", () => {
        const panes = [1, 2];
        expect(besideCaller(panes, 7, 9)).toBe(panes);
        expect(besideCaller(panes, 1, 2)).toBe(panes);
        const full = [1, 2, 3, 4];
        expect(besideCaller(full, 1, 9)).toBe(full);
        const none: number[] = [];
        expect(besideCaller(none, 1, 9)).toBe(none);
    });
});

describe("withoutSessions", () => {
    it("is the same when none of them is on screen", () => {
        const panes = [1, 2];
        expect(withoutSessions(panes, 1, [7])).toEqual({ panes, focused: 1 });
        expect(withoutSessions(panes, 1, [7]).panes).toBe(panes);
    });

    it("keeps the focus on a pane that stays", () => {
        expect(withoutSessions([1, 2, 3], 1, [2])).toEqual({ panes: [1, 3], focused: 1 });
    });

    it("passes the focus to the pane before, or else after", () => {
        expect(withoutSessions([1, 2, 3], 2, [2])).toEqual({ panes: [1, 3], focused: 1 });
        expect(withoutSessions([1, 2, 3], 1, [1])).toEqual({ panes: [2, 3], focused: 2 });
        expect(withoutSessions([1, 2, 3, 4], 3, [2, 3])).toEqual({ panes: [1, 4], focused: 1 });
        expect(withoutSessions([1, 2, 3, 4], 2, [1, 2])).toEqual({ panes: [3, 4], focused: 3 });
    });

    it("leaves no focus once every pane goes", () => {
        expect(withoutSessions([1, 2], 2, [1, 2])).toEqual({ panes: [], focused: null });
        expect(withoutSessions([], 4, [4])).toEqual({ panes: [], focused: null });
    });
});

describe("splitToggled", () => {
    it("keeps the focused pane alone of several", () => {
        expect(splitToggled([1, 2, 3], 2, 9)).toEqual([2]);
    });

    it("puts the next session beside one pane", () => {
        expect(splitToggled([1], 1, 9)).toEqual([1, 9]);
    });

    it("changes nothing with no next session, one on screen, or no pane", () => {
        const one = [1];
        expect(splitToggled(one, 1, null)).toBe(one);
        expect(splitToggled(one, 1, 1)).toBe(one);
        const none: number[] = [];
        expect(splitToggled(none, null, 9)).toBe(none);
    });
});

describe("paneStepped", () => {
    it("goes to the next or previous pane, round from either end", () => {
        expect(paneStepped([1, 2, 3], 1, 1)).toBe(2);
        expect(paneStepped([1, 2, 3], 3, 1)).toBe(1);
        expect(paneStepped([1, 2, 3], 1, -1)).toBe(3);
        expect(paneStepped([1, 2, 3], 2, -1)).toBe(1);
    });

    it("stays where it is with one pane, or none", () => {
        expect(paneStepped([5], 5, 1)).toBe(5);
        expect(paneStepped([], null, 1)).toBeNull();
    });
});

describe("paneLayout", () => {
    it("is one for a pane alone, whatever the arrangement", () => {
        expect(paneLayout(1, "grid")).toBe("one");
        expect(paneLayout(0, "rows")).toBe("one");
    });

    it("lays two in a grid side by side", () => {
        expect(paneLayout(2, "grid")).toBe("columns");
        expect(paneLayout(3, "grid")).toBe("grid");
        expect(paneLayout(2, "rows")).toBe("rows");
        expect(paneLayout(4, "columns")).toBe("columns");
    });
});

describe("nextArrangement", () => {
    it("goes side by side, stacked, grid, and round again", () => {
        expect(nextArrangement("columns", 3)).toBe("rows");
        expect(nextArrangement("rows", 3)).toBe("grid");
        expect(nextArrangement("grid", 4)).toBe("columns");
    });

    it("skips the grid with two panes, where it looks side by side", () => {
        expect(nextArrangement("rows", 2)).toBe("columns");
        expect(nextArrangement("columns", 2)).toBe("rows");
        expect(nextArrangement("grid", 2)).toBe("rows");
    });
});

describe("arrangementOf", () => {
    it("reads an arrangement kept, and side by side for anything else", () => {
        expect(arrangementOf("rows")).toBe("rows");
        expect(arrangementOf("grid")).toBe("grid");
        expect(arrangementOf("diagonal")).toBe("columns");
        expect(arrangementOf(null)).toBe("columns");
    });
});

describe("statusShown", () => {
    it("hides the status lines while split, unless they were chosen there", () => {
        expect(statusShown(2, true, false)).toBe("hidden");
        expect(statusShown(4, false, false)).toBe("hidden");
        expect(statusShown(3, false, true)).toBe("open");
    });

    it("opens or folds the one pane's, as before", () => {
        expect(statusShown(1, true, false)).toBe("open");
        expect(statusShown(1, false, true)).toBe("folded");
        expect(statusShown(0, true, true)).toBe("open");
    });
});

describe("focusedAlone", () => {
    it("keeps the focused pane and leaves every other", () => {
        expect(focusedAlone({ panes: [3, 1, 2], focused: 1 })).toEqual({ panes: [1], focused: 1 });
        expect(focusedAlone({ panes: [3], focused: 3 })).toEqual({ panes: [3], focused: 3 });
    });

    it("keeps the first where none is focused, and nothing of nothing", () => {
        expect(focusedAlone({ panes: [3, 1], focused: null })).toEqual({ panes: [3], focused: 3 });
        expect(focusedAlone({ panes: [], focused: null })).toEqual({ panes: [], focused: null });
    });
});

describe("what is kept on screen over a load of the page", () => {
    it("is read as it was written", () => {
        const kept = { panes: [3, 1, 2], focused: 1, tab: "tasks" };
        expect(panesRead(panesWritten(kept))).toEqual(kept);
        const windowed = { panes: [3], focused: 3, tab: null };
        expect(panesRead(panesWritten(windowed))).toEqual(windowed);
    });

    it("is read as an older version wrote it, which had no tabs", () => {
        const older = JSON.stringify({ panes: [3, 1], focused: 1 });
        expect(panesRead(older)).toEqual({ panes: [3, 1], focused: 1, tab: null });
    });

    it("takes only a name for a tab", () => {
        expect(panesRead(JSON.stringify({ panes: [], focused: null, tab: 2 })).tab).toBeNull();
    });

    it("is nothing for storage that holds nothing, or rubbish", () => {
        const none = { panes: [], focused: null, tab: null };
        for (const rubbish of [
            null,
            "",
            "{",
            "7",
            "null",
            "[1,2]",
            '{"panes":3}',
            '{"panes":{}}',
        ]) {
            expect(panesRead(rubbish)).toEqual(none);
        }
    });

    it("takes only what can be a session's id, once each, and no more than fit", () => {
        const odd = JSON.stringify({ panes: [1, "2", -3, 1.5, null, 1, 4], focused: "4" });
        expect(panesRead(odd)).toEqual({ panes: [1, 4], focused: 1, tab: null });
        const many = JSON.stringify({ panes: [1, 2, 3, 4, 5, 6], focused: 6 });
        expect(panesRead(many)).toEqual({ panes: [1, 2, 3, 4], focused: 1, tab: null });
    });
});
