import { describe, expect, it } from "vitest";
import type { RequestItem } from "../pending";
import { buttonsHeld, firstSaid, shownAt } from "./docked";

const requests = ["r1", "r2", "r3"].map((requestId) => ({ requestId }) as RequestItem);

describe("the request the dock shows", () => {
    it("is the one that waits longest, until the user goes to another", () => {
        expect(shownAt(requests, null)).toBe(0);
        expect(shownAt(requests, "r3")).toBe(2);
    });

    it("stays the same one as others are answered or come", () => {
        expect(shownAt(requests.slice(1), "r3")).toBe(1);
        expect(shownAt([...requests, { requestId: "r4" } as RequestItem], "r2")).toBe(1);
    });

    it("is the first again once the one chosen was answered", () => {
        expect(shownAt(requests.slice(0, 2), "r3")).toBe(0);
    });
});

describe("the buttons of a docked request", () => {
    const row = { height: 64, tallest: 48 };
    /** Three rows of them, as text at twice its size has on a narrow phone. */
    const rows = { height: 169, tallest: 48 };
    /** Where the command's line ends under the title, on a page as low as a phone on its side. */
    const read = 82;

    // As measured on a page 279 px high, where neither the count nor what waits takes a line.
    it.each([
        ["one request", 153],
        ["two requests", 153],
        ["one request and a message waiting", 153],
        ["two requests and a message waiting", 153],
    ])("stay in view on a phone on its side, with %s", (_, room) => {
        expect(buttonsHeld(row, room, read, false)).toBe(true);
    });

    it("come after the text where the command could not be read above them", () => {
        // A line for the count of requests, or for what waits, would take that much.
        expect(buttonsHeld(row, 107, read, false)).toBe(false);
        expect(buttonsHeld(row, 119, read, false)).toBe(false);
        // To the pixel: a line cut in half is not read.
        expect(buttonsHeld(row, 64 + read, read, false)).toBe(true);
        expect(buttonsHeld(row, 63 + read, read, false)).toBe(false);
        // Room for nothing, not even for them.
        expect(buttonsHeld(row, 49, read, false)).toBe(false);
    });

    it("give way in several rows where they would leave less than they take", () => {
        expect(buttonsHeld(rows, 257, read, false)).toBe(false);
        expect(buttonsHeld(rows, 340, read, false)).toBe(true);
    });

    it("give way to a field being typed in", () => {
        expect(buttonsHeld(row, 153, 20, true)).toBe(true);
        expect(buttonsHeld(row, 119, 20, true)).toBe(false);
        // Room for the field, but not for what is asked.
        expect(buttonsHeld(row, 140, read, true)).toBe(false);
    });
});

describe("the first of what is asked that says something", () => {
    /** What stands there, to the end of its line. */
    const said = (asked: string) => asked.slice(firstSaid(asked)).split("\n")[0];

    it("is a tool's first value, not the brace and the name before it", () => {
        expect(said(JSON.stringify({ command: "git push", timeout: 5 }, null, 2))).toBe(
            '"git push",',
        );
        expect(said(JSON.stringify({ edits: [{ 'a "b":': 1 }] }, null, 2))).toBe("1");
    });

    it("is the start of plain words", () => {
        expect(said("rm -r build\nls")).toBe("rm -r build");
        expect(said('  "Quoted" words')).toBe('"Quoted" words');
    });

    it("is in the text, whatever that is", () => {
        expect(firstSaid("")).toBe(0);
        expect(firstSaid("{ ")).toBe(1);
    });
});
