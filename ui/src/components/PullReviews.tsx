import { useCallback, useEffect, useMemo, useState } from "react";
import { draftIntoTask } from "../actions";
import { api } from "../api";
import type { PullUnderReview, ReviewList, ReviewListKind } from "../api/types";
import { problemOf } from "../branchPrefix";
import { type FileInDiff, splitDiff } from "../diff";
import { issueLeavesOut } from "../issueHtml";
import { pullState } from "../pulls";
import {
    ageSaid,
    decisionSaid,
    draftKey,
    EMPTY_LISTS,
    entryLine,
    FIRST_VIEW,
    pullWorkMessage,
    REVIEW_LISTS,
    type ReviewDraft,
    type ReviewTab,
    reviewRowsShown,
    reviewUnsent,
    verdictSaid,
    withoutReview,
} from "../reviewing";
import { skeletonWidth } from "../skeleton";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { BackIcon, IconButton, ReloadIcon } from "./IconButton";
import { UntrustedMarkdown } from "./Markdown";
import { ProgressBar } from "./ProgressBar";
import { PullFiles } from "./PullFiles";
import { PullGuide } from "./PullGuide";
import { SendReviewDialog } from "./SendReviewDialog";
import { Skeleton } from "./Skeleton";

/** How many skeleton rows hold a list's room while GitHub is asked: more than fit, cut off. */
const SKELETON_ROWS = 8;

/**
 * A repository's pull requests, in the centre in place of a session: three lists on one side
 * (those whose review is asked of the user, the user's own, every open one), and the one
 * picked on the other, read whole through the user's own `gh`: what it says, its conversation,
 * and its files with the threads on their lines, to comment on, answer, mark as viewed, send a
 * review of, or start a task on. Nothing is read on a timer: only when the view opens, when a
 * pull request is picked, on Refresh, and after something was sent. What others wrote is drawn
 * only as `UntrustedMarkdown`, never as HTML of its own, and never in a view or a frame.
 */
export function PullReviews({ project }: { project: string }) {
    const view = useStore((state) => state.reviewViews[project] ?? FIRST_VIEW);
    const setReviewView = useStore((state) => state.setReviewView);
    // Goes up for every reading asked for: Refresh, or once something was sent.
    const [asked, setAsked] = useState(0);
    const readAgain = useCallback(() => setAsked((count) => count + 1), []);
    const list = useReviewList(project, view.kind, asked);
    const read = useReviewPull(project, view.picked, asked);
    return (
        <article className="session reviews" aria-label={`Pull requests of ${project}`}>
            <ReviewsHead
                project={project}
                reading={list.reading || read.reading}
                onRefresh={readAgain}
            />
            <div className="reviews-main">
                <section className="reviews-side" aria-label="Pull requests">
                    <ListTabs
                        kind={view.kind}
                        onKind={(kind) => setReviewView(project, { kind })}
                    />
                    <ListRows
                        kind={view.kind}
                        list={list.list}
                        reading={list.reading}
                        picked={view.picked}
                        onPick={(picked) => setReviewView(project, { picked })}
                    />
                </section>
                <section className="reviews-detail" aria-live="polite">
                    <PullShown
                        project={project}
                        picked={view.picked}
                        read={read}
                        tab={view.tab}
                        onTab={(tab) => setReviewView(project, { tab })}
                        onChanged={readAgain}
                    />
                </section>
            </div>
        </article>
    );
}

interface HeadProps {
    project: string;
    reading: boolean;
    onRefresh(): void;
}

/** The repository, a way back to the session the view replaced, and a way to read again. */
function ReviewsHead({ project, reading, onRefresh }: HeadProps) {
    const reviewBack = useStore((state) => state.reviewBack);
    const back = useStore((state) => state.reviewing?.back ?? null);
    return (
        <header className="session-head reviews-head">
            <div className="session-actions">
                <IconButton label="Read them again from GitHub" onClick={onRefresh}>
                    <ReloadIcon />
                </IconButton>
                <IconButton
                    label={back === null ? "Back" : "Back to the session you came from"}
                    onClick={() => void reviewBack(api)}
                >
                    <BackIcon />
                </IconButton>
            </div>
            <p className="crumbs">{project} / pull requests</p>
            <h1>Pull requests</h1>
            {/* Laid over the header's edge, so that nothing moves when it comes and goes. */}
            {reading && <ProgressBar label="Asking GitHub" share={null} />}
        </header>
    );
}

