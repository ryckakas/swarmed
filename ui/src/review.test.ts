import { describe, expect, it } from "vitest";
import { parseDiff } from "./diff";
import {
    asMaybeSent,
    boxHolds,
    commentKey,
    commentsByPlace,
    commentsOn,
    diffComment,
    madeOn,
    onceNotSent,
    onceSent,
    type ReviewComment,
    reviewMessage,
    withComment,
    withCommentsBack,
} from "./review";

const comment = (path: string, line: number, text: string, more = {}): ReviewComment => ({
    path,
    line,
    side: "new",
    code: `  line ${line}  `,
    text,
    ...more,
});

describe("madeOn", () => {
    it("shows a comment only on the line it was made on", () => {
        const made = comment("a.ts", 3, "why?");
        expect(madeOn(made, "  line 3  ")).toBe(made);
        // The same place in another diff of the file, where other code stands.
        expect(madeOn(made, "something else")).toBeUndefined();
        expect(madeOn(undefined, "  line 3  ")).toBeUndefined();
    });
});

describe("withComment", () => {
    it("adds a comment, and replaces the one on the same line", () => {
        const one = withComment([], comment("a.ts", 3, "why?"));
        expect(one).toHaveLength(1);
        const changed = withComment(one, comment("a.ts", 3, "why not?"));
        expect(changed.map((c) => c.text)).toEqual(["why not?"]);
    });

    it("takes a comment away when its text is emptied", () => {
        const one = withComment([], comment("a.ts", 3, "why?"));
        expect(withComment(one, comment("a.ts", 3, "  "))).toEqual([]);
    });

    it("tells the old side of a line from the new one", () => {
        const both = withComment(
            withComment([], comment("a.ts", 3, "new")),
            comment("a.ts", 3, "old", { side: "old" }),
        );
        expect(both).toHaveLength(2);
        expect(commentKey(both[0] as ReviewComment)).not.toBe(commentKey(both[1] as ReviewComment));
    });

    it("keeps one made at the same place on other code, which is not on screen then", () => {
        const before = comment("a.ts", 3, "why?");
        const both = withComment([before], comment("a.ts", 3, "h", { code: "changed since" }));
        expect(both.map((c) => c.text)).toEqual(["why?", "h"]);
        const [placed] = commentsByPlace(both).values();
        expect(placed?.filter((one) => madeOn(one, before.code))).toEqual([before]);
        expect(reviewMessage(both)).toContain("a.ts:3\n> line 3\nwhy?");
        expect(reviewMessage(both)).toContain("a.ts:3\n> changed since\nh");
    });

    it("takes away only the one made on that code when its text is emptied", () => {
        const before = comment("a.ts", 3, "why?");
        const since = comment("a.ts", 3, "h", { code: "changed since" });
        expect(withComment([before, since], { ...since, text: "" })).toEqual([before]);
        expect(withComment([before, since], { ...before, text: "" })).toEqual([since]);
    });
});

describe("a comment the agent may have already", () => {
    const lost = comment("a.ts", 3, "why?", { maybeSent: true });

    it("stays marked so as its words change, and is no more once they are emptied", () => {
        const changed = withComment([lost], comment("a.ts", 3, "why not?"));
        expect(changed).toEqual([{ ...lost, text: "why not?" }]);
        expect(withComment(changed, comment("a.ts", 3, ""))).toEqual([]);
        // Written anew on the line after that, it is another, which nobody has.
        expect(withComment([], comment("a.ts", 3, "why?"))[0]?.maybeSent).toBeUndefined();
    });

    it("marks no other, on other code at its place neither", () => {
        const other = comment("a.ts", 3, "h", { code: "changed since" });
        expect(withComment([lost], other)).toEqual([lost, other]);
    });

    it("stays marked as it is joined with what was written on its line since, or comes back twice", () => {
        const since = comment("a.ts", 3, "tell me");
        const joined = [{ ...lost, text: "why?\n\ntell me" }];
        expect(withCommentsBack([since], [lost])).toEqual(joined);
        expect(withCommentsBack([], joined)).toEqual(joined);
    });

    it("is told to the agent as any other", () => {
        expect(reviewMessage([lost])).toBe(reviewMessage([comment("a.ts", 3, "why?")]));
    });
});

describe("comments that may have been sent", () => {
    const sent = [comment("a.ts", 3, "why?"), comment("b.ts", 1, "rename")];
    const back = asMaybeSent(sent);

    it("go once they were, but for one that was changed since", () => {
        expect(back.every(({ maybeSent }) => maybeSent)).toBe(true);
        expect(onceSent(back, sent)).toEqual([]);
        const changed = comment("a.ts", 3, "why so?");
        const other = comment("a.ts", 9, "why?");
        expect(onceSent([changed, other, ...back.slice(1)], sent)).toEqual([changed, other]);
    });

    it("are like any other once they were not, and leave those of another message marked", () => {
        const other = comment("c.ts", 1, "sent before", { maybeSent: true });
        expect(onceNotSent([...back, other], sent)).toEqual([...sent, other]);
    });
});

