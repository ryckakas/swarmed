import { type ReactNode, useState } from "react";
import { api } from "../api";
import type { Check, Pull, Task } from "../api/types";
import { type CheckReports, failureReports, NO_REPORTS } from "../checkReports";
import { membersOf } from "../groups";
import { mergeable } from "../merging";
import { pullFixesSaid } from "../pullFixes";
import {
    checksSummary,
    conflicting,
    failedChecks,
    failureSaid,
    foldedPullSaid,
    type PullMark,
    pullMark,
    pullState,
    pullTone,
    pullTooltip,
    reviewSaid,
    sendingSaid,
} from "../pulls";
import { putAwayBesidePull } from "../putAway";
import { useStore } from "../store";
import { useNow } from "../useNow";
import { useCheckReports, usePull, usePullFixes, useReadPullOnce } from "../usePull";
import { useWords } from "../useWords";
import { capitalized } from "../wording";
import { Checks, OutcomeIcon } from "./Checks";
import { OpenOutIcon } from "./IconButton";
import { MergeDialog } from "./MergeDialog";
import { macOnly, onMacOnly } from "./OnTheMac";
import { FoldBody, FoldButton, usePanelFolded } from "./PanelFold";
import { PutAwayButton } from "./PutAway";
import { Skeleton } from "./Skeleton";

/**
 * A task's pull request in the sidebar: its number, coloured by how its checks stand. What it
 * shows is what the core last read; the core follows it. On a group task's row, `repository`
 * names the member whose it is, before its number.
 */
export function PullBadge(props: { project: string; task: Task; repository?: string }) {
    const { project, task, repository } = props;
    const words = useWords();
    const pull = usePull(task);
    const report = useStore((state) => state.report);
    if (!pull) {
        return null;
    }
    const said = pullTooltip(pull, words, repository ?? null);
    return (
        <button
            type="button"
            className="pull-badge"
            data-tone={pullTone(pull)}
            data-state={pull.state}
            title={said}
            aria-label={said}
            onClick={() => openPull(project, task.name, pull.url).catch(report)}
        >
            <PullMarkIcon mark={pullMark(pull)} />
            {/* Both left out in a narrow sidebar, where the number alone stands for it (#500). */}
            {repository !== undefined && <span className="pull-repository">{repository}</span>}
            <span className="pull-hash">#</span>
            {pull.number}
        </button>
    );
}

/**
 * On a group task's row, each member's pull request, by its repository, in the group's order:
 * the group task has none of its own.
 */