/** The three lists, as tabs. */
function ListTabs({ kind, onKind }: { kind: ReviewListKind; onKind(kind: ReviewListKind): void }) {
    return (
        <div className="reviews-tabs" role="tablist" aria-label="Which pull requests">
            {REVIEW_LISTS.map(([value, label]) => (
                <button
                    key={value}
                    type="button"
                    role="tab"
                    className="reviews-tab"
                    aria-selected={value === kind}
                    onClick={() => onKind(value)}
                >
                    {label}
                </button>
            ))}
        </div>
    );
}

interface RowsProps {
    kind: ReviewListKind;
    list: ReviewList | null;
    reading: boolean;
    picked: number | null;
    onPick(number: number): void;
}

/**
 * The pull requests of a list, each its title and what it stands at on one line under it. While
 * GitHub is asked for the list, skeleton rows as tall as its rows stand in its place, so that the
 * pull requests take it without anything popping in (`reviewRowsShown`).
 */
function ListRows({ kind, list, reading, picked, onPick }: RowsProps) {
    const now = Date.now() / 1000;
    const shown = reviewRowsShown(list, reading);
    if (shown === "reading") {
        return <SkeletonRows />;
    }
    if (list === null) {
        return <p className="reviews-note" />;
    }
    if (list.unavailable !== null) {
        return (
            <p className="reviews-note">No pull requests can be listed here: {list.unavailable}</p>
        );
    }
    if (shown === "empty") {
        return <p className="reviews-note">{EMPTY_LISTS[kind]}</p>;
    }
    return (
        <>
            {list.checks_unread !== null && (
                <p className="reviews-note">Checks could not be counted: {list.checks_unread}</p>
            )}
            <ul className="issues-list reviews-list">
                {list.pulls.map((entry) => (
                    <li key={entry.number}>
                        <button
                            type="button"
                            className="issue-row"
                            aria-current={entry.number === picked}
                            onClick={() => onPick(entry.number)}
                        >
                            <span className="issue-row-title">{entry.title}</span>
                            <span className="issue-row-line">{entryLine(entry, now)}</span>
                        </button>
                    </li>
                ))}
            </ul>
        </>
    );
}

/**
 * Rows as tall as a list's, a title over two lines beside what it stands at, in the list's place
 * while GitHub is asked; the head's bar says it is asked.
 */
function SkeletonRows() {
    return (
        <ul className="issues-list issues-list-skeleton reviews-list" aria-busy={true}>
            {Array.from({ length: SKELETON_ROWS }, (_, at) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: the rows are alike and never move.
                <li key={at} aria-hidden="true">
                    <span className="issue-row">
                        <span className="issue-row-title">
                            <Skeleton width="100%" />
                            <Skeleton width={skeletonWidth(at, 40, 15)} />
                        </span>
                        {/* Each in a span of its own, so that each is a line of words tall. */}
                        <span className="issue-row-line">
                            <span className="reviews-skeleton-line">
                                <Skeleton width={skeletonWidth(at, 90, -10)} />
                            </span>
                            <span className="reviews-skeleton-line">
                                <Skeleton width={skeletonWidth(at, 50, 10)} />
                            </span>
                        </span>
                    </span>
                </li>
            ))}
        </ul>
    );
}

interface ShownProps {
    project: string;
    picked: number | null;
    read: PullRead;
    tab: ReviewTab;
    onTab(tab: ReviewTab): void;
    onChanged(): void;
}

