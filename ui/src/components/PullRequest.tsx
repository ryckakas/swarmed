import { type ReactNode, useState } from "react";
import { api } from "../api";
import type { Check, Pull, Task } from "../api/types";
import { mergeable } from "../merging";
import {
    CHECKS_SEARCHED_FROM,
    checksBar,
    checksSummary,
    countsInOrder,
    failedChecks,
    failureSaid,
    listedChecks,
    type PullMark,
    pullMark,
    pullState,
    pullTone,
    pullTooltip,
    reviewSaid,
} from "../pulls";
import { useStore } from "../store";
import { usePull, useReadPullOnce } from "../usePull";
import { useWords } from "../useWords";
import { capitalized } from "../wording";
import { MergeDialog } from "./MergeDialog";

/**
 * A task's pull request in the sidebar: its number, coloured by how its checks stand. What it
 * shows is what the core last read; the core follows it.
 */
export function PullBadge({ project, task }: { project: string; task: Task }) {
    const words = useWords();
    const pull = usePull(task);
    const report = useStore((state) => state.report);
    if (!pull) {
        return null;
    }
    return (
        <button
            type="button"
            className="pull-badge"
            data-tone={pullTone(pull)}
            data-state={pull.state}
            title={pullTooltip(pull, words)}
            aria-label={pullTooltip(pull, words)}
            onClick={() => api.taskPullOpen(project, task.name, null).catch(report)}
        >
            <PullMarkIcon mark={pullMark(pull)} />
            {/* Left out in a narrow sidebar, where the number alone stands for it (#500). */}
            <span className="pull-hash">#</span>
            {pull.number}
        </button>
    );
}

/** The shape beside a pull request's number: a merge, a cross, a turning arc or a tick. */
function PullMarkIcon({ mark }: { mark: PullMark | null }) {
    if (mark === null) {
        return null;
    }
    return (
        <svg className="pull-mark" data-mark={mark} viewBox="0 0 16 16" aria-hidden="true">
            {PULL_MARKS[mark]}
        </svg>
    );
}

const PULL_MARKS: Record<PullMark, ReactNode> = {
    merged: (
        <>
            <circle cx="4.5" cy="3.5" r="1.5" />
            <circle cx="4.5" cy="12.5" r="1.5" />
            <circle cx="11.5" cy="8" r="1.5" />
            <path d="M4.5 5v6M4.5 5c0 2 2 3 5.5 3" />
        </>
    ),
    failed: <path d="M4.5 4.5l7 7M11.5 4.5l-7 7" />,
    running: <path d="M8 1.5a6.5 6.5 0 1 1-6.5 6.5" />,
    passed: <path d="M3.5 8.5l3 3 6-7" />,
};

const OUTCOMES: Record<Check["outcome"], string> = {
    passed: "passed",
    failed: "failed",
    running: "running",
    skipped: "skipped",
};

/**
 * A task's pull request in the task panel: where it stands, each of its checks, and a way to
 * put the failed ones into the message box of the session on screen. Opening the panel asks
 * for it once.
 */
