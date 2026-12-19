import { describe, expect, it } from "vitest";
import { CLAUDE_MODELS } from "./api/mockAgents";
import type { Guide, GuideStop } from "./api/types";
import { parseDiff, splitDiff } from "./diff";
import {
    cutDiff,
    guideModelFor,
    guideOutOfDate,
    guideSteps,
    kindSaid,
    placeSaid,
    readAgainFor,
    stepTitle,
    stepWithin,
    stopFiles,
    stopMessage,
    writerSaid,
    writtenMoment,
} from "./guide";
import { lineKeys } from "./reviewing";

/** Twenty lines, two changes: old 6 into new 6 and 7, old 15 into new 16. */
const LONG = [
    "diff --git a/src/a.ts b/src/a.ts",
    "index 1111111..2222222 100644",
    "--- a/src/a.ts",
    "+++ b/src/a.ts",
    "@@ -1,20 +1,21 @@ function top() {",
    ...[1, 2, 3, 4, 5].map((n) => ` l${n}`),
    "-old6",
    "+new6",
    "+new7",
    ...[7, 8, 9, 10, 11, 12, 13, 14].map((n) => ` l${n}`),
    "-old15",
    "+new16",
    ...[16, 17, 18, 19, 20].map((n) => ` l${n}`),
].join("\n");

const NEW_FILE = [
    "diff --git a/test/b.test.ts b/test/b.test.ts",
    "new file mode 100644",
    "index 0000000..3333333",
    "--- /dev/null",
    "+++ b/test/b.test.ts",
    "@@ -0,0 +1,3 @@",
    "+one",
    "+two",
    "+three",
    "\\ No newline at end of file",
].join("\n");

const BINARY = [
    "diff --git a/logo.png b/logo.png",
    "index 4444444..5555555 100644",
    "Binary files a/logo.png and b/logo.png differ",
].join("\n");

/** The line numbers of what a diff shows, as `+12` for new line 12 and `-6` for old line 6. */
function numbers(text: string): string[] {
    return parseDiff(text).flatMap((line) => {
        if (line.kind === "added" || line.kind === "context") {
            return [`+${line.newLine}`];
        }
        return line.kind === "removed" ? [`-${line.oldLine}`] : [];
    });
}

function stop(change: Partial<GuideStop> = {}): GuideStop {
    return {
        title: "Where it starts",
        why: "Read this first.",
        look_closely: false,
        places: [],
        ...change,
    };
}

function guide(change: Partial<Guide> = {}): Guide {
    return {
        number: 433,
        head: "c0ffee0433",
        written_at: "2026-12-05 09:30:00",
        writer: { agent: "claude", model: "sonnet" },
        stops: [stop(), stop({ title: "Then", look_closely: true })],
        mechanical: [],
        not_covered: [],
        unread: [],
        cut: null,
        ...change,
    };
}

describe("guideSteps", () => {
    it("is the stops alone when everything is covered and nothing is mechanical", () => {
        const steps = guideSteps(guide());
        expect(steps.map((step) => step.kind)).toEqual(["stop", "stop"]);
        expect(steps.map((step) => stepTitle(step, 2))).toEqual(["Stop 1 of 2", "Stop 2 of 2"]);
    });

    it("ends with the mechanical changes, then what is not covered, read before unread", () => {
        const steps = guideSteps(
            guide({
                mechanical: [{ kind: "lockfile", files: ["pnpm-lock.yaml"] }],
                not_covered: ["docs/a.md"],
                unread: ["big.json"],
                cut: "2 files did not fit",
            }),
        );
        expect(steps.map((step) => stepTitle(step, 2))).toEqual([
            "Stop 1 of 2",
            "Stop 2 of 2",
            "Mechanical changes",
            "Not covered",
        ]);
        expect(steps[3]).toEqual({
            kind: "not_covered",
            files: [
                { path: "docs/a.md", unread: false },
                { path: "big.json", unread: true },
            ],
            cut: "2 files did not fit",
        });
    });

    it("has a Not covered step for files that did not fit alone", () => {
        const steps = guideSteps(guide({ unread: ["big.json"] }));
        expect(steps.at(-1)?.kind).toBe("not_covered");
    });

    it("keeps a step inside the guide", () => {
        expect(stepWithin(5, 3)).toBe(2);
        expect(stepWithin(-1, 3)).toBe(0);
        expect(stepWithin(4, 0)).toBe(0);
    });
});

