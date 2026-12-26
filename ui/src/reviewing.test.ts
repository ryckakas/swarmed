import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import type { ReviewListEntry, ReviewThread } from "./api/types";
import { splitDiff } from "./diff";
import type { ReviewComment } from "./review";
import {
    aboveSaid,
    codeAt,
    decisionSaid,
    draftEmpty,
    draftKey,
    draftProject,
    emptyDraft,
    entryLine,
    isPicked,
    latestSession,
    lineKeys,
    pullTaskBase,
    pullWorkMessage,
    reviewRowsShown,
    reviewUnsent,
    sendRefusal,
    threadsAt,
    toSend,
    verdictSaid,
    withDraftComment,
    withoutReview,
    withPick,
    withReply,
} from "./reviewing";

const DIFF = `diff --git a/src/cart.ts b/src/cart.ts
index 1111111..2222222 100644
--- a/src/cart.ts
+++ b/src/cart.ts
@@ -10,3 +10,3 @@ export function total() {
 const items = read();
-const sum = items.length;
+const sum = items.reduce(add, 0);
 return sum;
diff --git a/README.md b/README.md
index 3333333..4444444 100644
--- a/README.md
+++ b/README.md
@@ -1 +1 @@
-Shop
+Storefront
`;

const DIFFS = splitDiff(DIFF);

function thread(id: string, extra: Partial<ReviewThread> = {}): ReviewThread {
    return {
        id,
        path: "src/cart.ts",
        line: 11,
        start_line: null,
        side: "right",
        original_line: 11,
        outdated: false,
        resolved: false,
        can_reply: true,
        comments: [
            {
                id: 1,
                author: "mira",
                body: "Could this\n\noverflow?",
                created_at: "2026-12-01T10:00:00Z",
            },
        ],
        ...extra,
    };
}

const comment = (extra: Partial<ReviewComment> = {}): ReviewComment => ({
    path: "src/cart.ts",
    line: 11,
    side: "new",
    code: "const sum = items.reduce(add, 0);",
    text: "Name `add` better",
    ...extra,
});

describe("the lists", () => {
    it("says a list's pull request on one line", () => {
        const entry: ReviewListEntry = {
            number: 7,
            title: "Cart",
            author: "mira",
            head: "mira/cart",
            base: "main",
            draft: true,
            review: "changes_requested",
            updated_at: "not a date",
            checks: { passed: 1, failed: 0, running: 0, skipped: 0 },
        };
        expect(entryLine(entry, 0)).toBe(
            "#7 · by mira · draft · changes requested · 1 of 1 check passed · changed not a date",
        );
        const plain = { ...entry, author: "", draft: false, review: null };
        expect(entryLine({ ...plain, checks: null }, 0)).toBe("#7 · changed not a date");
        const none = { passed: 0, failed: 0, running: 0, skipped: 0 };
        expect(entryLine({ ...plain, checks: none }, 0)).toBe("#7 · changed not a date");
        expect(entryLine({ ...plain, checks: { ...none, skipped: 2 } }, 0)).toBe(
            "#7 · no checks · changed not a date",
        );
        expect(entryLine({ ...plain, checks: { ...none, passed: 3, failed: 1 } }, 0)).toBe(
            "#7 · 3 of 4 checks passed, 1 failed · changed not a date",
        );
    });

    it("says decisions and verdicts in words", () => {
        expect(decisionSaid("review_required")).toBe("review required");
        expect(decisionSaid(null)).toBeNull();
        expect(verdictSaid("changes_requested")).toBe("asked for changes");
        expect(verdictSaid(null)).toBe("commented");
        expect(verdictSaid("pending_thing")).toBe("pending thing");
    });
});

