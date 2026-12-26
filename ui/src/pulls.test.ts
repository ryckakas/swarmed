import { describe, expect, it } from "vitest";
import type { Check, Project, Pull, PullChange } from "./api/types";
import {
    checkNames,
    checkSaid,
    checksBar,
    checksMatching,
    checksSummary,
    conflicting,
    countsInOrder,
    failedRule,
    failureSaid,
    foldedPullSaid,
    groupedChecks,
    groupSaid,
    itemChecks,
    matrixJob,
    matrixLabels,
    offersSending,
    pullChangeSaid,
    pullMark,
    pullState,
    pullsOf,
    pullTone,
    pullTooltip,
    requiredSaid,
    requiredTag,
    reviewSaid,
    sendingSaid,
    withMessage,
} from "./pulls";
import { wordsFor } from "./wording";

const check = (
    name: string,
    outcome: Check["outcome"],
    url: string | null = null,
    required: boolean | null = null,
): Check => ({
    name,
    workflow: null,
    outcome,
    url,
    required,
});
const pull = (checks: Check[], more: Partial<Pull> = {}): Pull => ({
    number: 12,
    title: "Fix it",
    url: "https://github.com/o/r/pull/12",
    state: "open",
    draft: false,
    review: null,
    checks,
    conflicts: false,
    head: "0123456789abcdef",
    base: "main",
    auto_merge: null,
    merge_state: null,
    merged_at: null,
    ...more,
});

describe("pullTone", () => {
    it("lets one failure outweigh everything, and one running check the passed ones", () => {
        const passed = check("a", "passed");
        expect(pullTone(pull([passed, check("b", "running"), check("c", "failed")]))).toBe(
            "failed",
        );
        expect(pullTone(pull([passed, check("b", "running")]))).toBe("running");
        expect(pullTone(pull([passed, check("b", "skipped")]))).toBe("passed");
        expect(pullTone(pull([]))).toBe("none");
        expect(pullTone(pull([check("b", "skipped")]))).toBe("none");
    });
});

describe("reviewSaid", () => {
    it("says what the reviewers decided as a chip does, whatever GitHub's case", () => {
        expect(reviewSaid("review_required")).toBe("Review required");
        expect(reviewSaid("CHANGES_REQUESTED")).toBe("Changes requested");
        expect(reviewSaid("approved")).toBe("Approved");
    });
});

describe("failureSaid", () => {
    it("names the one check that failed, and counts them when more did", () => {
        expect(failureSaid([check("Unit tests", "failed")])).toBe("Unit tests failed");
        expect(failureSaid([check("a", "failed"), check("b", "failed")])).toBe("2 checks failed");
    });
});

describe("sending what holds a pull request back", () => {
    const words = wordsFor("plain");
    const failing = pull([check("Test", "failed")]);
    const conflicted = pull([check("Test", "passed")], { conflicts: true });
    const both = pull([check("Test", "failed")], { conflicts: true });

    it("counts a conflict only while the pull request is open", () => {
        expect(conflicting(conflicted)).toBe(true);
        expect(conflicting(failing)).toBe(false);
        expect(conflicting({ ...conflicted, state: "closed" })).toBe(false);
        expect(conflicting({ ...conflicted, state: "merged" })).toBe(false);
    });

    it("says what goes into the message box, and reads logs only for failed checks", () => {
        expect(sendingSaid(failing, words)).toEqual({
            title: "Puts the failed checks and the last lines of their logs into the message box, to read before sending to the agent",
            reading: "Reading the logs…",
        });
        expect(sendingSaid(conflicted, words)).toEqual({
            title: "Puts the conflict with its base, with how to merge the base in, into the message box, to read before sending to the agent",
            reading: "Reading the pull request…",
        });
        expect(sendingSaid(both, words).title).toBe(
            "Puts the failed checks, the last lines of their logs and the conflict with its base into the message box, to read before sending to the agent",
        );
    });

    it("is offered on a news line while what it says still holds, for that pull request", () => {
        const failed: PullChange = { kind: "checks_failed", checks: ["Test"] };
        const conflicts: PullChange = { kind: "conflicts" };
        expect(offersSending(failed, 12, failing)).toBe(true);
        expect(offersSending(conflicts, 12, failing)).toBe(false);
        expect(offersSending(conflicts, 12, conflicted)).toBe(true);
        expect(offersSending(failed, 12, conflicted)).toBe(false);
        // Another pull request on the branch now, or none: nothing to send from this line.
        expect(offersSending(conflicts, 11, conflicted)).toBe(false);
        expect(offersSending(conflicts, 12, null)).toBe(false);
        expect(offersSending({ kind: "merged" }, 12, both)).toBe(false);
        expect(offersSending(conflicts, 12, { ...conflicted, state: "closed" })).toBe(false);
    });
});

