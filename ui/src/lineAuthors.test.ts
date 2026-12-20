import { describe, expect, it } from "vitest";
import type { AuthorTurn, LineAuthors } from "./api/types";
import { AUTHOR_COLOURS, authorColour, authorMarks } from "./lineAuthors";
import { wordsFor } from "./wording";

const WORDS = wordsFor("plain").lineAuthors;
const SWARM = wordsFor("swarm").lineAuthors;

const fix: AuthorTurn = {
    session: 1,
    place: 0,
    title: "Fix the redirect loop",
    message: 2,
    words: "Keep the next page",
};
const test: AuthorTurn = {
    session: 2,
    place: 1,
    title: "Write a regression test",
    message: 0,
    words: "Write a test",
};

const authors = (runs: LineAuthors["runs"], turns: AuthorTurn[] = [fix, test]): LineAuthors => ({
    turns,
    runs,
});

describe("authorColour", () => {
    it("gives each place its own colour, green and red last, then starts again", () => {
        expect([0, 1, 2, 3, 4].map(authorColour)).toEqual([
            "blue",
            "purple",
            "yellow",
            "green",
            "red",
        ]);
        expect(authorColour(5)).toBe("blue");
        expect(authorColour(7)).toBe(AUTHOR_COLOURS[2]);
    });
});

describe("authorMarks", () => {
    it("marks every line of a turn's run with its session's colour, title and words", () => {
        const marks = authorMarks(
            authors([
                { from: 3, to: 5, by: { kind: "turns", turns: [{ session: 1, message: 2 }] } },
            ]),
            null,
            WORDS,
        );
        expect([...marks.keys()]).toEqual([3, 4, 5]);
        expect(marks.get(4)).toEqual({
            colours: ["blue"],
            kind: "turn",
            label: "Fix the redirect loop, turn 3: Keep the next page",
            goTo: { session: 1, message: 2 },
        });
        // One mark for the run, so its rows are drawn from the same thing.
        expect(marks.get(3)).toBe(marks.get(5));
    });

    it("stripes several at work, one colour each, and names them all", () => {
        const both = {
            kind: "turns" as const,
            turns: [
                { session: 1, message: 2 },
                { session: 2, message: 0 },
            ],
        };
        const mark = authorMarks(authors([{ from: 7, to: 7, by: both }]), null, WORDS).get(7);
        expect(mark?.colours).toEqual(["blue", "purple"]);
        expect(mark?.label).toBe(
            "While several sessions were at work: Fix the redirect loop, turn 3: Keep the next page; Write a regression test, turn 1: Write a test",
        );
        expect(mark?.goTo).toEqual({ session: 1, message: 2 });
    });

    it("goes to the turn of the session on screen when it is one of those named", () => {
        const both = {
            kind: "turns" as const,
            turns: [
                { session: 1, message: 2 },
                { session: 2, message: 0 },
            ],
        };
        const run = [{ from: 1, to: 1, by: both }];
        expect(authorMarks(authors(run), 2, WORDS).get(1)?.goTo).toEqual({
            session: 2,
            message: 0,
        });
        expect(authorMarks(authors(run), 9, WORDS).get(1)?.goTo).toEqual({
            session: 1,
            message: 2,
        });
    });

    it("marks a line outside any turn plainly, with nowhere to go", () => {
        const mark = authorMarks(
            authors([{ from: 2, to: 2, by: { kind: "outside" } }]),
            1,
            SWARM,
        ).get(2);
        expect(mark).toEqual({
            colours: [],
            kind: "outside",
            label: "Outside any molt: your editor or terminal, a hook, a git pull",
            goTo: null,
        });
    });

    it("leaves lines written earlier than the checkpoints kept unmarked", () => {
        const marks = authorMarks(
            authors([
                { from: 1, to: 4, by: { kind: "earlier" } },
                { from: 5, to: 5, by: { kind: "outside" } },
                { from: 6, to: 6, by: { kind: "turns", turns: [] } },
            ]),
            null,
            WORDS,
        );
        expect([...marks.keys()]).toEqual([5]);
    });

    it("says an untitled session by its word and number, and a turn without words", () => {
        const untitled = { ...test, title: "", words: "" };
        const mark = authorMarks(
            authors(
                [{ from: 1, to: 1, by: { kind: "turns", turns: [{ session: 2, message: 0 }] } }],
                [untitled],
            ),
            null,
            WORDS,
        ).get(1);
        expect(mark?.label).toBe("Session 2, turn 1: (no words)");
    });

    it("says it all in the swarm's words in its style", () => {
        const both = {
            kind: "turns" as const,
            turns: [
                { session: 1, message: 2 },
                { session: 3, message: 0 },
            ],
        };
        const mark = authorMarks(authors([{ from: 1, to: 1, by: both }]), null, SWARM).get(1);
        expect(mark?.label).toBe(
            "While several spawns were at work: Fix the redirect loop, molt 3: Keep the next page; Spawn 3, molt 1: (no words)",
        );
    });

    it("keeps a session's colour for a turn the list leaves out", () => {
        const mark = authorMarks(
            authors([
                { from: 1, to: 1, by: { kind: "turns", turns: [{ session: 2, message: 4 }] } },
            ]),
            null,
            WORDS,
        ).get(1);
        expect(mark?.colours).toEqual(["purple"]);
        expect(mark?.label).toBe("Session 2, turn 5: (no words)");
    });

    it("marks nothing for a file with no runs", () => {
        expect(authorMarks(authors([]), null, WORDS).size).toBe(0);
    });
});
