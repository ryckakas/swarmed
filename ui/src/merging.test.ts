import { describe, expect, it } from "vitest";
import type { Check, MergeRules, Pull } from "./api/types";
import {
    asksForReview,
    autoMergeChoice,
    choiceGone,
    githubRefusal,
    githubRefused,
    heldBack,
    mergeable,
    mergeButton,
    mergeFacts,
    mergeProblem,
    mergeSaid,
    methodSaid,
    outcomeSaid,
    requirementsSaid,
    whenChoices,
} from "./merging";

const check = (
    name: string,
    outcome: Check["outcome"],
    required: boolean | null = null,
): Check => ({
    name,
    workflow: null,
    outcome,
    url: null,
    required,
});

const pull = (more: Partial<Pull> = {}): Pull => ({
    number: 412,
    title: "Fix the login redirect",
    url: "https://github.com/o/r/pull/412",
    state: "open",
    draft: false,
    review: null,
    checks: [check("Lint", "passed")],
    conflicts: false,
    head: "0123456789abcdef",
    base: "main",
    auto_merge: null,
    merge_state: "blocked",
    merged_at: null,
    ...more,
});

const rules = (more: Partial<MergeRules> = {}): MergeRules => ({
    methods: ["merge", "squash"],
    method: "squash",
    auto_merge: true,
    admin: false,
    ...more,
});

describe("mergeable", () => {
    it("is an open pull request that is not a draft, read with its head", () => {
        expect(mergeable(pull())).toBe(true);
        expect(mergeable(pull({ draft: true }))).toBe(false);
        expect(mergeable(pull({ state: "merged" }))).toBe(false);
        expect(mergeable(pull({ state: "closed" }))).toBe(false);
        // Kept by a Swarmed that did not read heads: read again first.
        expect(mergeable(pull({ head: "" }))).toBe(false);
    });
});

describe("whenChoices", () => {
    const whens = (choices: ReturnType<typeof whenChoices>) =>
        choices.map((choice) => [choice.when, choice.state]);

    it("offers when ready, now, and now although checks failed; past the rules to admins only", () => {
        expect(whens(whenChoices(pull(), rules(), "repository"))).toEqual([
            ["auto", "open"],
            ["now", "open"],
            ["force", "open"],
        ]);
        const admin = whenChoices(pull(), rules({ admin: true }), "colony");
        expect(admin.map((choice) => choice.when)).toEqual(["auto", "now", "force", "bypass"]);
        expect(admin[3]?.said).toBe("Skips every requirement of the colony");
    });

    it("says auto-merge is on, or why it cannot be turned on", () => {
        const on = whenChoices(pull({ auto_merge: "squash" }), rules(), "repository")[0];
        expect(on).toMatchObject({ state: "on" });
        expect(on?.said).toBe(
            "GitHub merges #412 into main as one squashed commit once its requirements are met.",
        );
        expect(choiceGone(on)).toBe(
            "Auto-merge is on already: turn it off, or choose to merge now.",
        );
        const refused = whenChoices(pull(), rules({ auto_merge: false }), "repository")[0];
        expect(choiceGone(refused)).toBe(refused?.said ?? "");
        expect(choiceGone(whenChoices(pull(), rules(), "repository")[1])).toBeNull();
        expect(refused).toMatchObject({
            state: "unavailable",
            said: "This repository does not allow auto-merge.",
        });
    });

    it("says which failed checks a rule requires for a forced merge, where that was read", () => {
        const force = (checks: Check[]) =>
            whenChoices(pull({ checks }), rules(), "colony").find((c) => c.when === "force");
        expect(force([check("Test", "failed", true), check("Lint", "failed", true)])).toEqual({
            when: "force",
            name: "Now, although checks failed",
            said: "GitHub refuses it while Test, Lint failed: a rule of the colony requires them",
            state: "open",
        });
        expect(force([check("Lint", "failed", false)])?.said).toBe(
            "No rule of the colony requires Lint, which failed",
        );
        expect(force([check("Lint", "failed", null)])?.said).toBe(
            "Only checks no rule of the colony requires may have failed",
        );
        // Merging now points to a forced merge only where GitHub would not refuse that too.
        const now = (checks: Check[]) =>
            whenChoices(pull({ checks }), rules(), "colony").find((c) => c.when === "now")?.said;
        expect(now([check("Test", "failed", true)])).toBe(
            "Not while a check a rule requires failed",
        );
        expect(now([check("Lint", "failed", false)])).toBe(
            "Not while a check failed: choose the next one for that",
        );
    });

    it("never holds back merging now on what GitHub last said", () => {
        const blocked = whenChoices(pull({ merge_state: "blocked" }), rules(), "repository");
        expect(blocked.find((choice) => choice.when === "now")?.state).toBe("open");
    });
});