describe("checksBar", () => {
    it("cuts the bar from what passed to what was skipped, leaving out what none came to", () => {
        const checks = [
            check("a", "running"),
            check("b", "passed"),
            check("c", "skipped"),
            check("d", "passed"),
        ];
        expect(checksBar(checks)).toEqual([
            ["passed", 2],
            ["running", 1],
            ["skipped", 1],
        ]);
        expect(checksBar([])).toEqual([]);
    });
});

describe("pullMark", () => {
    it("marks a merged one merged whatever its checks, and an open one by its checks", () => {
        const failed = check("a", "failed");
        expect(pullMark(pull([failed], { state: "merged" }))).toBe("merged");
        expect(pullMark(pull([failed]))).toBe("failed");
        expect(pullMark(pull([check("a", "running")]))).toBe("running");
        expect(pullMark(pull([check("a", "passed")]))).toBe("passed");
    });

    it("marks nothing on a closed one, or on an open one with no checks that count", () => {
        expect(pullMark(pull([check("a", "passed")], { state: "closed" }))).toBeNull();
        expect(pullMark(pull([]))).toBeNull();
        expect(pullMark(pull([check("a", "skipped")]))).toBeNull();
    });
});

describe("a pull request folded to its number", () => {
    const [passed, failed, running] = [
        check("a", "passed"),
        check("b", "failed"),
        check("c", "running"),
    ];

    it("says how its checks stand, with the shape of the worst", () => {
        expect(foldedPullSaid(pull([passed, running]))).toEqual({
            outcome: "running",
            said: "1 of 2 checks passed, 1 running",
        });
        expect(foldedPullSaid(pull([passed, failed, running]))?.outcome).toBe("failed");
        expect(foldedPullSaid(pull([]))).toBeNull();
    });

    it("says a conflict with its base first, with checks or without", () => {
        expect(foldedPullSaid(pull([passed], { conflicts: true }))).toEqual({
            outcome: "failed",
            said: "Conflicts with its base, 1 of 1 check passed",
        });
        for (const none of [[], [check("a", "skipped")]]) {
            expect(foldedPullSaid(pull(none, { conflicts: true }))).toEqual({
                outcome: "failed",
                said: "Conflicts with its base",
            });
        }
    });

    it("says nothing of one that is merged or closed", () => {
        expect(foldedPullSaid(pull([failed], { state: "merged" }))).toBeNull();
        expect(foldedPullSaid(pull([], { state: "closed", conflicts: true }))).toBeNull();
    });
});

describe("checksSummary", () => {
    it("counts what passed, failed and still runs, and leaves skipped checks out", () => {
        const checks = [
            check("a", "passed"),
            check("b", "passed"),
            check("c", "failed"),
            check("d", "running"),
            check("e", "skipped"),
        ];
        expect(checksSummary(pull(checks))).toBe("2 of 4 checks passed, 1 failed, 1 running");
        expect(checksSummary(pull([check("a", "passed")]))).toBe("1 of 1 check passed");
        expect(checksSummary(pull([]))).toBe("no checks");
    });
});