export function MemberPullBadges({ task }: { task: Task }) {
    const projects = useStore((state) => state.projects);
    return (
        <>
            {membersOf(projects, task.id).map(({ repository, task: member }) => (
                <PullBadge
                    key={member.id}
                    project={repository.name}
                    task={member}
                    repository={repository.name}
                />
            ))}
        </>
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

/**
 * A task's pull request in the task panel: where it stands and what the reviewers decided, its
 * title, what holds it back (what failed and what that reported, a conflict with its base) with
 * one way to put all of it into the message box of the session on screen, its checks, and one row
 * of what to do next: read its guide, merge it, put the task away. Opening the panel asks for it
 * once, and a failure it shows for what it reported. A member's card in its group task's panel
 * leaves putting away out (`putAway`): that would put every member away, which the group's own
 * card offers. All of it folds away under its number, which then says how its checks stand.
 */
export function PullSection(props: { project: string; task: Task; putAway?: boolean }) {
    const { project, task, putAway = true } = props;
    const words = useWords();
    useReadPullOnce(project, task);
    const pull = usePull(task);
    const reports = useCheckReports(project, task, pull);
    const report = useStore((state) => state.report);
    const sessionId = useStore((state) => state.selectedSessionId);
    const fixing = useStore((state) => state.settings?.fix_pull_requests === true);
    const folded = useStore((state) => state.failuresFolded.includes(task.id));
    const toggleFailuresFolded = useStore((state) => state.toggleFailuresFolded);
    const away = usePanelFolded("pull", task.id);
    const [merging, setMerging] = useState<Pull | null>(null);
    if (!pull) {
        return null;
    }
    const open = (check: string | null) =>
        api.taskPullOpen(project, task.name, check).catch(report);
    const failed = failedChecks(pull);
    const conflict = conflicting(pull);
    return (
        <section className="pull" aria-label={capitalized(words.terms.pullRequest)}>
            <PullHead pull={pull} taskId={task.id} folded={away} onOpen={() => void open(null)} />
            <FoldBody folded={away}>
                <button
                    type="button"
                    className="pull-title"
                    title={`Opens #${pull.number} on GitHub`}
                    onClick={() => void open(null)}
                >
                    {pull.title}
                </button>
                {(failed.length > 0 || conflict) && (
                    <PullFailure
                        failed={failed}
                        base={conflict ? pull.base : null}
                        reports={reports}
                        folded={folded}
                        onFold={() => toggleFailuresFolded(task.id)}
                        onLog={(name) => void open(name)}
                    >
                        {sessionId !== null && (
                            <SendFailure
                                project={project}
                                task={task.name}
                                sessionId={sessionId}
                                pull={pull}
                                primary={true}
                            />
                        )}
                    </PullFailure>
                )}
                <Checks
                    pull={pull}
                    summary={checksSummary(pull)}
                    reported={reports?.said ?? NO_REPORTS}
                    onOpen={(name) => void open(name)}
                />
                <PullNotes pull={pull} />
                {fixing && pull.state === "open" && <PullFixesLine project={project} task={task} />}
                <PullActions
                    project={project}
                    task={task}
                    pull={pull}
                    putAway={putAway}
                    onMerge={() => setMerging(pull)}
                />
            </FoldBody>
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

interface HeadProps {
    pull: Pull;
    taskId: number;
    /** Whether the rest of the card is folded away, which then has its checks said here. */
    folded: boolean;
    onOpen(): void;
}

/**
 * Its number in the colour of where it stands, pressed to fold the rest of the card, what the
 * reviewers decided, how its checks stand while folded, and GitHub.
 */
function PullHead({ pull, taskId, folded, onOpen }: HeadProps) {
    const words = useWords();
    const checks = folded ? foldedPullSaid(pull) : null;
    return (
        <div className="pull-head">
            <FoldButton part="pull" id={taskId} what={`the ${words.terms.pullRequest}`}>
                <span className="pull-number" data-state={pull.state}>
                    <svg className="pull-number-mark" viewBox="0 0 16 16" aria-hidden="true">
                        {PULL_MARKS.merged}
                    </svg>
                    <span className="pull-numeral">#{pull.number}</span> {pullState(pull)}
                </span>
            </FoldButton>
            {pull.review && (
                <span className="pull-review" data-review={pull.review.toLowerCase()}>
                    {pull.review.toLowerCase() === "approved" && <OutcomeIcon outcome="passed" />}
                    {reviewSaid(pull.review)}
                </span>
            )}
            {checks && (
                <span className="pull-folded" title={checks.said}>
                    <OutcomeIcon outcome={checks.outcome} />
                    <span className="pull-folded-said">{checks.said}</span>
                </span>
            )}
            <button
                type="button"
                className="pull-github"
                aria-label={`Open ${words.terms.pullRequest} #${pull.number} on GitHub`}
                title={`Opens #${pull.number} on GitHub`}
                onClick={onOpen}
            >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <OpenOutIcon />
                </svg>
            </button>
        </div>
    );
}

/**
 * What GitHub says of it beside its checks: that it merges itself, and conflicts once it is no
 * longer open (an open one's are said above, with what holds it back).
 */
function PullNotes({ pull }: { pull: Pull }) {
    const conflicts = pull.conflicts && !conflicting(pull) ? "Conflicts with its base. " : "";
    const auto =
        pull.auto_merge && pull.state === "open"
            ? "Merges itself once its requirements are met."
            : "";
    const notes = `${conflicts}${auto}`.trim();
    return notes ? <p className="pull-notes">{notes}</p> : null;
}

/**
 * With the setting on, a quiet line under an open pull request: its failures, conflicts and
 * reviews go to the agent unasked, and how often they went in the last hour; or, paused past
 * the hourly cap, why, with Resume. What it says is kept by task in the store (`pullFixes`).
 * Until the task's first answer, the line it says with nothing kept holds its room, unseen, in
 * as many lines as it takes at the panel's width.
 */
function PullFixesLine({ project, task }: { project: string; task: Task }) {
    const words = useWords();
    const perHour = useStore((state) => state.settings?.fix_pull_requests_per_hour ?? 3);
    const resuming = useStore((state) => state.pullResuming.includes(task.id));
    const resumePullFixes = useStore((state) => state.resumePullFixes);
    const fixes = usePullFixes(project, task);
    const now = useNow(typeof fixes?.last_sent_at === "number", 60_000);
    if (fixes === undefined) {
        return (
            <p className="pull-fixes" aria-busy={true}>
                <span className="unseen">Reading whether its news goes to the agent unasked…</span>
                <Skeleton words={pullFixesSaid(null, perHour, 0, words)} />
            </p>
        );
    }
    const said = pullFixesSaid(fixes, perHour, Math.floor(now / 1000), words);
    if (!fixes?.paused) {
        return <p className="pull-fixes">{said}</p>;
    }
    const resumeNow = () => void resumePullFixes(api, project, task.name, task.id);
    return (
        <div className="pull-fixes pull-fixes-paused" role="status">
            <p className="pull-fixes-said">{said}</p>
            <button
                type="button"
                className="button"
                disabled={resuming}
                title="Sends what comes from now on; what came while paused is not sent"
                onClick={resumeNow}
            >
                Resume
            </button>
        </div>
    );
}

interface ActionsProps {
    project: string;
    task: Task;
    pull: Pull;
    /** Whether putting the task away stands in the row, as it does but in a group's member card. */
    putAway: boolean;
    onMerge(): void;
}

/**
 * What to do next, in one row: read the guide, merge (the main step, while it can be), and put
 * the task away, which the panel offers apart once the pull request merged.
 */
function PullActions({ project, task, pull, putAway, onMerge }: ActionsProps) {
    const words = useWords();
    const showReviews = useStore((state) => state.showReviews);
    const setReviewView = useStore((state) => state.setReviewView);
    // The review view of its repository, on this pull request, at its guide.
    const guide = () => {
        showReviews(project);
        setReviewView(project, { picked: pull.number, tab: "guide" });
    };
    return (
        <div className="pull-actions">
            <button
                type="button"
                className="button"
                title={`Opens the ${words.terms.pullRequest} to review, at a guided reading of it an agent writes from its diff`}
                onClick={guide}
            >
                Guide
            </button>
            {mergeable(pull) && (
                <button
                    type="button"
                    className="button button-primary pull-merge"
                    title={`Merges the ${words.terms.pullRequest} on GitHub, or has GitHub merge it once its requirements are met`}
                    onClick={onMerge}
                >
                    <svg className="button-icon" viewBox="0 0 16 16" aria-hidden="true">
                        {PULL_MARKS.merged}
                    </svg>
                    Merge…
                </button>
            )}
            {putAway && putAwayBesidePull(task, pull) && (
                <PutAwayButton project={project} task={task} />
            )}
        </div>
    );
}

/**
 * Puts what holds a task's pull request back, its failed checks with the last lines of their logs
 * and a conflict with its base, into a session's message box, for the user to read and send.
 * Nothing reaches the agent unasked.
 */
/**
 * Opens a task's pull request in the browser: from Swarmed's own window, the Mac's, which finds
 * it as the user's `gh` does; from a window elsewhere, a tab of its own browser, by its address.
 */
function openPull(project: string, task: string, url: string): Promise<void> {
    return onMacOnly("task_pull_open") ? api.openLink(url) : api.taskPullOpen(project, task, null);
}

export function SendFailure(props: {
    project: string;
    task: string;
    sessionId: number;
    /** The pull request as last read, which says what goes. */
    pull: Pull;
    /** Drawn as the main step, where it is the one thing to do about what holds it back. */
    primary?: boolean;
}) {
    const { project, task, sessionId, pull, primary = false } = props;
    const words = useWords();
    const said = sendingSaid(pull, words);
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
            className={primary ? "button button-primary" : "button"}
            disabled={state === "reading"}
            title={said.title}
            onClick={put}
            {...macOnly("task_pull_failure")}
        >
            {state === "ready" && (
                <svg className="button-icon" viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M2 8h9M8 4.5L11.5 8 8 11.5M13.5 3v10" />
                </svg>
            )}
            {state === "reading"
                ? said.reading
                : state === "done"
                  ? "In the message box"
                  : words.sendToSession}
        </button>
    );
}

/**
 * What the failed checks reported, a line each under what failed, and a line that says so while
 * it is read: what was read stays as it is. Anyone's text, drawn as text only.
 */
function FailureReports({ failed, reports }: { failed: Check[]; reports: CheckReports }) {
    const them = failed.length === 1 ? "it" : "they";
    return (
        <>
            {failureReports(failed, reports.said).map((line) => (
                <span key={line.said} className="pull-failure-report">
                    {line.names && (
                        <span className="pull-failure-report-names">{line.names}: </span>
                    )}
                    {line.said}
                </span>
            ))}
            {reports.reading && (
                <span className="pull-failure-reading">Reading what {them} reported…</span>
            )}
        </>
    );
}

interface FailureProps {
    /** Its failed checks, if any. */
    failed: Check[];
    /** The name of the base it conflicts with, while it is open; `null` when it does not. */
    base: string | null;
    /** What they reported, as far as it was asked at this commit. */
    reports: CheckReports | null;
    /** Whether what failed is folded to its headline, kept by task in the store. */
    folded: boolean;
    onFold(): void;
    onLog(name: string): void;
    /** The way to hand all of it to the session on screen, where there is one. */
    children: ReactNode;
}

/**
 * What holds it back, set apart in clay above the checks: what failed, with what it reported
 * under it, and a conflict with its base; and the things to do about it: hand all of it to the
 * agent at once, or read the log of the first that failed. Its headline folds what failed away,
 * so that a long list of failures does not push the rest of the card out of sight; folded, the
 * headline and the things to do stay.
 */
function PullFailure({ failed, base, reports, folded, onFold, onLog, children }: FailureProps) {
    const [first] = failed;
    const more = failed.length > 1 ? failed.map((check) => check.name).join(", ") : first?.workflow;
    const [them, they] =
        failed.length === 1 ? ["the failed check", "it"] : ["the failed checks", "they"];
    return (
        <div className="pull-failure">
            {first && (
                <p className="pull-failure-said">
                    <svg className="pull-failure-mark" viewBox="0 0 16 16" aria-hidden="true">
                        <path d="M4.5 4.5l7 7M11.5 4.5l-7 7" />
                    </svg>
                    <span className="pull-failure-words">
                        <button
                            type="button"
                            className="pull-failure-head"
                            aria-expanded={!folded}
                            title={
                                folded
                                    ? `Shows ${them} and what ${they} reported`
                                    : `Folds ${them} away`
                            }
                            onClick={onFold}
                        >
                            <strong>{failureSaid(failed)}</strong>
                            <svg
                                className="pull-fold-chevron"
                                viewBox="0 0 10 10"
                                aria-hidden="true"
                                data-open={!folded}
                            >
                                <path d="M3.5 1.5 7 5 3.5 8.5" />
                            </svg>
                        </button>
                        {!folded && more && <span className="pull-failure-names">{more}</span>}
                        {!folded && reports && <FailureReports failed={failed} reports={reports} />}
                    </span>
                </p>
            )}
            {base !== null && <ConflictSaid base={base} />}
            <div className="pull-failure-actions">
                {children}
                {first && (
                    <button
                        type="button"
                        className="button"
                        title={`Opens the details of ${first.name}`}
                        onClick={() => onLog(first.name)}
                    >
                        Log
                        <svg className="button-icon" viewBox="0 0 16 16" aria-hidden="true">
                            <OpenOutIcon />
                        </svg>
                    </button>
                )}
            </div>
        </div>
    );
}

/** That the branch conflicts with its base, named under it as GitHub does: text only. */
function ConflictSaid({ base }: { base: string }) {
    return (
        <p className="pull-failure-said">
            <svg className="pull-failure-mark" viewBox="0 0 16 16" aria-hidden="true">
                {PULL_MARKS.merged}
            </svg>
            <span className="pull-failure-words">
                <strong>Conflicts with its base</strong>
                {base && <span className="pull-failure-names">{base}</span>}
            </span>
        </p>
    );
}
