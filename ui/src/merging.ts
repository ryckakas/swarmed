// What the merge dialog offers and says, for a task's pull request. Pure, so it can be tested.

import type { MergeMethod, MergeOutcome, MergeRules, MergeWhen, Pull } from "./api/types";
import { reviewRefused } from "./askReview";
import {
    checkNames,
    checksSummary,
    failedChecks,
    failedRule,
    pullTone,
    requiredSaid,
    reviewSaid,
} from "./pulls";
import { capitalized } from "./wording";

/** When to merge, as the dialog's choices name them. */
export const WHEN_NAMES: Record<MergeWhen, string> = {
    auto: "When ready",
    now: "Now",
    force: "Now, although checks failed",
    bypass: "Now, past the rules, as admin",
};

/** What the main button says for each choice: what it does. */
const WHEN_BUTTONS: Record<MergeWhen, string> = {
    auto: "Merge when ready",
    now: "Merge",
    force: "Force merge",
    bypass: "Merge as admin",
};

/** What each method is called on the dialog's row of them. */
export const METHOD_NAMES: Record<MergeMethod, string> = {
    merge: "Merge",
    squash: "Squash",
    rebase: "Rebase",
};

/** How each method puts the commits into the base, in words. */
const METHOD_SAID: Record<MergeMethod, string> = {
    merge: "with a merge commit",
    squash: "as one squashed commit",
    rebase: "by rebasing its commits",
};

/** Whether a pull request can be merged from the window: open, not a draft, and read whole. */
export function mergeable(pull: Pull): boolean {
    return pull.state === "open" && !pull.draft && pull.head !== "";
}

/** What the main button says. */
export function mergeButton(when: MergeWhen): string {
    return WHEN_BUTTONS[when];
}

/** The first characters of a commit's id, as one names it. */
export function shortHead(head: string): string {
    return head.slice(0, 7);
}

/** What pressing the main button does, in one sentence: "Merges #412 into main as one…". */
export function mergeSaid(pull: Pull, when: MergeWhen, method: MergeMethod): string {
    const how = `Merges #${pull.number} into ${pull.base || "its base"} ${METHOD_SAID[method]}, at ${shortHead(pull.head)}`;
    switch (when) {
        case "now":
            return `${how}.`;
        case "force":
            return `${how}, although checks failed. GitHub still refuses where a rule requires them.`;
        case "bypass":
            return `${how}, past the repository's requirements, as its admin.`;
        case "auto":
            return `${how}, once its requirements are met: GitHub's auto-merge does it.`;
    }
}

/**
 * Why the main button is held back, if it is: a plain merge while checks failed points to a
 * forced one instead of asking again, saying which a rule requires where that was read, as
 * GitHub refuses a forced merge past those. `repository` is the style's word for one.
 */
export function heldBack(pull: Pull, when: MergeWhen, repository = "repository"): string | null {
    const failed = failedChecks(pull);
    if (when !== "now" || failed.length === 0) {
        return null;
    }
    const which = failed.length === 1 ? "A check failed" : `${failed.length} checks failed`;
    const them = failed.length === 1 ? "it" : "them";
    const rule = failedRule(pull);
    switch (rule.kind) {
        case "required": {
            const passes = rule.checks.length === 1 ? "it passes" : "they pass";
            return `${which}, and a rule of the ${repository} requires ${checkNames(rule.checks)}: GitHub refuses even a forced merge until ${passes}.`;
        }
        case "none":
            return `${which}. No rule of the ${repository} requires ${them}: choose “${WHEN_NAMES.force}” to merge anyway.`;
        case "unknown":
            return `${which}. Choose “${WHEN_NAMES.force}” to merge anyway, where no rule of the ${repository} requires ${them}.`;
    }
}

/**
 * What merging now comes to: held back while a check failed, and pointed to a forced merge
 * unless a rule requires one that failed, which GitHub would refuse.
 */
function nowSaid(pull: Pull): string {
    if (failedChecks(pull).length === 0) {
        return "Merges it at once, or says why GitHub would not";
    }
    return failedRule(pull).kind === "required"
        ? "Not while a check a rule requires failed"
        : "Not while a check failed: choose the next one for that";
}

/**
 * What merging although checks failed comes to: which failed checks a rule requires, where that
 * was read, or that none is; else that only checks no rule requires may have failed.
 */
function forceSaid(pull: Pull, repository: string): string {
    const rule = failedRule(pull);
    switch (rule.kind) {
        case "required": {
            const them = rule.checks.length === 1 ? "it" : "them";
            return `GitHub refuses it while ${checkNames(rule.checks)} failed: a rule of the ${repository} requires ${them}`;
        }
        case "none":
            return `No rule of the ${repository} requires ${checkNames(rule.checks)}, which failed`;
        case "unknown":
            return `Only checks no rule of the ${repository} requires may have failed`;
    }
}

/** Whether GitHub would merge it now, so that auto-merge would merge it at once. */
export function mergeableNow(pull: Pull): boolean {
    return ["clean", "unstable", "has_hooks"].includes(pull.merge_state ?? "");
}