describe("pullState and pullTooltip", () => {
    it("calls an open draft a draft, and a merged one merged whatever it was", () => {
        expect(pullState(pull([], { draft: true }))).toBe("draft");
        expect(pullState(pull([], { draft: true, state: "merged" }))).toBe("merged");
        expect(pullTooltip(pull([check("a", "passed")]))).toBe(
            "Pull request #12, open: 1 of 1 check passed. Click to open.",
        );
    });
    it("names the member's repository on a group task's row", () => {
        expect(pullTooltip(pull([]), wordsFor("plain"), "storefront")).toBe(
            "Pull request storefront#12, open: no checks. Click to open.",
        );
    });
});

describe("pullsOf", () => {
    it("takes each task's pull request from the tree, none as null", () => {
        const open = pull([]);
        const task = (id: number, taskPull: Pull | null) => ({ id, pull: taskPull });
        const projects = [
            { tasks: [task(1, open), task(2, null)] },
            { tasks: [task(3, null)] },
        ] as unknown as Project[];
        expect(pullsOf(projects)).toEqual({ 1: open, 2: null, 3: null });
    });
});

describe("pullChangeSaid", () => {
    it("says which checks failed, and who reviewed, in one line", () => {
        expect(pullChangeSaid(12, { kind: "checks_failed", checks: ["Test"] })).toBe(
            "A check failed on pull request #12: Test",
        );
        expect(pullChangeSaid(12, { kind: "checks_failed", checks: ["Test", "Lint"] })).toBe(
            "Checks failed on pull request #12: Test, Lint",
        );
        expect(pullChangeSaid(12, { kind: "commented", by: ["alice", "bob", "carol"] })).toBe(
            "alice, bob and carol commented on pull request #12",
        );
        expect(pullChangeSaid(12, { kind: "changes_requested", by: ["alice"] })).toBe(
            "alice asked for changes on pull request #12",
        );
        expect(pullChangeSaid(12, { kind: "merged" })).toBe("Pull request #12 was merged");
    });

    it("names the member's repository in a group task's session", () => {
        const failed = { kind: "checks_failed" as const, checks: ["Unit tests"] };
        expect(pullChangeSaid(421, failed, wordsFor("plain"), "storefront")).toBe(
            "A check failed on pull request storefront#421: Unit tests",
        );
        expect(pullChangeSaid(18, { kind: "merged" }, wordsFor("plain"), "fsum")).toBe(
            "Pull request fsum#18 was merged",
        );
    });

    it("says when its news stopped going to the agent unasked, and went again", () => {
        expect(pullChangeSaid(12, { kind: "fixes_paused", per_hour: 3 })).toBe(
            "Pull request #12's news went to the agent unasked 3 times in an hour: paused until resumed on its card",
        );
        expect(pullChangeSaid(12, { kind: "fixes_paused", per_hour: 1 }, wordsFor("colony"))).toBe(
            "Offering #12's news went to the species unasked once in an hour: paused until resumed on its card",
        );
        const alone = { kind: "fixes_paused" as const, per_hour: 3, without_you: true };
        expect(pullChangeSaid(12, alone)).toBe(
            "Pull request #12's news went to the agent unasked 3 times without a message from you: paused until you write in the task or resume it on its card",
        );
        expect(pullChangeSaid(12, { kind: "fixes_resumed" })).toBe(
            "Pull request #12's news goes to the agent unasked again",
        );
    });

    it("says why news due could not be sent to the agent", () => {
        const change = { kind: "fix_not_sent" as const, why: "the session is closed" };
        expect(pullChangeSaid(142, change)).toBe(
            "Could not send pull request #142's news to the agent: the session is closed",
        );
        expect(pullChangeSaid(142, change, wordsFor("colony"))).toBe(
            "Could not send offering #142's news to the species: the session is closed",
        );
    });
});

describe("withMessage", () => {
    it("puts the message after what was typed, or alone", () => {
        expect(withMessage("", "Fix it")).toBe("Fix it");
        expect(withMessage("  \n", "Fix it")).toBe("Fix it");
        expect(withMessage("Also this\n", "Fix it")).toBe("Also this\n\nFix it");
    });
});