/** The pull request picked, read whole, or why it is not shown yet. */
function PullShown({ project, picked, read, tab, onTab, onChanged }: ShownProps) {
    if (picked === null) {
        return <p className="reviews-note">Pick a pull request to read it here.</p>;
    }
    if (read.pull === null) {
        return (
            <p className="reviews-note">
                {read.problem === null
                    ? `Reading #${picked}…`
                    : `#${picked} could not be read: ${read.problem}`}
            </p>
        );
    }
    // A key per pull request, so that what was folded or ticked in one stays with it.
    return (
        <PullRead
            key={`${project}#${picked}`}
            project={project}
            pull={read.pull}
            problem={read.problem}
            tab={tab}
            onTab={onTab}
            onChanged={onChanged}
        />
    );
}

interface ReadProps {
    project: string;
    pull: PullUnderReview;
    /** Why reading it again failed, while what was read before stays shown. */
    problem: string | null;
    tab: ReviewTab;
    onTab(tab: ReviewTab): void;
    onChanged(): void;
}

function PullRead({ project, pull, problem, tab, onTab, onChanged }: ReadProps) {
    const diffs = useMemo(() => splitDiff(pull.diff), [pull.diff]);
    const [sending, setSending] = useState(false);
    const shown = useShownOnce(tab);
    const tabs: [ReviewTab, string][] = [
        ["conversation", `Conversation (${pull.conversation.length})`],
        ["guide", "Guide"],
        ["files", `Files (${pull.files.length})`],
    ];
    return (
        <div className="review-pull">
            <PullHead pull={pull} />
            {problem !== null && (
                <p className="review-cut">It could not be read again: {problem}</p>
            )}
            <div className="reviews-tabs review-pull-tabs" role="tablist" aria-label="What to read">
                {tabs.map(([value, label]) => (
                    <button
                        key={value}
                        type="button"
                        role="tab"
                        className="reviews-tab"
                        aria-selected={value === tab}
                        onClick={() => onTab(value)}
                    >
                        {label}
                    </button>
                ))}
            </div>
            {/*
             * Each stays mounted, those not shown hidden, so that going to another tab and back
             * loses nothing: what is folded, a comment or a reply being written, where each was
             * scrolled to. The guide and the files are drawn once they are first shown: the
             * guide kept is read then.
             */}
            <div className="review-scroll" role="tabpanel" hidden={tab !== "conversation"}>
                <Conversation pull={pull} />
            </div>
            <div className="review-scroll" role="tabpanel" hidden={tab !== "guide"}>
                {shown.has("guide") && (
                    <PullGuide project={project} pull={pull} diffs={diffs} onChanged={onChanged} />
                )}
            </div>
            <div className="review-scroll" role="tabpanel" hidden={tab !== "files"}>
                {shown.has("files") && (
                    <PullFiles project={project} pull={pull} diffs={diffs} onChanged={onChanged} />
                )}
            </div>
            <ReviewBottom
                project={project}
                pull={pull}
                diffs={diffs}
                onSend={() => setSending(true)}
            />
            {sending && (
                <SendReviewDialog
                    project={project}
                    pull={pull}
                    diffs={diffs}
                    onClose={() => setSending(false)}
                    onRead={() => {
                        setSending(false);
                        onChanged();
                    }}
                />
            )}
        </div>
    );
}

/** The tabs shown so far, `tab` among them: each is drawn once first shown, then kept. */
function useShownOnce(tab: ReviewTab): ReadonlySet<ReviewTab> {
    const [shown, setShown] = useState<ReadonlySet<ReviewTab>>(() => new Set([tab]));
    if (shown.has(tab)) {
        return shown;
    }
    const now = new Set([...shown, tab]);
    setShown(now);
    return now;
}