/** How GitHub's requirements stand, in words, if GitHub has said; `repository` in the style's word. */
export function requirementsSaid(pull: Pull, repository = "repository"): string | null {
    switch (pull.merge_state) {
        case "clean":
        case "has_hooks":
            return "Its requirements are met.";
        case "unstable":
            return "Its requirements are met; checks no rule requires did not pass.";
        case "blocked":
            return `A requirement of the ${repository} is not met yet.`;
        case "behind":
            return `Its base moved on, and the ${repository} wants it up to date first.`;
        case "dirty":
            return "It conflicts with its base.";
        default:
            return null;
    }
}

/** The auto-merge choice: on, available, or why not. */
export type AutoMergeChoice =
    | { kind: "on"; method: MergeMethod }
    | { kind: "available" }
    | { kind: "unavailable"; why: string };

/** Whether auto-merge can be turned on, is on, or why it cannot be; `repository` in the style's word. */
export function autoMergeChoice(
    pull: Pull,
    rules: MergeRules,
    repository = "repository",
): AutoMergeChoice {
    if (pull.auto_merge !== null) {
        return { kind: "on", method: pull.auto_merge };
    }
    if (!rules.auto_merge) {
        const why = `This ${repository} does not allow auto-merge.`;
        return { kind: "unavailable", why };
    }
    if (mergeableNow(pull)) {
        return {
            kind: "unavailable",
            why: "Its requirements are met, so auto-merge would merge it at once: merge it instead.",
        };
    }
    return { kind: "available" };
}

/**
 * How a merge put the commits in, as a sentence after "Merged #412 into main": "As one
 * squashed commit." The merge's own commit is not named: the window is not told its id.
 */
export function methodSaid(method: MergeMethod): string {
    return `${capitalized(METHOD_SAID[method])}.`;
}

/** What came of a merge, in one sentence. */
export function outcomeSaid(outcome: MergeOutcome, pull: Pull, method: MergeMethod): string {
    const base = pull.base || "its base";
    switch (outcome) {
        case "merged":
            return `Merged #${pull.number} into ${base}.`;
        case "queued":
            return `#${pull.number} is in the merge queue of ${base}, which merges it once the queue's checks pass.`;
        case "auto_merge":
            return `Auto-merge is on: GitHub merges #${pull.number} ${METHOD_SAID[method]} once its requirements are met.`;
        case "auto_merge_off":
            return `Auto-merge of #${pull.number} is off.`;
        case "asked":
            return `GitHub took the merge of #${pull.number}. What came of it shows once it is read again.`;
    }
}

/**
 * What GitHub said when it did not merge, with the flags `gh` names as what they are in the
 * window.
 */
export function mergeProblem(said: string): string {
    return said
        .replace(/add the `--auto` flag/g, `choose “${WHEN_NAMES.auto}”`)
        .replace(/add the `--admin` flag/g, `choose “${WHEN_NAMES.bypass}”`);
}

/**
 * GitHub's own words where GitHub refused the merge: the core says "#412 was not merged: " and
 * what `gh` said. Nothing where the refusal is the core's own, such as a head that moved on.
 */
export function githubRefused(problem: string, number: number): string | null {
    const said = `#${number} was not merged: `;
    return problem.startsWith(said) ? problem.slice(said.length) : null;
}

/** GitHub's refusal as the dialog's card says it: what it refused, then its own words. */
export interface Refusal {
    title: string;
    said: string;
}

/**
 * GitHub's refusal, to merge or to ask for a review, as the dialog's card says it. Nothing
 * where the refusal is the core's own.
 */
export function githubRefusal(problem: string, number: number): Refusal | null {
    const merge = githubRefused(problem, number);
    if (merge !== null) {
        return { title: "GitHub refused to merge", said: merge };
    }
    const review = reviewRefused(problem, number);
    return (
        review && { title: `GitHub refused to ask ${review.login} for a review`, said: review.said }
    );
}

/** One of the dialog's choices of when to merge, and whether it can be chosen now. */
export interface WhenChoice {
    when: MergeWhen;
    name: string;
    /** What it does, or why it cannot be chosen. */
    said: string;
    /** `on` for auto-merge that is on already, which can be turned off instead. */
    state: "open" | "on" | "unavailable";
}

/**
 * When the pull request can be merged: by GitHub's auto-merge once it is ready (where the
 * repository allows it and it would not merge at once; turned off where it is on), now, now
 * although checks failed, and, for the repository's admins, now past its rules. "Now" is never
 * held back by what GitHub last said: GitHub's own answer is shown if it refuses.
 */
export function whenChoices(pull: Pull, rules: MergeRules, repository: string): WhenChoice[] {
    const auto = autoMergeChoice(pull, rules, repository);
    const choices: WhenChoice[] = [
        { when: "auto", name: WHEN_NAMES.auto, ...autoSaid(auto, pull) },
        { when: "now", name: WHEN_NAMES.now, said: nowSaid(pull), state: "open" },
        { when: "force", name: WHEN_NAMES.force, said: forceSaid(pull, repository), state: "open" },
    ];
    if (rules.admin) {
        const said = `Skips every requirement of the ${repository}`;
        choices.push({ when: "bypass", name: WHEN_NAMES.bypass, said, state: "open" });
    }
    return choices;
}

