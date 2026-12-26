import { describe, expect, it } from "vitest";
import { parseDiff } from "../diff";
import type { ReviewComment } from "../review";
import {
    commentOn,
    commentSaid,
    lineSaid,
    neighbours,
    type Picked,
    pickedFrom,
    pickedKey,
    rowKept,
    rowOf,
    rowsOf,
    shownWhole,
} from "./picked";

const PATH = "src/login.ts";

/** Two stretches of changes, a removed and an added line at the same number, and a note between. */
const LINES = parseDiff(
    [
        "@@ -1,2 +1,2 @@ function login() {",
        " const a = 1;",
        "-const b = 2;",
        "+const b = 3;",
        "\\ No newline at end of file",
        "@@ -40,1 +40,2 @@",
        "+",
        " }",
        "",
    ].join("\n"),
);

const ROWS = rowsOf(PATH, LINES);

const FIRST: Picked = { line: 1, side: "new", code: "const a = 1;" };
const REMOVED: Picked = { line: 2, side: "old", code: "const b = 2;" };
const ADDED: Picked = { line: 2, side: "new", code: "const b = 3;" };
const EMPTY: Picked = { line: 40, side: "new", code: "" };
const LAST: Picked = { line: 41, side: "new", code: "}" };

const saidOn = (picked: Picked, text: string): ReviewComment => ({ path: PATH, ...picked, text });

describe("the line picked", () => {
    it("is a line of code, by its place and what it reads", () => {
        expect(LINES.map(pickedFrom)).toEqual([
            null,
            FIRST,
            REMOVED,
            ADDED,
            null,
            null,
            EMPTY,
            LAST,
        ]);
        expect(pickedFrom(undefined)).toBeNull();
    });

    it("is found again where it stands, a removed line apart from the added one at its number", () => {
        expect(rowOf(ROWS, REMOVED)).toBe(2);
        expect(rowOf(ROWS, ADDED)).toBe(3);
        expect(rowOf(ROWS, EMPTY)).toBe(6);
        expect(pickedKey(PATH, REMOVED)).not.toBe(pickedKey(PATH, ADDED));
    });

    it("is not another line at its place, as a turn's diff has or an agent has written since", () => {
        expect(rowOf(ROWS, { ...ADDED, code: "const b = 4;" })).toBeNull();
        expect(rowOf(ROWS, { ...ADDED, line: 3 })).toBeNull();
        expect(rowOf(rowsOf(PATH, []), ADDED)).toBeNull();
    });

    it("says its number, and what became of it as far as that is known", () => {
        expect(lineSaid(FIRST, LINES[1])).toBe("Line 1");
        expect(lineSaid(REMOVED, LINES[2])).toBe("Line 2, removed");
        expect(lineSaid(ADDED, LINES[3])).toBe("Line 2, added");
        expect(lineSaid(ADDED, undefined)).toBe("Line 2");
        expect(lineSaid(REMOVED, undefined)).toBe("Line 2, removed");
    });
});

describe("the lines beside the one picked", () => {
    it("are the next ones of code, past headings and notes", () => {
        expect(neighbours(LINES, 2)).toEqual({ before: FIRST, after: ADDED });
        expect(neighbours(LINES, 3)).toEqual({ before: REMOVED, after: EMPTY });
        expect(neighbours(LINES, 6)).toEqual({ before: ADDED, after: LAST });
    });

    it("are none past either end, nor of a line that is not in the diff", () => {
        expect(neighbours(LINES, 1)).toEqual({ before: null, after: REMOVED });
        expect(neighbours(LINES, 7)).toEqual({ before: EMPTY, after: null });
        expect(neighbours(LINES, null)).toEqual({ before: null, after: null });
    });
});