describe("mergeSaid", () => {
    it("says what the main button does, with the method and the head", () => {
        expect(mergeButton("bypass")).toBe("Merge as admin");
        expect(mergeButton("auto")).toBe("Merge when ready");
        expect(mergeSaid(pull(), "now", "squash")).toBe(
            "Merges #412 into main as one squashed commit, at 0123456.",
        );
        expect(mergeSaid(pull(), "force", "merge")).toContain("although checks failed");
        expect(mergeSaid(pull(), "bypass", "rebase")).toContain(
            "past the repository's requirements",
        );
        expect(mergeSaid(pull(), "auto", "squash")).toBe(
            "Merges #412 into main as one squashed commit, at 0123456, once its requirements are met: GitHub's auto-merge does it.",
        );
    });
});

describe("heldBack", () => {
    it("points a plain merge with failed checks to a forced one", () => {
        const failing = pull({ checks: [check("Test", "failed"), check("Lint", "passed")] });
        expect(heldBack(failing, "now")).toBe(
            "A check failed. Choose “Now, although checks failed” to merge anyway, where no rule of the repository requires it.",
        );
        expect(heldBack(failing, "force")).toBeNull();
        expect(heldBack(failing, "bypass")).toBeNull();
        expect(heldBack(failing, "auto")).toBeNull();
        expect(heldBack(failing, "now", "colony")).toContain("no rule of the colony");
        expect(heldBack(pull({ checks: [check("Test", "running")] }), "now")).toBeNull();
        const two = pull({ checks: [check("A", "failed"), check("B", "failed")] });
        expect(heldBack(two, "now")).toContain("2 checks failed");
    });

    it("names the failed checks a rule requires, or says none is, where that was read", () => {
        const required = pull({
            checks: [check("Test", "failed", true), check("Lint", "failed", false)],
        });
        expect(heldBack(required, "now", "colony")).toBe(
            "2 checks failed, and a rule of the colony requires Test: GitHub refuses even a forced merge until it passes.",
        );
        const free = pull({ checks: [check("Lint", "failed", false)] });
        expect(heldBack(free, "now")).toBe(
            "A check failed. No rule of the repository requires it: choose “Now, although checks failed” to merge anyway.",
        );
    });
});

describe("autoMergeChoice", () => {
    it("is on, available while requirements wait, or says why not", () => {
        expect(autoMergeChoice(pull({ auto_merge: "rebase" }), rules())).toEqual({
            kind: "on",
            method: "rebase",
        });
        expect(autoMergeChoice(pull(), rules())).toEqual({ kind: "available" });
        expect(autoMergeChoice(pull({ merge_state: null }), rules())).toEqual({
            kind: "available",
        });
        const refused = autoMergeChoice(pull(), rules({ auto_merge: false }));
        expect(refused).toEqual({
            kind: "unavailable",
            why: "This repository does not allow auto-merge.",
        });
        const colony = autoMergeChoice(pull(), rules({ auto_merge: false }), "colony");
        expect(colony).toMatchObject({ why: "This colony does not allow auto-merge." });
        for (const state of ["clean", "unstable", "has_hooks"]) {
            const now = autoMergeChoice(pull({ merge_state: state }), rules());
            expect(now.kind).toBe("unavailable");
        }
    });
});

describe("requirementsSaid", () => {
    it("words what GitHub worked out, and nothing while it has not", () => {
        expect(requirementsSaid(pull())).toBe("A requirement of the repository is not met yet.");
        expect(requirementsSaid(pull({ merge_state: "clean" }))).toBe("Its requirements are met.");
        expect(requirementsSaid(pull({ merge_state: null }))).toBeNull();
        expect(requirementsSaid(pull({ merge_state: "behind" }), "colony")).toContain(
            "the colony wants it",
        );
    });
});

describe("outcomeSaid", () => {
    it("names a merge queue as one, and a merge as a merge", () => {
        expect(outcomeSaid("merged", pull(), "squash")).toBe("Merged #412 into main.");
        expect(methodSaid("squash")).toBe("As one squashed commit.");
        expect(methodSaid("merge")).toBe("With a merge commit.");
        expect(outcomeSaid("queued", pull(), "squash")).toContain("merge queue of main");
        expect(outcomeSaid("auto_merge", pull(), "squash")).toBe(
            "Auto-merge is on: GitHub merges #412 as one squashed commit once its requirements are met.",
        );
    });
});

describe("mergeProblem", () => {
    it("names the flags gh suggests as what they are in the window", () => {
        const said =
            "#412 was not merged: Pull request o/r#412 is not mergeable: the base branch policy prohibits the merge.\nTo have the pull request merged after all the requirements have been met, add the `--auto` flag.\nTo use administrator privileges to immediately merge the pull request, add the `--admin` flag.";
        const problem = mergeProblem(said);
        expect(problem).toContain("have been met, choose “When ready”.");
        expect(problem).toContain(
            "merge the pull request, choose “Now, past the rules, as admin”.",
        );
        expect(problem).not.toContain("--");
    });
});