function autoSaid(auto: AutoMergeChoice, pull: Pull): Pick<WhenChoice, "said" | "state"> {
    switch (auto.kind) {
        case "available":
            return {
                said: "Turns on auto-merge: GitHub merges it once checks and review pass",
                state: "open",
            };
        case "on":
            return {
                said: `GitHub merges #${pull.number} into ${pull.base || "its base"} ${METHOD_SAID[auto.method]} once its requirements are met.`,
                state: "on",
            };
        case "unavailable":
            return { said: auto.why, state: "unavailable" };
    }
}

/**
 * Why the choice made can no longer be acted on, as GitHub's state moved on since it was made:
 * auto-merge turned on meanwhile, or no longer allowed. Nothing where it can be.
 */
export function choiceGone(choice: WhenChoice | undefined): string | null {
    if (choice === undefined || choice.state === "open") {
        return null;
    }
    return choice.state === "on"
        ? "Auto-merge is on already: turn it off, or choose to merge now."
        : choice.said;
}

/** How one fact about the pull request stands, as its row's mark shows it. */
export type FactTone = "passed" | "failed" | "running" | "waiting" | "none";

/** One row of what stands between the pull request and a merge. */
export interface MergeFact {
    key: "checks" | "review" | "conflicts" | "behind" | "unstable" | "requirements";
    tone: FactTone;
    title: string;
    said: string;
}

const CHECK_TONES: Record<ReturnType<typeof pullTone>, FactTone> = {
    failed: "failed",
    running: "running",
    passed: "passed",
    none: "none",
};

/** The review as its row says it, and whether to offer asking for one. */
function reviewFact(review: string | null): MergeFact {
    switch (review?.toLowerCase()) {
        case "approved":
            return {
                key: "review",
                tone: "passed",
                title: "Approved",
                said: "A reviewer approved it",
            };
        case "changes_requested":
            return {
                key: "review",
                tone: "failed",
                title: "Changes requested",
                said: "A reviewer asked for changes",
            };
        case "review_required":
            return {
                key: "review",
                tone: "waiting",
                title: "Review",
                said: "An approving review is required",
            };
        case undefined:
            return { key: "review", tone: "none", title: "Review", said: "None asked for" };
        default:
            return {
                key: "review",
                tone: "waiting",
                title: "Review",
                said: reviewSaid(review ?? ""),
            };
    }
}

/** Whether to offer asking for a review: while none approved and none asked for changes. */
export function asksForReview(review: string | null): boolean {
    return reviewFact(review).tone === "waiting" || review === null;
}

const REQUIREMENT_TONES: Partial<Record<string, FactTone>> = {
    clean: "passed",
    has_hooks: "passed",
    blocked: "waiting",
};

/**
 * The row for how GitHub's requirements stand, where GitHub has said: a base that moved on and
 * checks no rule requires that did not pass each name themselves, and the rest is said under
 * Requirements. A conflict the conflicts row says already is not said again.
 */
function requirementFact(pull: Pull, repository: string): MergeFact | null {
    const said = requirementsSaid(pull, repository);
    if (said === null || (pull.conflicts && pull.merge_state === "dirty")) {
        return null;
    }
    switch (pull.merge_state) {
        case "behind":
            return {
                key: "behind",
                tone: "waiting",
                title: `Behind ${pull.base || "its base"}`,
                said,
            };
        case "unstable":
            return { key: "unstable", tone: "waiting", title: "Unstable", said };
        default: {
            const tone = REQUIREMENT_TONES[pull.merge_state ?? ""] ?? "failed";
            return { key: "requirements", tone, title: "Requirements", said };
        }
    }
}

/**
 * What stands between the pull request and a merge, a row each: its checks, with which of those
 * not passed a rule requires where that was read (`requiredSaid`), its review, its conflicts,
 * and how GitHub's requirements stand (`requirementFact`). `repository` is the style's word for
 * one.
 */
export function mergeFacts(pull: Pull, repository = "repository"): MergeFact[] {
    const base = pull.base || "its base";
    const required = requiredSaid(pull);
    const checks = checksSummary(pull);
    const facts: MergeFact[] = [
        {
            key: "checks",
            tone: CHECK_TONES[pullTone(pull)],
            title: "Checks",
            said: capitalized(required === null ? checks : `${checks}; ${required}`),
        },
        reviewFact(pull.review),
        pull.conflicts
            ? {
                  key: "conflicts",
                  tone: "failed",
                  title: "Conflicts",
                  said: `It conflicts with ${base}`,
              }
            : {
                  key: "conflicts",
                  tone: "passed",
                  title: "No conflicts",
                  said: `Merges cleanly into ${base}`,
              },
    ];
    const requirement = requirementFact(pull, repository);
    return requirement ? [...facts, requirement] : facts;
}