describe("what the tab says of a guide", () => {
    it("names the kinds of mechanical change", () => {
        expect(kindSaid("lockfile")).toBe("Lockfiles");
        expect(kindSaid("rename")).toBe("Renamed");
    });

    it("is out of date once the head moved", () => {
        expect(guideOutOfDate(guide(), "c0ffee0433")).toBe(false);
        expect(guideOutOfDate(guide(), "5ca1ab1e")).toBe(true);
    });

    it("has the pull request read again, once, for a guide on another head", () => {
        const none = new Set<string>();
        // Written on the head shown: nothing to read.
        expect(readAgainFor(guide(), "c0ffee0433", none)).toBe(false);
        expect(readAgainFor(null, "c0ffee0433", none)).toBe(false);
        // On another, which may be newer: read once for that head.
        expect(readAgainFor(guide({ head: "5ca1ab1e" }), "c0ffee0433", none)).toBe(true);
        const read = new Set(["5ca1ab1e"]);
        // Still on another after that reading: an older head, out of date, and no more reading.
        expect(readAgainFor(guide({ head: "5ca1ab1e" }), "c0ffee0433", read)).toBe(false);
        // A guide on yet another head is read for once more.
        expect(readAgainFor(guide({ head: "beefcafe" }), "c0ffee0433", read)).toBe(true);
    });

    it("starts Claude Code on Sonnet, and any other agent on its own default", () => {
        expect(guideModelFor("claude")).toBe("sonnet");
        expect(guideModelFor("codex")).toBe("");
        expect(guideModelFor("opencode")).toBe("");
    });

    it("names who wrote it", () => {
        expect(writerSaid({ agent: "claude", model: "sonnet" }, "Claude Code", CLAUDE_MODELS)).toBe(
            "Claude Code on Sonnet 5.5",
        );
        expect(writerSaid({ agent: "codex", model: null }, "Codex", CLAUDE_MODELS)).toBe("Codex");
        // A model the list does not hold, as it is.
        const none = { default: null, models: [] };
        expect(writerSaid({ agent: "codex", model: "gpt-mini" }, "Codex", none)).toBe(
            "Codex on gpt-mini",
        );
    });

    it("reads when it was written, as the store writes times, in UTC", () => {
        expect(writtenMoment("2026-12-05 09:30:00")).toBe(Date.UTC(2026, 11, 5, 9, 30) / 1000);
        expect(writtenMoment("2026-12-05T09:30:00Z")).toBe(Date.UTC(2026, 11, 5, 9, 30) / 1000);
        expect(writtenMoment("1764927000")).toBe(1764927000);
        expect(writtenMoment("yesterday")).toBeNull();
    });
});

describe("stopFiles", () => {
    it("names each file once, with every range it is named with", () => {
        const files = stopFiles(
            stop({
                places: [
                    { path: "src/a.ts", lines: { from: 6, to: 7 } },
                    { path: "test/b.test.ts", lines: null },
                    { path: "src/a.ts", lines: { from: 16, to: 16 } },
                ],
            }),
        );
        expect(files).toEqual([
            {
                path: "src/a.ts",
                ranges: [
                    { from: 6, to: 7 },
                    { from: 16, to: 16 },
                ],
            },
            { path: "test/b.test.ts", ranges: null },
        ]);
        expect(files.map(placeSaid)).toEqual(["src/a.ts:6-7, 16", "test/b.test.ts"]);
    });

    it("shows a file whole once any place names it without lines", () => {
        const files = stopFiles(
            stop({
                places: [
                    { path: "src/a.ts", lines: { from: 6, to: 7 } },
                    { path: "src/a.ts", lines: null },
                    { path: "src/a.ts", lines: { from: 16, to: 16 } },
                ],
            }),
        );
        expect(files).toEqual([{ path: "src/a.ts", ranges: null }]);
    });
});