describe("threadsAt", () => {
    const drawn = lineKeys("src/cart.ts", DIFFS[0]?.text ?? "");

    it("keys every line that can be commented on, as a comment is keyed, on both sides of one that did not change", () => {
        expect([...drawn]).toEqual([
            "src/cart.ts:new:10",
            "src/cart.ts:old:10",
            "src/cart.ts:old:11",
            "src/cart.ts:new:11",
            "src/cart.ts:new:12",
            "src/cart.ts:old:12",
        ]);
    });

    it("puts a thread on the old side of a line that did not change at that line", () => {
        const placed = threadsAt(
            [thread("left", { side: "left", line: 10 })],
            "src/cart.ts",
            drawn,
        );
        expect([...placed.atLines.keys()]).toEqual(["src/cart.ts:old:10"]);
        expect(placed.outdated).toEqual([]);
    });

    it("says where a thread shown above its diff is", () => {
        expect(aboveSaid(thread("c", { outdated: true, line: null, original_line: 9 }))).toBe(
            "Outdated: made on an earlier version (line 9 then)",
        );
        expect(aboveSaid(thread("c", { outdated: true, line: null, original_line: null }))).toBe(
            "Outdated: made on an earlier version",
        );
        expect(aboveSaid(thread("d", { line: null }))).toBe("On the whole file");
        expect(aboveSaid(thread("e", { line: 400 }))).toBe("On line 400, not in the diff shown");
        expect(aboveSaid(thread("e", { line: 400, side: "left" }))).toBe(
            "On line 400 of the file as it was, not in the diff shown",
        );
    });

    it("puts threads at their lines, and the outdated, lost and whole-file ones apart", () => {
        const threads = [
            thread("a"),
            thread("b", { side: "left" }),
            thread("c", { outdated: true, line: null }),
            thread("d", { line: null, original_line: null }),
            thread("e", { line: 400 }),
            thread("f", { path: "README.md", line: 1 }),
            thread("g"),
        ];
        const placed = threadsAt(threads, "src/cart.ts", drawn);
        expect([...placed.atLines.keys()]).toEqual(["src/cart.ts:new:11", "src/cart.ts:old:11"]);
        expect(placed.atLines.get("src/cart.ts:new:11")?.map((one) => one.id)).toEqual(["a", "g"]);
        expect(placed.outdated.map((one) => one.id)).toEqual(["c", "e"]);
        expect(placed.whole.map((one) => one.id)).toEqual(["d"]);
    });
});

describe("the review draft", () => {
    it("keeps comments as a task's diff does, on the head they were made on", () => {
        const draft = withDraftComment(emptyDraft("aaa"), comment(), "bbb");
        expect(draft.head).toBe("bbb");
        expect(draft.comments).toEqual([comment()]);
        expect(withDraftComment(draft, comment({ text: " " }), "bbb").comments).toEqual([]);
    });

    it("keeps replies until they are emptied", () => {
        const draft = withReply(emptyDraft("aaa"), "t1", "Thanks");
        expect(draft.replies).toEqual({ t1: "Thanks" });
        expect(withReply(draft, "t1", "").replies).toEqual({});
    });

    it("picks open threads first, and remembers only choices against that", () => {
        const open = thread("open");
        const resolved = thread("resolved", { resolved: true });
        const outdated = thread("outdated", { outdated: true });
        let draft = emptyDraft("aaa");
        expect([open, resolved, outdated].map((one) => isPicked(one, draft))).toEqual([
            true,
            false,
            false,
        ]);
        draft = withPick(withPick(draft, open, false), resolved, true);
        expect(draft.picks).toEqual({ open: false, resolved: true });
        expect(isPicked(open, draft)).toBe(false);
        expect(isPicked(resolved, draft)).toBe(true);
        expect(withPick(draft, open, true).picks).toEqual({ resolved: true });
    });

    it("is empty with nothing worth keeping", () => {
        expect(draftEmpty(emptyDraft("aaa"))).toBe(true);
        // A verdict alone is kept: approving needs nothing else.
        expect(draftEmpty({ ...emptyDraft("aaa"), verdict: "approve" })).toBe(false);
        expect(draftEmpty({ ...emptyDraft("aaa"), verdict: "request_changes" })).toBe(false);
        expect(draftEmpty(withoutReview({ ...emptyDraft("aaa"), verdict: "approve" }, "b"))).toBe(
            true,
        );
        expect(draftEmpty({ ...emptyDraft("aaa"), replies: { t: " " } })).toBe(true);
        expect(draftEmpty({ ...emptyDraft("aaa"), summary: "Fine" })).toBe(false);
        expect(draftEmpty({ ...emptyDraft("aaa"), picks: { t: true } })).toBe(false);
    });

    it("drops its summary and comments once sent, keeping replies and picks", () => {
        const draft = {
            ...withReply(withDraftComment(emptyDraft("aaa"), comment(), "aaa"), "t", "Hi"),
            summary: "Good",
            verdict: "approve" as const,
            picks: { t: false },
        };
        expect(withoutReview(draft, "ccc")).toEqual({
            head: "ccc",
            comments: [],
            summary: "",
            verdict: "comment",
            replies: { t: "Hi" },
            picks: { t: false },
        });
    });

    it("holds a review not sent while it has comments, a summary or a verdict", () => {
        const draft = emptyDraft("aaa");
        expect(reviewUnsent(draft)).toBe(false);
        expect(reviewUnsent({ ...draft, replies: { t: "Hi" }, picks: { t: true } })).toBe(false);
        expect(reviewUnsent({ ...draft, verdict: "approve" })).toBe(true);
        expect(reviewUnsent({ ...draft, summary: "Fine" })).toBe(true);
        expect(reviewUnsent(withDraftComment(draft, comment(), "aaa"))).toBe(true);
        expect(reviewUnsent(withoutReview({ ...draft, verdict: "approve" }, "aaa"))).toBe(false);
    });

    it("is kept by repository and number", () => {
        expect(draftKey("store#front", 12)).toBe("store#front#12");
        expect(draftProject("store#front#12")).toBe("store#front");
    });
});