/** The pull request's title, who opened it, its branches, where it stands, and its address. */
function PullHead({ pull }: { pull: PullUnderReview }) {
    const report = useStore((state) => state.report);
    const line = [
        pull.author === "" ? "a deleted account" : pull.author,
        `${pull.head} → ${pull.base}`,
        pullState(pull),
        decisionSaid(pull.review),
    ].filter((part) => part !== null);
    return (
        <div className="review-pull-head">
            <div className="review-pull-title-row">
                <h2 className="review-pull-title">
                    {pull.title} <span className="review-pull-number">#{pull.number}</span>
                </h2>
                <button
                    type="button"
                    className="button"
                    title={`Opens ${pull.url}`}
                    onClick={() => api.openLink(pull.url).catch(report)}
                >
                    Open on GitHub
                </button>
            </div>
            <p className="review-pull-line">
                {line.join(" · ")}
                {pull.fork && (
                    <span
                        className="review-fork"
                        title="It comes from another repository: its branch is not here, and a task can only work on a copy of it"
                    >
                        fork
                    </span>
                )}
            </p>
            {pull.cut !== null && <p className="review-cut">{pull.cut}</p>}
        </div>
    );
}

/**
 * What the pull request says, then every review and comment, oldest first, then its commits.
 * Anyone could have written them: they are drawn as GitHub draws them, nothing run or loaded.
 */
function Conversation({ pull }: { pull: PullUnderReview }) {
    const now = Date.now() / 1000;
    const leftOut = useMemo(
        () =>
            issueLeavesOut({
                body: pull.body,
                comments: pull.conversation.map((item) => ({ ...item, hidden: null })),
            }),
        [pull],
    );
    return (
        <div className="review-conversation">
            {leftOut && (
                <p className="review-left-out">
                    Parts of what is said here are not shown; Open on GitHub shows them.
                </p>
            )}
            <section className="review-said" aria-label="Description">
                <p className="review-said-head">
                    {pull.author || "A deleted account"} opened #{pull.number}
                </p>
                {pull.body.trim() === "" ? (
                    <p className="reviews-note">No description.</p>
                ) : (
                    <UntrustedMarkdown text={pull.body} />
                )}
            </section>
            {pull.conversation.map((item, index) => (
                <section
                    // Reviews and comments have no id here; their order never changes.
                    // biome-ignore lint/suspicious/noArrayIndexKey: oldest first, only added to
                    key={index}
                    className="review-said"
                    aria-label={`${verdictSaid(item.verdict)} by ${item.author || "a deleted account"}`}
                >
                    <p className="review-said-head">
                        {item.author || "A deleted account"} {verdictSaid(item.verdict)},{" "}
                        {ageSaid(item.created_at, now)}
                    </p>
                    {item.body.trim() !== "" && <UntrustedMarkdown text={item.body} />}
                </section>
            ))}
            <section className="review-commits" aria-label="Commits">
                <h3>
                    {pull.commits.length} {pull.commits.length === 1 ? "commit" : "commits"}
                </h3>
                <ul>
                    {pull.commits.map((commit) => (
                        <li key={commit.oid}>
                            <code className="review-oid">{commit.oid.slice(0, 7)}</code>{" "}
                            {commit.headline}{" "}
                            <span className="review-commit-author">{commit.author}</span>
                        </li>
                    ))}
                </ul>
            </section>
        </div>
    );
}

interface BottomProps {
    project: string;
    pull: PullUnderReview;
    diffs: FileInDiff[];
    onSend(): void;
}

/** The comments made so far, and what can be done with them and the pull request. */
function ReviewBottom({ project, pull, diffs, onSend }: BottomProps) {
    const words = useWords();
    const key = draftKey(project, pull.number);
    const draft = useStore((state) => state.reviewDrafts[key]);
    const editReviewDraft = useStore((state) => state.editReviewDraft);
    const report = useStore((state) => state.report);
    const [working, setWorking] = useState(false);
    const count = draft?.comments.length ?? 0;
    const unsent = draft !== undefined && reviewUnsent(draft);
    const work = () => {
        setWorking(true);
        workOn(project, pull, diffs, draft)
            .catch(report)
            .finally(() => setWorking(false));
    };
    return (
        <div className="reviews-bottom">
            <span className="reviews-count">
                {count === 0
                    ? "Press a line's number to comment on it."
                    : `${count} ${count === 1 ? "comment" : "comments"} not sent`}
            </span>
            <button
                type="button"
                className="changes-refresh"
                disabled={!unsent}
                title="Drops the summary, the verdict and the comments on lines; replies being written stay"
                onClick={() =>
                    editReviewDraft(key, pull.head_oid, (now) => withoutReview(now, pull.head_oid))
                }
            >
                Discard
            </button>
            <button type="button" className="button" onClick={onSend}>
                Send review…
            </button>
            <button
                type="button"
                className="button button-primary"
                disabled={working}
                title={`Opens a ${words.terms.task} on its ${words.terms.branch} with the threads picked, or its ${words.terms.task} if one is on it, with a message for you to read and send`}
                onClick={work}
            >
                Work on this pull request
            </button>
        </div>
    );
}