export function PullSection({ project, task }: { project: string; task: Task }) {
    const words = useWords();
    useReadPullOnce(project, task);
    const pull = usePull(task);
    const report = useStore((state) => state.report);
    const sessionId = useStore((state) => state.selectedSessionId);
    const showReviews = useStore((state) => state.showReviews);
    const setReviewView = useStore((state) => state.setReviewView);
    const [merging, setMerging] = useState<Pull | null>(null);
    if (!pull) {
        return null;
    }
    // The review view of its repository, on this pull request, at its guide.
    const guide = () => {
        showReviews(project);
        setReviewView(project, { picked: pull.number, tab: "guide" });
    };
    const open = (check: string | null) =>
        api.taskPullOpen(project, task.name, check).catch(report);
    const conflicts = pull.conflicts ? "Conflicts with its base. " : "";
    const auto =
        pull.auto_merge && pull.state === "open"
            ? "Merges itself once its requirements are met."
            : "";
    const notes = `${conflicts}${auto}`.trim();
    const failed = failedChecks(pull);
    return (
        <section className="pull" aria-label={capitalized(words.terms.pullRequest)}>
            <div className="pull-head">
                <span className="pull-number" data-state={pull.state}>
                    <span className="pull-numeral">#{pull.number}</span> {pullState(pull)}
                </span>
                {pull.review && (
                    <span className="pull-review" data-review={pull.review.toLowerCase()}>
                        {reviewSaid(pull.review)}
                    </span>
                )}
            </div>
            <button
                type="button"
                className="pull-title"
                title={`Opens #${pull.number} on GitHub`}
                onClick={() => void open(null)}
            >
                {pull.title}
            </button>
            {failed.length > 0 && (
                <PullFailure failed={failed} onLog={(name) => void open(name)}>
                    {sessionId !== null && (
                        <SendFailure project={project} task={task.name} sessionId={sessionId} />
                    )}
                </PullFailure>
            )}
            <Checks pull={pull} summary={checksSummary(pull)} onOpen={(name) => void open(name)} />
            {notes && <p className="pull-notes">{notes}</p>}
            <div className="pull-actions">
                {mergeable(pull) && (
                    <button
                        type="button"
                        className="button button-primary pull-merge"
                        title={`Merges the ${words.terms.pullRequest} on GitHub, or has GitHub merge it once its requirements are met`}
                        onClick={() => setMerging(pull)}
                    >
                        Merge…
                    </button>
                )}
                <button
                    type="button"
                    className="button"
                    title={`Opens the ${words.terms.pullRequest} to review, at a guided reading of it an agent writes from its diff`}
                    onClick={guide}
                >
                    Guide
                </button>
            </div>
            {merging && (
                <MergeDialog
                    project={project}
                    task={task}
                    opened={merging}
                    onClose={() => setMerging(null)}
                />
            )}
        </section>
    );
}

/**
 * Puts the failed checks of a task's pull request, with the last lines of their logs, into a
 * session's message box, for the user to read and send. Nothing reaches the agent unasked.
 */
export function SendFailure(props: { project: string; task: string; sessionId: number }) {
    const { project, task, sessionId } = props;
    const words = useWords();
    const report = useStore((state) => state.report);
    const draftFailure = useStore((state) => state.draftFailure);
    const [state, setState] = useState<"ready" | "reading" | "done">("ready");
    const put = () => {
        setState("reading");
        draftFailure(api, project, task, sessionId)
            .then(() => setState("done"))
            .catch((error: unknown) => {
                report(error);
                setState("ready");
            });
    };
    return (
        <button
            type="button"
            className="button"
            disabled={state === "reading"}
            title={`Puts the failed checks and the last lines of their logs into the message box, to read before sending to the ${words.terms.agent}`}
            onClick={put}
        >
            {state === "reading"
                ? "Reading the logs…"
                : state === "done"
                  ? "In the message box"
                  : `Send the failure to the ${words.terms.agent}`}
        </button>
    );
}

interface FailureProps {
    failed: Check[];
    onLog(name: string): void;
    /** The way to hand the failure to the session on screen, where there is one. */
    children: ReactNode;
}

/**
 * What failed, set apart in clay above the checks, with the two things to do about it: hand it to
 * the agent, or read the log of the first that failed.
 */
function PullFailure({ failed, onLog, children }: FailureProps) {
    const [first] = failed;
    if (!first) {
        return null;
    }
    const more = failed.length > 1 ? failed.map((check) => check.name).join(", ") : first.workflow;
    return (
        <div className="pull-failure">
            <p className="pull-failure-said">
                <svg className="pull-failure-mark" viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M4.5 4.5l7 7M11.5 4.5l-7 7" />
                </svg>
                <span className="pull-failure-words">
                    <strong>{failureSaid(failed)}</strong>
                    {more && <span className="pull-failure-names">{more}</span>}
                </span>
            </p>
            <div className="pull-failure-actions">
                {children}
                <button
                    type="button"
                    className="button"
                    title={`Opens the details of ${first.name}`}
                    onClick={() => onLog(first.name)}
                >
                    Log
                </button>
            </div>
        </div>
    );
}

interface ChecksProps {
    pull: Pull;
    /** How the checks stand, in a line: what is said for them while they are folded away. */
    summary: string;
    onOpen(name: string): void;
}

/**
 * The checks of a pull request: a line of counts over a bar cut by outcome, the counts pressed
 * to fold the list away or bring it back. A long list scrolls in a space of its own, so a
 * repository with dozens of checks does not push the rest of the panel out of sight.
 */