describe("cutDiff", () => {
    it("is the whole diff without ranges, or with none the diff holds", () => {
        expect(cutDiff(LONG, null)).toBe(LONG);
        expect(cutDiff(LONG, [])).toBe(LONG);
        expect(cutDiff(LONG, [{ from: 100, to: 120 }])).toBe(LONG);
        expect(cutDiff(BINARY, [{ from: 1, to: 2 }])).toBe(BINARY);
    });

    it("keeps the lines in range and three around them, under a header that numbers them", () => {
        const cut = cutDiff(LONG, [{ from: 6, to: 7 }]);
        expect(cut.split("\n").slice(0, 5)).toEqual([
            "diff --git a/src/a.ts b/src/a.ts",
            "index 1111111..2222222 100644",
            "--- a/src/a.ts",
            "+++ b/src/a.ts",
            "@@ -3,7 +3,8 @@",
        ]);
        expect(numbers(cut)).toEqual(["+3", "+4", "+5", "-6", "+6", "+7", "+8", "+9", "+10"]);
    });

    it("gives each stretch a header of its own, and the function's name only to the first", () => {
        const cut = cutDiff(LONG, [
            { from: 1, to: 1 },
            { from: 16, to: 16 },
        ]);
        const headers = cut.split("\n").filter((line) => line.startsWith("@@"));
        expect(headers).toEqual(["@@ -1,4 +1,4 @@ function top() {", "@@ -12,7 +13,7 @@"]);
        expect(numbers(cut)).toEqual([
            ...["+1", "+2", "+3", "+4"],
            ...["+13", "+14", "+15", "-15", "+16", "+17", "+18", "+19"],
        ]);
    });

    it("keeps every line where it was, so a comment on it keeps its place", () => {
        const whole = lineKeys("src/a.ts", LONG);
        const cut = lineKeys("src/a.ts", cutDiff(LONG, [{ from: 16, to: 16 }]));
        expect(cut.size).toBeGreaterThan(0);
        expect([...cut].every((key) => whole.has(key))).toBe(true);
    });

    it("keeps a removed line with what took its place, and a note with its line", () => {
        expect(numbers(cutDiff(LONG, [{ from: 16, to: 16 }]))).toContain("-15");
        const cut = cutDiff(NEW_FILE, [{ from: 3, to: 3 }]);
        expect(cut).toContain("@@ -0,0 +1,3 @@");
        expect(cut.endsWith("\\ No newline at end of file")).toBe(true);
    });
});

describe("stopMessage", () => {
    const pull = {
        number: 433,
        title: "Cart: keep the discount",
        url: "https://github.com/example/storefront/pull/433",
    };
    const diffs = splitDiff(`${LONG}\n${NEW_FILE}\n${BINARY}\n`);

    it("names the stop, quotes what the guide says, and gives each place with its lines", () => {
        const message = stopMessage(
            pull,
            1,
            stop({
                title: "The discount",
                why: "Is a percent rounded?\n\nIt was not before.",
                look_closely: true,
                places: [
                    { path: "src/a.ts", lines: { from: 6, to: 7 } },
                    { path: "src/a.ts", lines: { from: 16, to: 16 } },
                    { path: "logo.png", lines: null },
                ],
            }),
            diffs,
        );
        expect(message).toBe(
            [
                "Stop 2 of the guide to Cart: keep the discount (pull request #433)",
                "https://github.com/example/storefront/pull/433",
                "",
                "An agent wrote a guide to this pull request from its diff. It says of this stop:",
                "> The discount",
                ">",
                "> Is a percent rounded?",
                ">",
                "> It was not before.",
                "",
                "It marks it Look closely: it needs a decision only a maintainer can make.",
                "",
                "src/a.ts:6-7, 16",
                "    -old6",
                "    +new6",
                "    +new7",
                "    …",
                "    -old15",
                "    +new16",
                "",
                "logo.png",
                "    (a binary file: no lines to show)",
            ].join("\n"),
        );
    });

    it("is the stop's own words alone when the core dropped every place it named", () => {
        const message = stopMessage(pull, 0, stop({ title: "Nothing else", places: [] }), diffs);
        expect(message.split("\n").slice(-3)).toEqual([
            "> Nothing else",
            ">",
            "> Read this first.",
        ]);
        expect(stopFiles(stop({ places: [] }))).toEqual([]);
    });

    it("names a place of one line by that line", () => {
        const message = stopMessage(
            pull,
            0,
            stop({ places: [{ path: "src/a.ts", lines: { from: 16, to: 16 } }] }),
            diffs,
        );
        expect(message.split("\n").slice(-3)).toEqual(["src/a.ts:16", "    -old15", "    +new16"]);
    });

    it("gives a whole file's lines, and says where its diff is not there", () => {
        const message = stopMessage(
            pull,
            0,
            stop({
                places: [
                    { path: "test/b.test.ts", lines: null },
                    { path: "gone.ts", lines: null },
                ],
            }),
            diffs,
        );
        expect(message.split("\n").slice(-7)).toEqual([
            "test/b.test.ts",
            "    +one",
            "    +two",
            "    +three",
            "",
            "gone.ts",
            "    (its diff is not in the pull request as read)",
        ]);
    });

    it("holds at most so many lines of a place, and says how many more there are", () => {
        const many = [
            "diff --git a/big.ts b/big.ts",
            "--- a/big.ts",
            "+++ b/big.ts",
            "@@ -0,0 +1,200 @@",
            ...Array.from({ length: 200 }, (_, at) => `+line ${at + 1}`),
        ].join("\n");
        const message = stopMessage(
            pull,
            0,
            stop({ places: [{ path: "big.ts", lines: null }] }),
            splitDiff(many),
        );
        expect(message.split("\n").at(-1)).toBe("    (80 more lines, in the pull request's diff)");
    });
});
