// What a task's pull request and its checks come to, for the sidebar and the task panel.
// Pure, so it can be tested.

import type { Check, CheckCounts, Project, Pull, PullChange } from "./api/types";
import { timesSaid } from "./pullFixes";
import { capitalized, type Words, wordsFor } from "./wording";

/** How a pull request's checks stand as a whole. */
export type PullTone = "failed" | "running" | "passed" | "none";

/** One failed check outweighs the rest; one still running outweighs those that passed. */
export function pullTone(pull: Pick<Pull, "checks">): PullTone {
    const has = (outcome: Check["outcome"]) => pull.checks.some((c) => c.outcome === outcome);
    if (has("failed")) {
        return "failed";
    }
    if (has("running")) {
        return "running";
    }
    return has("passed") ? "passed" : "none";
}

/** The shape drawn beside a pull request's number, so its state is not told by colour alone. */
export type PullMark = "merged" | "failed" | "running" | "passed";

/**
 * Merged outweighs its checks, since it is done with; closed shows none, as it is struck through
 * instead; an open one shows how its checks stand, and none while it has none.
 */
export function pullMark(pull: Pick<Pull, "checks" | "state">): PullMark | null {
    if (pull.state === "merged") {
        return "merged";
    }
    const tone = pullTone(pull);
    return pull.state === "closed" || tone === "none" ? null : tone;
}

const STATES: Record<Pull["state"], string> = { open: "open", merged: "merged", closed: "closed" };

/** Where the pull request stands, in a word or two. */
export function pullState(pull: Pick<Pull, "draft" | "state">): string {
    return pull.draft && pull.state === "open" ? "draft" : STATES[pull.state];
}

/** How many of `checks` came out each way, as a list's pull request has its checks counted. */
export function checksCounted(checks: Check[]): CheckCounts {
    const count = (outcome: Check["outcome"]) =>
        checks.filter((check) => check.outcome === outcome).length;
    return {
        passed: count("passed"),
        failed: count("failed"),
        running: count("running"),
        skipped: count("skipped"),
    };
}

/** How counted checks stand, in words: "3 of 5 checks passed, 1 failed, 1 running". */
export function countsSaid(counts: CheckCounts): string {
    // Skipped checks are neither good nor bad, and say nothing about the change.
    const counted = counts.passed + counts.failed + counts.running;
    if (counted === 0) {
        return "no checks";
    }
    const noun = counted === 1 ? "check" : "checks";
    const parts = [`${counts.passed} of ${counted} ${noun} passed`];
    if (counts.failed > 0) {
        parts.push(`${counts.failed} failed`);
    }
    if (counts.running > 0) {
        parts.push(`${counts.running} running`);
    }
    return parts.join(", ");
}

/** How the checks stand, in words: "3 of 5 checks passed, 1 failed, 1 running". */
export function checksSummary(pull: Pick<Pull, "checks">): string {
    return countsSaid(checksCounted(pull.checks));
}

/**
 * What pointing at the pull request's badge says, in the style's words; on a group task's row,
 * which member's it is, by its repository (`storefront#421`).
 */
export function pullTooltip(
    pull: Pull,
    words: Words = wordsFor("plain"),
    repository: string | null = null,
): string {
    const name = capitalized(words.terms.pullRequest);
    const number = `${repository ?? ""}#${pull.number}`;
    return `${name} ${number}, ${pullState(pull)}: ${checksSummary(pull)}. Click to open.`;
}

/** The checks that failed. */
export function failedChecks(pull: Pull): Check[] {
    return pull.checks.filter((check) => check.outcome === "failed");
}

/** The names of `checks`, each once, in their order: "Test, Lint". */
export function checkNames(checks: Check[]): string {
    return [...new Set(checks.map((check) => check.name))].join(", ");
}

/**
 * The failed checks as far as it was read whether a rule of the repository requires them: those
 * it requires, where one does; all of them, where no rule requires any of them; or `unknown`
 * while none failed, or one that failed was not read and none read is required.
 */
export type FailedRule =
    | { kind: "required"; checks: Check[] }
    | { kind: "none"; checks: Check[] }
    | { kind: "unknown" };

/** Whether a rule requires the checks that failed, as far as that was read. */
export function failedRule(pull: Pick<Pull, "checks">): FailedRule {
    const failed = pull.checks.filter((check) => check.outcome === "failed");
    const required = failed.filter((check) => check.required === true);
    if (required.length > 0) {
        return { kind: "required", checks: required };
    }
    if (failed.length > 0 && failed.every((check) => check.required === false)) {
        return { kind: "none", checks: failed };
    }
    return { kind: "unknown" };
}