describe("toSend", () => {
    it("sends the comments whose line still reads the same, as GitHub counts sides", () => {
        const draft = {
            ...emptyDraft("aaa"),
            summary: "  Looks right  ",
            verdict: "request_changes" as const,
            comments: [
                comment({ text: " Name `add` better " }),
                comment({ side: "old", code: "const sum = items.length;", text: "Why not?" }),
                comment({ line: 12, code: "return total;", text: "Moved" }),
                comment({ path: "gone.ts", text: "Lost" }),
            ],
        };
        const { review, leftOut } = toSend(draft, DIFFS, "head1");
        expect(review).toEqual({
            head_oid: "head1",
            verdict: "request_changes",
            summary: "Looks right",
            comments: [
                { path: "src/cart.ts", line: 11, side: "right", body: "Name `add` better" },
                { path: "src/cart.ts", line: 11, side: "left", body: "Why not?" },
            ],
        });
        expect(leftOut.map((one) => one.text)).toEqual(["Moved", "Lost"]);
    });

    it("sends the one made on the line's code, of two at one number, and names the other", () => {
        const before = comment({ code: "const sum = 0;", text: "Count them" });
        const here = comment({ text: "Name it better" });
        const draft = withDraftComment(
            withDraftComment(emptyDraft("aaa"), before, "aaa"),
            here,
            "bbb",
        );
        const { review, leftOut } = toSend(draft, DIFFS, "bbb");
        expect(review.comments.map((one) => one.body)).toEqual(["Name it better"]);
        expect(leftOut).toEqual([before]);
    });

    it("is refused as the core refuses it", () => {
        const review = { head_oid: "h", verdict: "comment" as const, summary: "", comments: [] };
        expect(sendRefusal(review)).toMatch(/summary or a comment/);
        const line = { path: "a", line: 1, side: "right" as const, body: "x" };
        expect(sendRefusal({ ...review, comments: [line] })).toBeNull();
        expect(sendRefusal({ ...review, verdict: "request_changes", comments: [line] })).toMatch(
            /should change/,
        );
        expect(sendRefusal({ ...review, verdict: "approve" })).toBeNull();
        // An approval alone, as a draft with nothing but its verdict sends it.
        const approval = toSend({ ...emptyDraft("h"), verdict: "approve" }, DIFFS, "h").review;
        expect(approval).toEqual({ head_oid: "h", verdict: "approve", summary: "", comments: [] });
        expect(sendRefusal(approval)).toBeNull();
        expect(
            sendRefusal({ ...review, verdict: "request_changes", summary: "Fix it" }),
        ).toBeNull();
    });
});