describe("withCommentsBack", () => {
    it("brings every comment back that could not be sent, beside those written meanwhile", () => {
        const sent = [comment("a.ts", 3, "why?"), comment("b.ts", 1, "rename")];
        const since = [comment("c.ts", 7, "and this")];
        const all = withCommentsBack(since, sent);
        expect(all.map((c) => c.text).sort()).toEqual(["and this", "rename", "why?"]);
        expect(withCommentsBack([], sent)).toEqual(sent);
    });

    it("puts what came back before what was written on the same line since", () => {
        const sent = [comment("a.ts", 3, "why?")];
        expect(withCommentsBack([comment("a.ts", 3, "tell me")], sent)).toEqual([
            comment("a.ts", 3, "why?\n\ntell me"),
        ]);
        const since = comment("a.ts", 3, "tell me", { code: "changed since" });
        const all = withCommentsBack([since], sent);
        expect(all).toHaveLength(2);
        expect(all).toEqual(expect.arrayContaining([since, ...sent]));
    });

    it("quotes no line that either of the two leaves out", () => {
        const open = comment(".env", 1, "one");
        const hidden = comment(".env", 1, "two", { unquoted: true });
        for (const [now, back] of [
            [open, hidden],
            [hidden, open],
        ] as const) {
            expect(withCommentsBack([now], [back])[0]?.unquoted).toBe(true);
        }
    });
});

describe("a comment on a line of a diff", () => {
    const [hunk, removed, added] = parseDiff("@@ -4,1 +4,1 @@\n-A=1\n+A=2\n");
    if (!(hunk && removed && added)) {
        throw new Error("the diff has three lines");
    }

    it("stands where its line does, on the old side for a removed one", () => {
        const made = diffComment("a.ts", removed, "why?", false);
        expect(made).toEqual({ path: "a.ts", line: 4, side: "old", code: "A=1", text: "why?" });
        expect(diffComment("a.ts", added, "", false)).toMatchObject({ side: "new", code: "A=2" });
        expect(diffComment("a.ts", hunk, "why?", false)).toBeNull();
    });

    it("goes without the line where git ignores the file now", () => {
        const made = diffComment(".env", removed, "Rotate it.", true);
        expect(made?.unquoted).toBe(true);
        expect(reviewMessage(made ? [made] : [])).not.toContain("A=1");
    });

    it("is found again by its file", () => {
        const [one, other] = [comment("a.ts", 3, "x"), comment("b.ts", 3, "y")];
        expect(commentsOn([one, other], "b.ts")).toEqual([other]);
        expect(commentsOn(undefined, "b.ts")).toEqual([]);
    });
});

describe("the box a comment is written in", () => {
    it("holds the comment itself, whatever was typed there before", () => {
        expect(boxHolds("why?", "")).toEqual({ text: "why?", gone: false });
        expect(boxHolds("came back\n\nwhy?", "why?").text).toBe("came back\n\nwhy?");
    });

    it("keeps the blanks someone begins with, or is left with", () => {
        expect(boxHolds("", " \n")).toEqual({ text: " \n", gone: false });
        expect(boxHolds("", "")).toEqual({ text: "", gone: false });
    });

    it("holds nothing of a comment that was sent or discarded, and closes", () => {
        expect(boxHolds("", "why?")).toEqual({ text: "", gone: true });
    });
});

describe("reviewMessage", () => {
    it("lists the comments by file and line, each under its code", () => {
        const message = reviewMessage([
            comment("b.ts", 9, "Rename this."),
            comment("a.ts", 12, "Handle null."),
            comment("a.ts", 4, "Why removed?", { side: "old" }),
        ]);
        const order = ["a.ts:4 (a line you removed)", "a.ts:12", "b.ts:9"].map((where) =>
            message.indexOf(where),
        );
        expect(order.every((at) => at >= 0)).toBe(true);
        expect([...order].sort((a, b) => a - b)).toEqual(order);
        expect(message).toContain("a.ts:12\n> line 12\nHandle null.");
        expect(message.endsWith("tell me what you changed.")).toBe(true);
    });

    it("leaves out the text of a line of a file git ignores", () => {
        const message = reviewMessage([
            comment(".env", 2, "Point it at staging.", {
                code: "DATABASE_URL=postgres://db.local",
                unquoted: true,
            }),
        ]);
        expect(message).toContain(
            ".env:2 (its text left out: git ignores this file)\nPoint it at staging.",
        );
        expect(message).not.toContain("postgres");
    });

    it("is nothing without comments", () => {
        expect(reviewMessage([])).toBe("");
    });
});