/**
 * What the rules make of the checks that have not passed, where that was read, as the merge
 * dialog's row of checks says it after their counts: "a rule requires Test" for those failed or
 * running that a rule requires, "no rule requires the one that failed" where none that failed
 * is. Nothing while nothing is known for sure.
 */
export function requiredSaid(pull: Pick<Pull, "checks">): string | null {
    const unfinished = pull.checks.filter(
        (check) => check.required === true && ["failed", "running"].includes(check.outcome),
    );
    if (unfinished.length > 0) {
        return `a rule requires ${checkNames(unfinished)}`;
    }
    const rule = failedRule(pull);
    if (rule.kind !== "none") {
        return null;
    }
    const count = rule.checks.length;
    return count === 1
        ? "no rule requires the one that failed"
        : `no rule requires the ${count} that failed`;
}

/**
 * The tag a check, or a build matrix's jobs, carry where a rule requires them: "Required" for one
 * check or every job, "2 required" for some of them. Nothing where none is, or it was not read.
 */
export function requiredTag(checks: Check[]): string | null {
    const required = checks.filter((check) => check.required === true).length;
    if (required === 0) {
        return null;
    }
    return required === checks.length ? "Required" : `${required} required`;
}

/** A check as a screen reader and its tooltip name it: "Test, failed, required". */
export function checkSaid(check: Check): string {
    const required = check.required === true ? ", required" : "";
    return `${check.name}, ${check.outcome}${required}`;
}

/** What the reviewers decided, as a chip says it: `review_required` is "Review required". */
export function reviewSaid(review: string): string {
    return capitalized(review.replaceAll("_", " ").toLowerCase());
}

/** The line over the checks that failed: the one by name, or how many. */
export function failureSaid(failed: Check[]): string {
    const [only] = failed;
    return failed.length === 1 && only ? `${only.name} failed` : `${failed.length} checks failed`;
}

/**
 * Whether `pull` is open and its branch conflicts with its base: what its card and its news line
 * offer to send to an agent, to merge the base in.
 */
export function conflicting(pull: Pick<Pull, "conflicts" | "state">): boolean {
    return pull.conflicts && pull.state === "open";
}

/**
 * What a pull request's card, folded to its heading, says of an open one beside its number: a
 * conflict with its base, how its checks stand, or both, with the shape of what matters most.
 * `null` with neither, and once it is merged or closed, which its number says.
 */
export function foldedPullSaid(
    pull: Pick<Pull, "checks" | "conflicts" | "state">,
): { outcome: Check["outcome"]; said: string } | null {
    const tone = pullTone(pull);
    const conflict = conflicting(pull);
    if (pull.state !== "open" || (tone === "none" && !conflict)) {
        return null;
    }
    const said = [
        ...(conflict ? ["Conflicts with its base"] : []),
        ...(tone === "none" ? [] : [checksSummary(pull)]),
    ];
    return { outcome: conflict || tone === "none" ? "failed" : tone, said: said.join(", ") };
}

/**
 * What putting what holds `pull` back into the message box puts there (`task_pull_failure`): its
 * failed checks with the last lines of their logs, its conflict with its base, or both. As the
 * button's title says it, and what the button says while it is read.
 */
export function sendingSaid(pull: Pull, words: Words): { title: string; reading: string } {
    const failed = failedChecks(pull).length > 0;
    const conflict = conflicting(pull);
    const what =
        failed && conflict
            ? "the failed checks, the last lines of their logs and the conflict with its base"
            : conflict
              ? "the conflict with its base, with how to merge the base in,"
              : "the failed checks and the last lines of their logs";
    return {
        title: `Puts ${what} into the message box, to read before sending to the ${words.terms.agent}`,
        reading: failed ? "Reading the logs…" : `Reading the ${words.terms.pullRequest}…`,
    };
}

/**
 * Whether a news line that `change` happened to pull request `number` offers to put what holds it
 * back into the message box, with the task's pull request now `pull`: a line that checks failed,
 * while checks of it still fail, or that it conflicts, while it still does. Only the latest line
 * of each kind about each pull request asks (`latestFailures`, `latestConflicts`).
 */
export function offersSending(change: PullChange, number: number, pull: Pull | null): boolean {
    if (pull?.number !== number) {
        return false;
    }
    switch (change.kind) {
        case "checks_failed":
            return failedChecks(pull).length > 0;
        case "conflicts":
            return conflicting(pull);
        default:
            return false;
    }
}

/** How the bar over the checks is cut: what passed from the left, then failed, running, skipped. */
const BAR_ORDER: Check["outcome"][] = ["passed", "failed", "running", "skipped"];

/** The bar's parts, each as long as the checks of its outcome, leaving out the outcomes none have. */
export function checksBar(checks: Check[]): [Check["outcome"], number][] {
    const counted = checksCounted(checks);
    return BAR_ORDER.map((outcome): [Check["outcome"], number] => [
        outcome,
        counted[outcome],
    ]).filter(([, count]) => count > 0);
}