/**
 * Hands the pull request to an agent: a message naming it, with the threads picked and the
 * user's own comments, goes into the box of the latest session of the task already on its
 * branch, or a new session there, or else of a new task on its branch. Never sent: the user
 * reads it first.
 */
async function workOn(
    project: string,
    pull: PullUnderReview,
    diffs: FileInDiff[],
    draft: ReviewDraft | undefined,
) {
    const work = await api.projectReviewWork(project, pull.number);
    const message = pullWorkMessage(pull, work.fork, pull.threads, draft, diffs);
    if (work.task === null) {
        useStore.getState().startFromPull(project, {
            number: pull.number,
            title: pull.title,
            head: work.head,
            fork: work.fork,
            prompt: message,
        });
        return;
    }
    await draftIntoTask(project, work.task, message);
}

/**
 * A list as GitHub last gave it, `null` before the first answer, and whether it is asked: from
 * the moment its tab is chosen, before the reading starts, until GitHub answers for that tab.
 */
function useReviewList(project: string, kind: ReviewListKind, asked: number) {
    const report = useStore((state) => state.report);
    const [read, setRead] = useState<{ kind: ReviewListKind; list: ReviewList } | null>(null);
    const [reading, setReading] = useState(true);
    // The list whose reading ended last, answered or failed.
    const [ended, setEnded] = useState<ReviewListKind | null>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked exists to trigger a reading
    useEffect(() => {
        let current = true;
        setReading(true);
        api.projectReviewList(project, kind)
            .then((list) => current && setRead({ kind, list }))
            .catch((error: unknown) => current && report(error))
            .finally(() => {
                if (current) {
                    setReading(false);
                    setEnded(kind);
                }
            });
        return () => {
            current = false;
        };
    }, [project, kind, asked, report]);
    // Another list's pull requests are never shown under this one's tab.
    return { list: read?.kind === kind ? read.list : null, reading: reading || ended !== kind };
}

/** A pull request as read: what was read of it, why it could not be, and whether it is asked. */
interface PullRead {
    pull: PullUnderReview | null;
    problem: string | null;
    reading: boolean;
}

/**
 * Pull request `number` read whole, read again when another is picked or `asked` goes up.
 * What was read of it stays on screen, in full, while it is read again.
 */
function useReviewPull(project: string, number: number | null, asked: number): PullRead {
    const [read, setRead] = useState<{
        key: string;
        pull: PullUnderReview | null;
        problem: string | null;
    } | null>(null);
    const [reading, setReading] = useState(false);
    const key = `${project}#${number ?? ""}`;
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked exists to trigger a reading
    useEffect(() => {
        if (number === null) {
            return;
        }
        let current = true;
        setReading(true);
        api.projectReviewPull(project, number)
            .then((pull) => current && setRead({ key, pull, problem: null }))
            .catch(
                (error: unknown) =>
                    current &&
                    setRead((before) => ({
                        key,
                        // A pull request read before stays; a reading that failed is said.
                        pull: before?.key === key ? before.pull : null,
                        problem: problemOf(error),
                    })),
            )
            .finally(() => current && setReading(false));
        return () => {
            current = false;
        };
    }, [key, asked]);
    const mine = read?.key === key ? read : null;
    return {
        pull: mine?.pull ?? null,
        problem: mine?.problem ?? null,
        reading: number !== null && reading,
    };
}
