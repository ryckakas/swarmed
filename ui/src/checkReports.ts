// What a pull request's failed checks reported, as the task panel's card says it under what
// failed. The window asks the core once its card shows a failure (`check_summaries.rs`), once per
// head commit and failure, and keeps the answer in the store's memory only, never on a timer.
// What a check reported is anyone's text: it is drawn as text, never as Markdown or HTML, and
// nothing in it becomes a link. Pure, so it can be tested.

import type { Check, Pull } from "./api/types";

/** What a task's failed checks reported, as the window last asked the core. */
export interface CheckReports {
    /** The head commit it was asked at. */
    head: string;
    /** The addresses of the failed checks it was asked about. */
    asked: string[];
    /** Whether the answer is still awaited. */
    reading: boolean;
    /** What each check reported, by its address, which names its run. */
    said: Record<string, string>;
}

/** Nothing reported, for a card with nothing asked yet. */
export const NO_REPORTS: Record<string, string> = {};

/**
 * The addresses of a pull request's failed checks: what a report is known by, as each names
 * its check run. A check without one names none, and has nothing to report.
 */
export function failedAddresses(pull: Pick<Pull, "checks">): string[] {
    return pull.checks.flatMap((check) =>
        check.outcome === "failed" && check.url ? [check.url] : [],
    );
}

/**
 * Whether to ask the core what the failed checks reported: one failed that was not asked about
 * at this head commit, and nothing is being read for it already.
 */
export function reportsToAsk(
    pull: Pick<Pull, "checks" | "head">,
    kept: CheckReports | undefined,
): boolean {
    const failed = failedAddresses(pull);
    if (failed.length === 0) {
        return false;
    }
    if (kept === undefined || kept.head !== pull.head) {
        return true;
    }
    return !kept.reading && failed.some((url) => !kept.asked.includes(url));
}

/** The reports as asked now: being read, with what was read at the same head still shown. */
export function reportsAsked(
    pull: Pick<Pull, "checks" | "head">,
    kept: CheckReports | undefined,
): CheckReports {
    const said = kept?.head === pull.head ? kept.said : NO_REPORTS;
    return { head: pull.head, asked: failedAddresses(pull), reading: true, said };
}

/** Whether an answer to `asked` still belongs: nothing was asked since. */
export function answerBelongs(kept: CheckReports | undefined, asked: CheckReports): boolean {
    return kept === asked;
}

/**
 * The reports once the core answered with the failed checks, or gave no answer (`null`): what
 * each reported is added by its address, and nothing is asked again for these failures.
 */
export function reportsRead(asked: CheckReports, checks: Check[] | null): CheckReports {
    const said = { ...asked.said };
    for (const check of checks ?? []) {
        if (check.url && check.summary) {
            said[check.url] = check.summary;
        }
    }
    return { ...asked, reading: false, said };
}

/** What `check` reported, if it failed and that was read. */
export function reportOf(check: Check, said: Record<string, string>): string | null {
    return check.outcome === "failed" && check.url ? (said[check.url] ?? null) : null;
}

/** One line under what failed: what one or more checks reported, and which where several failed. */
export interface FailureReport {
    /** The checks that reported it, where more than one failed: "Test, Lint". */
    names: string | null;
    said: string;
}

/**
 * What the failed checks reported, a line each, in their order. Checks that reported the same,
 * as a matrix's jobs whose step exited alike, share a line; the names are left out where only one
 * check failed, as the line above names it.
 */
export function failureReports(failed: Check[], said: Record<string, string>): FailureReport[] {
    const lines: { names: string[]; said: string }[] = [];
    for (const check of failed) {
        const report = reportOf(check, said);
        if (report === null) {
            continue;
        }
        const same = lines.find((line) => line.said === report);
        if (same) {
            same.names.push(check.name);
        } else {
            lines.push({ names: [check.name], said: report });
        }
    }
    const several = failed.length > 1;
    return lines.map((line) => ({
        names: several ? [...new Set(line.names)].join(", ") : null,
        said: line.said,
    }));
}