describe("the list of checks", () => {
    const check = (
        name: string,
        outcome: Check["outcome"],
        workflow: string | null = null,
    ): Check => ({
        name,
        workflow,
        outcome,
        url: null,
        required: null,
    });
    const checks = [
        check("Lint", "passed"),
        check("Unit tests", "failed"),
        check("Browser tests", "running"),
        check("Deploy preview", "skipped"),
        check("E2E tests", "failed"),
    ];
    const names = (listed: Check[]) => listed.map((one) => one.name);

    it("lists what failed first, then what runs, each as GitHub ordered them", () => {
        const [group] = groupedChecks(checks);
        expect(names(group?.items.flatMap(itemChecks) ?? [])).toEqual([
            "Unit tests",
            "E2E tests",
            "Browser tests",
            "Lint",
            "Deploy preview",
        ]);
    });

    it("narrows to one outcome, and to names that hold what was typed, in GitHub's order", () => {
        expect(names(checksMatching(checks, "failed", ""))).toEqual(["Unit tests", "E2E tests"]);
        expect(names(checksMatching(checks, null, " TESTS "))).toEqual([
            "Unit tests",
            "Browser tests",
            "E2E tests",
        ]);
        expect(names(checksMatching(checks, "failed", "e2e"))).toEqual(["E2E tests"]);
        expect(checksMatching(checks, "passed", "deploy")).toEqual([]);
    });

    it("counts each outcome there is, in the order they are listed", () => {
        expect(countsInOrder(checks)).toEqual([
            ["failed", 2],
            ["running", 1],
            ["passed", 1],
            ["skipped", 1],
        ]);
        expect(countsInOrder([check("Lint", "passed")])).toEqual([["passed", 1]]);
    });

    it("finds a job by the name of its workflow, and by several words in any order", () => {
        const jobs = [
            check("chromium (1/2)", "passed", "E2E"),
            check("chromium (2/2)", "failed", "E2E"),
            check("chromium", "passed", "Visual tests"),
            check("Lint", "passed", "CI"),
        ];
        expect(names(checksMatching(jobs, null, "e2e"))).toEqual([
            "chromium (1/2)",
            "chromium (2/2)",
        ]);
        expect(names(checksMatching(jobs, null, "chromium e2e 1/2"))).toEqual(["chromium (1/2)"]);
        expect(names(checksMatching(jobs, null, "visual"))).toEqual(["chromium"]);
        expect(checksMatching(jobs, null, "e2e lint")).toEqual([]);
    });
});

describe("grouped checks", () => {
    const job = (name: string, outcome: Check["outcome"], workflow: string | null): Check => ({
        name,
        workflow,
        outcome,
        url: null,
        required: null,
    });
    const sample = [
        job("Lint", "passed", "CI"),
        job("Unit tests", "failed", "CI"),
        job("chromium (1/2)", "running", "E2E"),
        job("chromium (2/2)", "passed", "E2E"),
        job("Deploy preview", "skipped", null),
        ...["18", "20", "22"].flatMap((node) =>
            ["macos", "ubuntu"].map((system) =>
                job(`Build (${system}, node ${node})`, "passed", "CI"),
            ),
        ),
    ];

    it("reads a matrix job's name and values, and nothing else", () => {
        expect(matrixJob("Build (macos, node 18)")).toEqual({
            base: "Build",
            values: ["macos", "node 18"],
        });
        expect(matrixJob("chromium (1/2)")).toEqual({ base: "chromium", values: ["1/2"] });
        expect(matrixJob("Lint")).toBeNull();
        expect(matrixJob("(macos)")).toBeNull();
    });

    it("names a matrix's jobs by their values, without a word they all start with", () => {
        expect(
            matrixLabels([
                ["macos", "node 18"],
                ["ubuntu", "node 20"],
            ]),
        ).toEqual(["macos · 18", "ubuntu · 20"]);
        // A word that differs between them says something, and stays.
        expect(matrixLabels([["node 18"], ["deno 2"]])).toEqual(["node 18", "deno 2"]);
        expect(matrixLabels([["1/2"], ["2/2"]])).toEqual(["1/2", "2/2"]);
    });

    it("groups by workflow, what needs looking at first, checks of none on their own", () => {
        const groups = groupedChecks(sample);
        expect(groups.map((group) => [group.workflow, group.tone, group.said])).toEqual([
            ["CI", "failed", "1 failed"],
            ["E2E", "running", "1 running"],
            [null, "none", "skipped"],
        ]);
    });

    it("draws three or more jobs of one name as a matrix, and fewer one by one", () => {
        const [ci, e2e] = groupedChecks(sample);
        expect(ci?.items.map((item) => item.kind)).toEqual(["check", "check", "matrix"]);
        const matrix = ci?.items[2];
        expect(matrix?.kind === "matrix" && matrix.name).toBe("Build");
        expect(matrix?.kind === "matrix" && matrix.tiles.map((tile) => tile.label)).toEqual([
            "macos · 18",
            "ubuntu · 18",
            "macos · 20",
            "ubuntu · 20",
            "macos · 22",
            "ubuntu · 22",
        ]);
        expect(e2e?.items.map((item) => item.kind)).toEqual(["check", "check"]);
    });

    it("puts the failed check first within its workflow, the rest in GitHub's order", () => {
        const [ci] = groupedChecks(sample);
        const first = ci?.items[0];
        expect(first?.kind === "check" && first.check.name).toBe("Unit tests");
    });

    it("says how a group stands by its worst outcome", () => {
        expect(groupSaid([job("a", "passed", "CI"), job("b", "passed", "CI")])).toEqual({
            tone: "passed",
            said: "2 passed",
        });
        expect(groupSaid([job("a", "running", "CI"), job("b", "failed", "CI")]).said).toBe(
            "1 failed",
        );
    });

    it("keeps GitHub's order when narrowing, for the groups to sort", () => {
        const kept = checksMatching(sample, null, "chromium");
        expect(kept.map((one) => one.name)).toEqual(["chromium (1/2)", "chromium (2/2)"]);
        expect(checksMatching(sample, "failed", "")).toHaveLength(1);
    });
});