function Checks({ pull, summary, onOpen }: ChecksProps) {
    // Folded until the user says: the counts and the bar already tell what failed or runs.
    const [shown, setShown] = useState(false);
    const tone = pullTone(pull);
    if (pull.checks.length === 0) {
        return (
            <p className="pull-summary" data-tone={tone}>
                {summary}
            </p>
        );
    }
    return (
        <div className="pull-checks-part">
            <button
                type="button"
                className="pull-checks-head"
                aria-expanded={shown}
                aria-label={`Checks: ${summary}`}
                title={shown ? "Folds the checks away" : "Shows each check"}
                onClick={() => setShown(!shown)}
            >
                <svg
                    className="pull-fold-chevron"
                    viewBox="0 0 10 10"
                    aria-hidden="true"
                    data-open={shown}
                >
                    <path d="M3.5 1.5 7 5 3.5 8.5" />
                </svg>
                <span className="pull-checks-label">Checks</span>
                {countsInOrder(pull.checks).map(([outcome, count]) => (
                    <span key={outcome} className="pull-count" data-outcome={outcome}>
                        {count} {OUTCOMES[outcome]}
                    </span>
                ))}
            </button>
            <div className="pull-bar" aria-hidden="true">
                {checksBar(pull.checks).map(([outcome, count]) => (
                    <span key={outcome} data-outcome={outcome} style={{ flexGrow: count }} />
                ))}
            </div>
            {shown && <CheckList pull={pull} onOpen={onOpen} />}
        </div>
    );
}

/** What each outcome is called on the buttons that narrow the list to it. */
const OUTCOME_NAMES: Record<Check["outcome"], string> = {
    failed: "Failed",
    running: "Running",
    passed: "Passed",
    skipped: "Skipped",
};

/**
 * The checks, what failed first. Over the list, a button per outcome narrows it to that one,
 * and a long list has a line to find a check by name.
 */
function CheckList({ pull, onOpen }: { pull: Pull; onOpen(name: string): void }) {
    const [outcome, setOutcome] = useState<Check["outcome"] | null>(null);
    const [typed, setTyped] = useState("");
    const counts = countsInOrder(pull.checks);
    // An outcome no check has any more, after a re-run, narrows to nothing: it is let go.
    const narrowed = counts.some(([known]) => known === outcome) ? outcome : null;
    const listed = listedChecks(pull.checks, narrowed, typed);
    return (
        <>
            <div className="pull-check-filters">
                {counts.length > 1 &&
                    counts.map(([known, count]) => (
                        <button
                            key={known}
                            type="button"
                            className="pull-check-filter"
                            data-outcome={known}
                            aria-pressed={narrowed === known}
                            title={
                                narrowed === known
                                    ? "Shows every check again"
                                    : `Shows only what ${OUTCOME_NAMES[known].toLowerCase()}`
                            }
                            onClick={() => setOutcome(narrowed === known ? null : known)}
                        >
                            {OUTCOME_NAMES[known]} {count}
                        </button>
                    ))}
                {pull.checks.length >= CHECKS_SEARCHED_FROM && (
                    <input
                        className="key-input pull-check-search"
                        type="search"
                        aria-label="Find a check by name"
                        placeholder="Find a check"
                        spellCheck={false}
                        value={typed}
                        onChange={(event) => setTyped(event.target.value)}
                    />
                )}
            </div>
            <ul className="pull-checks">
                {listed.map((check) => (
                    // Two workflows may each have a job of the same name; their details differ.
                    <li key={`${check.workflow ?? ""}/${check.name}/${check.url ?? ""}`}>
                        <button
                            type="button"
                            className="pull-check"
                            data-outcome={check.outcome}
                            title={`Opens the details of ${check.name}`}
                            onClick={() => onOpen(check.name)}
                        >
                            <span className="pull-check-name">
                                {check.workflow && (
                                    <span className="pull-check-workflow">{check.workflow} / </span>
                                )}
                                {check.name}
                            </span>
                            <span className="pull-check-outcome">{OUTCOMES[check.outcome]}</span>
                        </button>
                    </li>
                ))}
                {listed.length === 0 && <li className="pull-check-none">No check matches.</li>}
            </ul>
        </>
    );
}