describe("the comment on the line picked", () => {
    it("is the one made on that line, not on other code at its place", () => {
        const here = saidOn(ADDED, "Why 3?");
        const before = saidOn({ ...ADDED, code: "const b = 9;" }, "Why 9?");
        const removed = saidOn(REMOVED, "Why not?");
        const elsewhere = { ...here, path: "src/other.ts" };
        expect(commentOn([before, removed, elsewhere, here], PATH, ADDED)).toBe(here);
        expect(commentOn([before, removed, elsewhere], PATH, ADDED)).toBeUndefined();
    });

    const on = { path: PATH, picked: ADDED, line: LINES[3], was: undefined, ignored: false };

    it("is as the window makes it while the line is in the diff", () => {
        expect(commentSaid(on, "W")).toEqual(saidOn(ADDED, "W"));
        expect(commentSaid({ ...on, ignored: true }, "W")).toEqual({
            ...saidOn(ADDED, "W"),
            unquoted: true,
        });
    });

    it("stays on the line it was made on once that is gone, and as secret as it was", () => {
        const gone = { ...on, line: undefined };
        const was = { ...saidOn(ADDED, "Why"), maybeSent: true };
        expect(commentSaid({ ...gone, was }, "Why 3")).toEqual({ ...was, text: "Why 3" });
        expect(commentSaid({ ...gone, was, ignored: null }, "Why 3")).not.toHaveProperty(
            "unquoted",
        );
        const secret = { ...was, unquoted: true };
        expect(commentSaid({ ...gone, was: secret }, "Hm")).toEqual({ ...secret, text: "Hm" });
        expect(commentSaid({ ...gone, was: secret, ignored: null }, "Hm")).toHaveProperty(
            "unquoted",
            true,
        );
    });

    it("goes without its line where nothing is known of the file yet", () => {
        const unknown = { ...on, line: undefined, ignored: null };
        expect(commentSaid(unknown, "W")).toEqual({ ...saidOn(ADDED, "W"), unquoted: true });
        expect(commentSaid({ ...unknown, ignored: false }, "W")).toEqual(saidOn(ADDED, "W"));
    });
});

describe("where a box is scrolled to for its row to show", () => {
    const row = (top: number) => ({ top, height: 32 });

    it("is where it is, while the row shows whole with one beside it", () => {
        expect(shownWhole({ top: 100, height: 400 }, row(132))).toBe(100);
        expect(shownWhole({ top: 100, height: 400 }, row(436))).toBe(100);
    });

    it("is no further than that takes, up or down", () => {
        expect(shownWhole({ top: 100, height: 400 }, row(110))).toBe(78);
        expect(shownWhole({ top: 100, height: 400 }, row(500))).toBe(164);
        expect(shownWhole({ top: 100, height: 400 }, row(0))).toBe(0);
    });

    it("has the row in the middle of a box too low for more, and its top in one lower than it", () => {
        expect(shownWhole({ top: 0, height: 48 }, row(320))).toBe(312);
        expect(shownWhole({ top: 0, height: 20 }, row(320))).toBe(320);
    });
});

describe("the reader's place as the diff is shown anew", () => {
    const diff = (...lines: string[]) => parseDiff(["@@ -1,9 +1,9 @@", ...lines].join("\n"));
    const before = diff(" a", " b", "-c", "+d", " }", " e", " }");

    it("is the same row before what changed", () => {
        expect(rowKept(before, 2, diff(" a", " b", "+x", "+y", " e", " }"))).toBe(2);
    });

    it("moves with the end after what changed, though every number did", () => {
        const after = diff("+new", "+new", " a", " b", "-c", "+d", " }", " e", " }");
        expect(rowKept(before, 5, after)).toBe(7);
        expect(rowKept(after, 7, before)).toBe(5);
    });

    it("is the nearest line that reads the same within it", () => {
        const after = diff("+x", " a", " b", "+d", "+z", " }", " f", " }");
        expect(rowKept(before, 5, after)).toBe(6);
        expect(rowKept(before, 4, after)).toBe(4);
    });

    it("is where it was, where nothing reads the same, and never past the end", () => {
        expect(rowKept(before, 3, diff(" q", " r", " s", " t"))).toBe(3);
        expect(rowKept(before, 6, diff(" q"))).toBe(1);
        expect(rowKept(before, 6, [])).toBe(0);
    });
});