describe("which checks a rule requires", () => {
    const required = (name: string, outcome: Check["outcome"], is: boolean | null) =>
        check(name, outcome, null, is);

    it("is said of the checks that failed only where it was read", () => {
        const test = required("Test", "failed", true);
        const lint = required("Lint", "failed", false);
        const docs = required("Docs", "failed", null);
        expect(failedRule(pull([test, lint, docs]))).toEqual({ kind: "required", checks: [test] });
        expect(failedRule(pull([lint, required("Lint", "failed", false)]))).toMatchObject({
            kind: "none",
        });
        // One that failed was not read, and none read is required: nothing is known for sure.
        expect(failedRule(pull([lint, docs]))).toEqual({ kind: "unknown" });
        expect(failedRule(pull([required("Test", "passed", true)]))).toEqual({ kind: "unknown" });
        expect(checkNames([test, test, lint])).toBe("Test, Lint");
    });

    it("names the required ones not passed, or says none that failed is required", () => {
        const running = required("Test", "running", true);
        const failing = required("Lint", "failed", false);
        expect(requiredSaid(pull([running, failing]))).toBe("a rule requires Test");
        expect(requiredSaid(pull([failing]))).toBe("no rule requires the one that failed");
        expect(requiredSaid(pull([failing, required("Docs", "failed", false)]))).toBe(
            "no rule requires the 2 that failed",
        );
        // Passed, or not read: nothing to say.
        expect(requiredSaid(pull([required("Test", "passed", true)]))).toBeNull();
        expect(requiredSaid(pull([required("Test", "failed", null)]))).toBeNull();
    });

    it("tags a required check, and a matrix by how many of its jobs are", () => {
        const ubuntu = required("Build (ubuntu)", "passed", true);
        const macos = required("Build (macos)", "passed", false);
        expect(requiredTag([ubuntu])).toBe("Required");
        expect(requiredTag([ubuntu, macos])).toBe("1 required");
        expect(requiredTag([ubuntu, { ...macos, required: true }])).toBe("Required");
        expect(requiredTag([macos, required("Build (windows)", "passed", null)])).toBeNull();
        expect(checkSaid(ubuntu)).toBe("Build (ubuntu), passed, required");
        expect(checkSaid(macos)).toBe("Build (macos), passed");
    });
});