/**
 * Each task's pull request as the core last read it, by the task's id, from the tree. The core
 * follows them; the window only shows what it read.
 */
export function pullsOf(projects: Project[]): Record<number, Pull | null> {
    const entries = projects.flatMap((project) =>
        project.tasks.map((task): [number, Pull | null] => [task.id, task.pull ?? null]),
    );
    return Object.fromEntries(entries);
}

/** Names joined as one says them: "alice", "alice and bob", "alice, bob and carol". */
function namesSaid(names: string[]): string {
    const last = names.at(-1) ?? "someone";
    return names.length < 2 ? last : `${names.slice(0, -1).join(", ")} and ${last}`;
}

/**
 * What changed on a pull request, as one line of the transcript: which checks, or who. Never
 * what a review or comment says, which the core does not keep. Sending its news by itself
 * paused, resumed, or not delivered (`pullFixes.ts`), is said here too. In a group task's
 * session, `repository` names the member it is of: "pull request storefront#421".
 */
export function pullChangeSaid(
    number: number,
    change: PullChange,
    words: Words = wordsFor("plain"),
    repository: string | null = null,
): string {
    const pull = `${words.terms.pullRequest} ${repository ?? ""}#${number}`;
    switch (change.kind) {
        case "checks_failed":
            return `${change.checks.length === 1 ? "A check" : "Checks"} failed on ${pull}: ${change.checks.join(", ")}`;
        case "checks_passed":
            return `All checks passed on ${pull}`;
        case "changes_requested":
            return `${namesSaid(change.by)} asked for changes on ${pull}`;
        case "approved":
            return `${namesSaid(change.by)} approved ${pull}`;
        case "reviewed":
            return `${namesSaid(change.by)} reviewed ${pull}`;
        case "commented":
            return `${namesSaid(change.by)} commented on ${pull}`;
        case "conflicts":
            return `${capitalized(pull)} conflicts with its base`;
        case "merged":
            return `${capitalized(pull)} was merged`;
        case "closed":
            return `${capitalized(pull)} was closed`;
        case "fixes_paused": {
            const why = change.without_you
                ? `without a message from you: paused until you write in the ${words.terms.task} or resume it on its card`
                : "in an hour: paused until resumed on its card";
            return `${capitalized(pull)}'s news went to the ${words.terms.agent} unasked ${timesSaid(change.per_hour)} ${why}`;
        }
        case "fixes_resumed":
            return `${capitalized(pull)}'s news goes to the ${words.terms.agent} unasked again`;
        case "fix_not_sent":
            return `Could not send ${pull}'s news to the ${words.terms.agent}: ${change.why}`;
    }
}

/** What the message box holds once `message` is put in after what was typed, if anything. */
export function withMessage(typed: string, message: string): string {
    return typed.trim() === "" ? message : `${typed.trimEnd()}\n\n${message}`;
}

/** The order checks are listed in: what needs looking at first. */
export const OUTCOME_ORDER: Check["outcome"][] = ["failed", "running", "passed", "skipped"];

/** How many checks there are of each outcome, for those that have any, in the order they are listed. */
export function countsInOrder(checks: Check[]): [Check["outcome"], number][] {
    const counted = checksCounted(checks);
    return OUTCOME_ORDER.map((outcome): [Check["outcome"], number] => [
        outcome,
        counted[outcome],
    ]).filter(([, count]) => count > 0);
}

/**
 * The checks of the outcome asked for, if any, that hold every word typed, whatever its case,
 * in their name or in the name of their workflow, in GitHub's order.
 */
export function checksMatching(
    checks: Check[],
    outcome: Check["outcome"] | null,
    typed: string,
): Check[] {
    const words = typed.toLowerCase().split(/\s+/).filter(Boolean);
    const holds = (check: Check) => {
        const said = `${check.workflow ?? ""} ${check.name}`.toLowerCase();
        return words.every((word) => said.includes(word));
    };
    return checks.filter(
        (check) => (outcome === null || check.outcome === outcome) && holds(check),
    );
}

const rank = (outcome: Check["outcome"]) => OUTCOME_ORDER.indexOf(outcome);

/** The worst outcome among `checks`: failed over running over passed over skipped. */
function worstOf(checks: Check[]): Check["outcome"] {
    return OUTCOME_ORDER.find((outcome) => checks.some((c) => c.outcome === outcome)) ?? "skipped";
}