describe("mergeFacts", () => {
    it("says how checks, review and conflicts stand", () => {
        const facts = mergeFacts(
            pull({ checks: [check("A", "passed"), check("B", "running")], merge_state: null }),
        );
        expect(facts.map((fact) => [fact.key, fact.tone, fact.title, fact.said])).toEqual([
            ["checks", "running", "Checks", "1 of 2 checks passed, 1 running"],
            ["review", "none", "Review", "None asked for"],
            ["conflicts", "passed", "No conflicts", "Merges cleanly into main"],
        ]);
    });

    it("names the checks not passed that a rule requires on the checks' row", () => {
        const checks = [check("Test", "running", true), check("Lint", "passed", true)];
        const [row] = mergeFacts(pull({ checks, merge_state: null }));
        expect(row?.said).toBe("1 of 2 checks passed, 1 running; a rule requires Test");
        const free = [check("Lint", "failed", false), check("Test", "passed", true)];
        expect(mergeFacts(pull({ checks: free }))[0]?.said).toBe(
            "1 of 2 checks passed, 1 failed; no rule requires the one that failed",
        );
    });

    it("keeps an approval and a request for changes apart", () => {
        const approved = mergeFacts(pull({ review: "approved" }))[1];
        expect(approved).toMatchObject({ tone: "passed", title: "Approved" });
        const changes = mergeFacts(pull({ review: "changes_requested" }))[1];
        expect(changes).toMatchObject({ tone: "failed", title: "Changes requested" });
        const required = mergeFacts(pull({ review: "review_required" }))[1];
        expect(required?.said).toBe("An approving review is required");
        expect(asksForReview("review_required")).toBe(true);
        expect(asksForReview(null)).toBe(true);
        expect(asksForReview("approved")).toBe(false);
        expect(asksForReview("changes_requested")).toBe(false);
    });

    it("gives a branch behind its base and unstable checks rows of their own, keeping their lines", () => {
        const behind = mergeFacts(pull({ merge_state: "behind" }), "colony").at(-1);
        expect(behind).toEqual({
            key: "behind",
            tone: "waiting",
            title: "Behind main",
            said: "Its base moved on, and the colony wants it up to date first.",
        });
        const unstable = mergeFacts(pull({ merge_state: "unstable" })).at(-1);
        expect(unstable).toEqual({
            key: "unstable",
            tone: "waiting",
            title: "Unstable",
            said: "Its requirements are met; checks no rule requires did not pass.",
        });
    });

    it("says under Requirements whether they are met or one is not", () => {
        const blocked = mergeFacts(pull({ merge_state: "blocked" })).at(-1);
        expect(blocked).toMatchObject({ key: "requirements", tone: "waiting" });
        expect(blocked?.said).toBe("A requirement of the repository is not met yet.");
        const clean = mergeFacts(pull({ merge_state: "clean" })).at(-1);
        expect(clean).toMatchObject({ key: "requirements", tone: "passed" });
        expect(mergeFacts(pull({ merge_state: null })).map((fact) => fact.key)).toEqual([
            "checks",
            "review",
            "conflicts",
        ]);
    });

    it("says a conflict once, in its own row", () => {
        const facts = mergeFacts(pull({ conflicts: true, merge_state: "dirty" }));
        expect(facts.map((fact) => fact.key)).toEqual(["checks", "review", "conflicts"]);
        expect(facts[2]).toMatchObject({ tone: "failed", said: "It conflicts with main" });
    });
});

describe("githubRefused", () => {
    it("takes GitHub's own words out of a refusal, and leaves the core's alone", () => {
        const said = mergeProblem(
            '#412 was not merged: Required status check "Unit tests" is expected.\nTo use administrator privileges to immediately merge the pull request, add the `--admin` flag.',
        );
        expect(githubRefused(said, 412)).toBe(
            'Required status check "Unit tests" is expected.\nTo use administrator privileges to immediately merge the pull request, choose “Now, past the rules, as admin”.',
        );
        expect(
            githubRefused("#412 moved on since it was read: its head is abc1234 now.", 412),
        ).toBeNull();
        expect(githubRefused("#41 was not merged: no", 412)).toBeNull();
    });
});

describe("githubRefusal", () => {
    it("titles a refusal to merge and one to ask for a review, and leaves the core's alone", () => {
        expect(githubRefusal("#412 was not merged: Base branch was modified.", 412)).toEqual({
            title: "GitHub refused to merge",
            said: "Base branch was modified.",
        });
        const review = "pat-ext was not asked to review #412: GraphQL: Not a collaborator.";
        expect(githubRefusal(review, 412)).toEqual({
            title: "GitHub refused to ask pat-ext for a review",
            said: "GraphQL: Not a collaborator.",
        });
        expect(githubRefusal("#412 is merged already", 412)).toBeNull();
    });
});