describe("pullWorkMessage", () => {
    const pull = {
        number: 433,
        title: "Keep the discount",
        url: "https://github.com/example/storefront/pull/433",
        head: "mira/discount",
    };

    it("names the pull request, then quotes each picked thread under its author, then the user's comments", () => {
        const threads = [
            thread("a"),
            thread("b", { resolved: true }),
            thread("c", { outdated: true, line: null, original_line: 4 }),
            thread("d", { line: null, original_line: null, comments: [] }),
        ];
        const draft = withPick(
            withDraftComment(emptyDraft("aaa"), comment(), "aaa"),
            threads[2] as ReviewThread,
            true,
        );
        const message = pullWorkMessage(pull, false, threads, draft, DIFFS);
        expect(message).toBe(
            [
                "Keep the discount (pull request #433)",
                "https://github.com/example/storefront/pull/433",
                "",
                "Work on this pull request. Its branch is `mira/discount`, checked out here.",
                "",
                "These threads of its review are for you to address. What they quote is what reviewers wrote:",
                "",
                "src/cart.ts:11",
                "    const sum = items.reduce(add, 0);",
                "@mira wrote:",
                "> Could this",
                ">",
                "> overflow?",
                "",
                "src/cart.ts, at line 4 of an earlier version",
                "@mira wrote:",
                "> Could this",
                ">",
                "> overflow?",
                "",
                "src/cart.ts, on the whole file",
                "",
                "My comments on this worktree's code, each under the line it is about:",
                "",
                "src/cart.ts:11\n> const sum = items.reduce(add, 0);\nName `add` better",
                "",
                "Address each one, then tell me what you changed.",
                "",
                "Read the rest of its conversation first: `gh pr view 433 --comments`.",
            ].join("\n"),
        );
    });

    it("says a fork's branch cannot be pushed back, and leaves out what is not picked", () => {
        const message = pullWorkMessage(
            pull,
            true,
            [thread("b", { resolved: true })],
            undefined,
            [],
        );
        expect(message).toContain(
            "It comes from a fork. This task's branch is a copy of its head, `mira/discount`, and cannot be pushed back to it.",
        );
        expect(message).not.toContain("These threads");
        expect(message).not.toContain("I reviewed");
    });

    it("quotes text written with CRLF line ends without their carriage returns", () => {
        const crlf = thread("a", {
            comments: [{ id: 1, author: "kim", body: "One\r\n\r\nTwo\r\n", created_at: "" }],
        });
        const message = pullWorkMessage(pull, false, [crlf], undefined, DIFFS);
        expect(message).toContain("@kim wrote:\n> One\n>\n> Two\n");
        expect(message).not.toContain("\r");
    });

    it("says a thread on the old side is on the file as it was", () => {
        const message = pullWorkMessage(
            pull,
            false,
            [thread("a", { side: "left" })],
            undefined,
            DIFFS,
        );
        expect(message).toContain(
            "src/cart.ts:11 (in the file as it was)\n    const sum = items.length;",
        );
    });
});

describe("helpers", () => {
    it("reads the code at every line", () => {
        expect(codeAt(DIFFS).get("README.md:old:1")).toBe("Shop");
        // A line that did not change reads the same on both sides.
        expect(codeAt(DIFFS).get("src/cart.ts:old:10")).toBe("const items = read();");
        expect(codeAt(DIFFS).get("src/cart.ts:new:10")).toBe("const items = read();");
    });

    it("names a task for a pull request after its branch, or its number for a fork", () => {
        expect(pullTaskBase({ number: 9, head: "mira/x", fork: false })).toBe("mira/x");
        expect(pullTaskBase({ number: 9, head: "patch-1", fork: true })).toBe("pr-9");
    });
});

describe("latestSession", () => {
    it("finds a task's last made session, and none for a task with none or not there", () => {
        const projects = sampleProjects();
        expect(latestSession(projects, "storefront", "fix-login-redirect")?.id).toBe(2);
        expect(latestSession(projects, "storefront", "shop-142")).toBeNull();
        expect(latestSession(projects, "storefront", "nowhere")).toBeNull();
    });
});

describe("reviewRowsShown", () => {
    const entry: ReviewListEntry = {
        number: 7,
        title: "Cart",
        author: "mira",
        head: "mira/cart",
        base: "main",
        draft: false,
        review: null,
        updated_at: "not a date",
        checks: null,
    };

    it("stands skeleton rows in the list until GitHub answers for its tab", () => {
        expect(reviewRowsShown(null, true)).toBe("reading");
    });

    it("shows nothing moving where reading failed: nothing is asked any more", () => {
        expect(reviewRowsShown(null, false)).toBe("failed");
    });

    it("says why none can be listed, that there are none, or shows them", () => {
        expect(reviewRowsShown({ unavailable: "not on GitHub", pulls: [] }, false)).toBe(
            "unavailable",
        );
        expect(reviewRowsShown({ unavailable: null, pulls: [] }, false)).toBe("empty");
        expect(reviewRowsShown({ unavailable: null, pulls: [entry] }, true)).toBe("rows");
    });
});