/** How a group of checks stands, as its heading says it: "1 failed", "2 running", "6 passed". */
export function groupSaid(checks: Check[]): { tone: PullTone; said: string } {
    const counted = checksCounted(checks);
    if (counted.failed > 0) {
        return { tone: "failed", said: `${counted.failed} failed` };
    }
    if (counted.running > 0) {
        return { tone: "running", said: `${counted.running} running` };
    }
    if (counted.passed > 0) {
        return { tone: "passed", said: `${counted.passed} passed` };
    }
    return { tone: "none", said: "skipped" };
}

/**
 * A job of a build matrix, by its name: GitHub names each "Build (macos, node 18)", the job's
 * name and then its values. `null` for a name that is not one.
 */
export function matrixJob(name: string): { base: string; values: string[] } | null {
    const found = /^(.+?) \(([^()]+)\)$/.exec(name);
    if (!(found?.[1] && found[2])) {
        return null;
    }
    return { base: found[1], values: found[2].split(",").map((value) => value.trim()) };
}

/**
 * The jobs of one matrix, each named by its values alone, joined by a dot: "macos · 18". A word
 * every job's value at the same place starts with, such as "node" in "node 18", says nothing
 * between them and is left out; the job's full name is its tooltip.
 */
export function matrixLabels(jobs: string[][]): string[] {
    const width = Math.max(0, ...jobs.map((values) => values.length));
    const dropped = Array.from({ length: width }, (_, at) => {
        const firsts = jobs.map((values) => (values[at] ?? "").split(" "));
        const [first] = firsts;
        const word = first && first.length > 1 ? first[0] : undefined;
        return word !== undefined && firsts.every((parts) => parts.length > 1 && parts[0] === word)
            ? `${word} `
            : "";
    });
    return jobs.map((values) =>
        values.map((value, at) => value.slice(dropped[at]?.length ?? 0)).join(" · "),
    );
}

/** From how many jobs of one name a matrix is drawn as tiles rather than listed one by one. */
export const MATRIX_FROM = 3;

/** A matrix's job as a tile: the check, and its values as the tile says them. */
export interface MatrixTile {
    check: Check;
    label: string;
}

/** What a workflow's list holds: a check on its own row, or a matrix of jobs as tiles. */
export type CheckItem =
    | { kind: "check"; check: Check }
    | { kind: "matrix"; name: string; tiles: MatrixTile[] };

/** A workflow's checks under its name, with how they stand; `null` for checks of none. */
export interface CheckGroup {
    workflow: string | null;
    items: CheckItem[];
    tone: PullTone;
    said: string;
}

/** The checks of an item, one or a matrix's. */
export function itemChecks(item: CheckItem): Check[] {
    return item.kind === "check" ? [item.check] : item.tiles.map((tile) => tile.check);
}

/** A workflow's checks as items: jobs of one name, enough of them, as one matrix. */
function itemsOf(checks: Check[]): CheckItem[] {
    const jobs = new Map<string, Check[]>();
    for (const check of checks) {
        const job = matrixJob(check.name);
        if (job) {
            jobs.set(job.base, [...(jobs.get(job.base) ?? []), check]);
        }
    }
    const items: CheckItem[] = [];
    const placed = new Set<string>();
    for (const check of checks) {
        const base = matrixJob(check.name)?.base;
        const matrix = base === undefined ? undefined : jobs.get(base);
        if (base === undefined || !matrix || matrix.length < MATRIX_FROM) {
            items.push({ kind: "check", check });
        } else if (!placed.has(base)) {
            placed.add(base);
            const labels = matrixLabels(matrix.map((job) => matrixJob(job.name)?.values ?? []));
            const tiles = matrix.map((job, at) => ({ check: job, label: labels[at] ?? job.name }));
            items.push({ kind: "matrix", name: base, tiles });
        }
    }
    // What needs looking at first; sorting keeps GitHub's order among the rest.
    return items.sort(
        (one, other) => rank(worstOf(itemChecks(one))) - rank(worstOf(itemChecks(other))),
    );
}

/**
 * Checks by their workflow, for the list: each workflow's under its name with how it stands,
 * the jobs of a build matrix as one item of tiles, and what needs looking at first, among the
 * workflows and within each. Checks of no workflow are a group of their own.
 */
export function groupedChecks(checks: Check[]): CheckGroup[] {
    const byWorkflow = new Map<string | null, Check[]>();
    for (const check of checks) {
        byWorkflow.set(check.workflow, [...(byWorkflow.get(check.workflow) ?? []), check]);
    }
    const groups = [...byWorkflow].map(([workflow, held]): CheckGroup => {
        const { tone, said } = groupSaid(held);
        return { workflow, items: itemsOf(held), tone, said };
    });
    const worst = (group: CheckGroup) => rank(worstOf(group.items.flatMap(itemChecks)));
    return groups.sort((one, other) => worst(one) - worst(other));
}

/** From how many checks on the list gets a line to find one by name. */
export const CHECKS_SEARCHED_FROM = 8;
