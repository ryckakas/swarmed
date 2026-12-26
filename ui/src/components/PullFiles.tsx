import { type ReactNode, useCallback, useMemo, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { api } from "../api";
import type { PullUnderReview, ReviewFile, ReviewThread } from "../api/types";
import { type FileInDiff, splitPath } from "../diff";
import { commentsOn, type ReviewComment } from "../review";
import {
    aboveSaid,
    ageSaid,
    draftKey,
    lineKeys,
    pickedFirst,
    threadsAt,
    withDraftComment,
    withPick,
    withReply,
} from "../reviewing";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { DiffLines } from "./DiffRows";
import { UntrustedMarkdown } from "./Markdown";

/** What a thread needs to answer itself and be picked: the pull request it is on. */
export interface ThreadPlace {
    project: string;
    number: number;
    /** The head read, which a draft is begun on. */
    head: string;
    /** Reads the pull request again, once a reply went. */
    onChanged(): void;
}

interface Props {
    project: string;
    pull: PullUnderReview;
    /** Its diff, file by file. */
    diffs: FileInDiff[];
    onChanged(): void;
}

/**
 * A pull request's files, each opening into its diff with the threads on its lines, and a
 * Viewed box that sets GitHub's own mark at once, and is put back if that fails. A file marked
 * Viewed starts folded. Comments on lines go into the review draft, as on a task's diff.
 */
export function PullFiles({ project, pull, diffs, onChanged }: Props) {
    const report = useStore((state) => state.report);
    const byPath = useMemo(() => new Map(diffs.map((diff) => [diff.path, diff])), [diffs]);
    const [folded, setFolded] = useState<ReadonlySet<string>>(
        () => new Set(pull.files.filter((file) => file.viewed === "viewed").map((f) => f.path)),
    );
    const [marks, setMarks] = useViewedMarks(pull);
    const place = useMemo<ThreadPlace>(
        () => ({ project, number: pull.number, head: pull.head_oid, onChanged }),
        [project, pull.number, pull.head_oid, onChanged],
    );
    const mark = (path: string, viewed: boolean) => {
        // Put back as it was, folds included, if GitHub refuses the mark.
        const wasFolded = folded.has(path);
        setMarks(path, viewed);
        setFolded((now) => withPath(now, path, viewed));
        api.projectReviewViewed(project, pull.number, path, viewed).catch((error: unknown) => {
            setMarks(path, null);
            setFolded((now) => withPath(now, path, wasFolded));
            report(error);
        });
    };
    return (
        <div className="review-files">
            {pull.diff_refused !== null && (
                <p className="review-cut">
                    GitHub would not give its diff: {pull.diff_refused}{" "}
                    <button
                        type="button"
                        className="changes-refresh"
                        onClick={() => api.openLink(`${pull.url}/files`).catch(report)}
                    >
                        Read it on GitHub
                    </button>
                </p>
            )}
            {pull.files.length === 0 && <p className="reviews-note">It changes no files.</p>}
            {pull.files.map((file) => (
                <FileRow
                    key={file.path}
                    file={file}
                    diff={byPath.get(file.path)}
                    threads={pull.threads}
                    open={!folded.has(file.path)}
                    viewed={marks[file.path] ?? file.viewed === "viewed"}
                    onToggle={() =>
                        setFolded((now) => withPath(now, file.path, !now.has(file.path)))
                    }
                    onViewed={(viewed) => mark(file.path, viewed)}
                    place={place}
                />
            ))}
        </div>
    );
}

/** `paths` with `path` in it or not. */
function withPath(paths: ReadonlySet<string>, path: string, kept: boolean): ReadonlySet<string> {
    const next = new Set(paths);
    if (kept) {
        next.add(path);
    } else {
        next.delete(path);
    }
    return next;
}

/**
 * The Viewed marks set here since the pull request was read, by path, until it is read again,
 * which says what GitHub holds; and a way to set one, or with `null` put it back.
 */
function useViewedMarks(pull: PullUnderReview) {
    const [marks, setMarks] = useState<{ of: PullUnderReview; viewed: Record<string, boolean> }>({
        of: pull,
        viewed: {},
    });
    const now = marks.of === pull ? marks.viewed : {};
    const set = (path: string, viewed: boolean | null) =>
        setMarks((before) => {
            const kept = before.of === pull ? before.viewed : {};
            const { [path]: _gone, ...others } = kept;
            return { of: pull, viewed: viewed === null ? others : { ...others, [path]: viewed } };
        });
    return [now, set] as const;
}

interface FileRowProps {
    file: ReviewFile;
    diff: FileInDiff | undefined;
    threads: ReviewThread[];
    open: boolean;
    viewed: boolean;
    onToggle(): void;
    onViewed(viewed: boolean): void;
    place: ThreadPlace;
}

function FileRow({ file, diff, threads, open, viewed, onToggle, onViewed, place }: FileRowProps) {
    const { folder, name } = splitPath(file.path);
    const count = threads.filter((thread) => thread.path === file.path).length;
    return (
        <div className="change review-file">
            {/* Two controls side by side: one button cannot hold another. */}
            <div className="change-line" data-open={open}>
                <button
                    type="button"
                    className="change-row"
                    aria-expanded={open}
                    onClick={onToggle}
                >
                    <svg className="change-chevron" viewBox="0 0 10 10" aria-hidden="true">
                        <path d="M3.5 1.5 7 5 3.5 8.5" />
                    </svg>
                    <span className="change-path" title={file.path}>
                        <bdi>
                            <span className="change-folder">{folder}</span>
                            {name}
                        </bdi>
                    </span>
                    {count > 0 && (
                        <span className="review-file-threads">
                            {count} {count === 1 ? "thread" : "threads"}
                        </span>
                    )}
                    <span className="counts">
                        <span className="count-added">+{file.additions}</span>
                        <span className="count-removed">−{file.deletions}</span>
                    </span>
                </button>
                <label
                    className="review-viewed"
                    title={
                        file.viewed === "dismissed" && !viewed
                            ? "Changed since you marked it viewed on GitHub"
                            : "Marks it viewed on GitHub, as its own box there does"
                    }
                >
                    <input
                        type="checkbox"
                        checked={viewed}
                        onChange={(event) => onViewed(event.target.checked)}
                    />
                    Viewed
                </label>
            </div>
            {open && <FileDiff path={file.path} diff={diff} threads={threads} place={place} />}
        </div>
    );
}

interface FileDiffProps {
    path: string;
    diff: FileInDiff | undefined;
    threads: ReviewThread[];
    place: ThreadPlace;
    /** The diff cut to some of its lines (`cutDiff`), drawn in place of the whole of it. */
    cut?: string | undefined;
    /** Whether the threads on no line drawn (outdated, whole-file) are shown above the diff. */
    above?: boolean;
}

/**
 * A file's diff: its outdated and whole-file threads above it, unless left out, the others
 * under their lines. Comments on its lines go into the pull request's review draft, wherever
 * the diff is drawn.
 */
export function FileDiff({
    path,
    diff,
    threads,
    place,
    cut,
    above: aboveShown = true,
}: FileDiffProps) {
    const text = cut ?? diff?.text ?? "";
    const key = draftKey(place.project, place.number);
    // The very same while those of this file are: what is typed on another draws it not again.
    const comments = useStore(
        useShallow((state) => commentsOn(state.reviewDrafts[key]?.comments, path)),
    );
    const [writing, setWriting] = useState<string | null>(null);
    const editReviewDraft = useStore((state) => state.editReviewDraft);
    const onComment = useCallback(
        (made: ReviewComment) =>
            editReviewDraft(key, place.head, (draft) => withDraftComment(draft, made, place.head)),
        [editReviewDraft, key, place.head],
    );
    const placed = useMemo(
        () => threadsAt(threads, path, lineKeys(path, text)),
        [threads, path, text],
    );
    const under = useMemo(
        () =>
            new Map<string, ReactNode>(
                [...placed.atLines].map(([line, here]) => [
                    line,
                    <Threads key={line} threads={here} place={place} />,
                ]),
            ),
        [placed, place],
    );
    const above = aboveShown ? [...placed.whole, ...placed.outdated] : [];
    return (
        <>
            {above.length > 0 && (
                <div className="review-above">
                    <Threads threads={above} place={place} above />
                </div>
            )}
            {diff === undefined ? (
                <p className="changes-note">Its diff is not shown here.</p>
            ) : (
                <DiffLines
                    text={text}
                    path={path}
                    comments={comments}
                    onComment={onComment}
                    writing={writing}
                    onWriting={setWriting}
                    under={under}
                />
            )}
        </>
    );
}

interface ThreadsProps {
    threads: ReviewThread[];
    place: ThreadPlace;
    /** Whether they are shown above the diff, not under their lines, which they then say. */
    above?: boolean;
}

function Threads({ threads, place, above = false }: ThreadsProps) {
    return (
        <>
            {threads.map((thread) => (
                <ThreadBox key={thread.id} thread={thread} place={place} above={above} />
            ))}
        </>
    );
}

/**
 * A thread: its comments, drawn as GitHub draws them, a way to answer it, and whether it is
 * handed to a task that works on the pull request. A resolved one is folded to one line.
 */
function ThreadBox({
    thread,
    place,
    above,
}: Required<Omit<ThreadsProps, "threads">> & {
    thread: ReviewThread;
}) {
    const words = useWords();
    const [open, setOpen] = useState(!thread.resolved);
    const key = draftKey(place.project, place.number);
    // Only this thread's pick: what else the draft holds draws it again for nothing.
    const pick = useStore((state) => state.reviewDrafts[key]?.picks[thread.id]);
    const editReviewDraft = useStore((state) => state.editReviewDraft);
    const now = Date.now() / 1000;
    const first = thread.comments[0];
    const who = first?.author || "a deleted account";
    const where = above ? aboveSaid(thread) : null;
    if (!open) {
        return (
            <button
                type="button"
                className="review-thread review-thread-folded"
                onClick={() => setOpen(true)}
            >
                Resolved: {who}
                {thread.comments.length > 1 ? ` and ${thread.comments.length - 1} more` : ""}
            </button>
        );
    }
    return (
        <section
            className="review-thread"
            data-resolved={thread.resolved}
            aria-label={`Thread started by ${who}`}
        >
            {/* Laid over the thread's top right corner, beside its first line. */}
            <label
                className="review-pick"
                title={`Hands this thread to the ${words.terms.task} when working on this pull request`}
            >
                <input
                    type="checkbox"
                    checked={pick ?? pickedFirst(thread)}
                    onChange={(event) =>
                        editReviewDraft(key, place.head, (before) =>
                            withPick(before, thread, event.target.checked),
                        )
                    }
                />
                For the {words.terms.task}
            </label>
            {(where !== null || thread.resolved) && (
                <div className="review-thread-head">
                    <span className="review-thread-where">
                        {[where, thread.resolved ? "Resolved" : null]
                            .filter((part) => part !== null)
                            .join(" · ")}
                    </span>
                    {thread.resolved && (
                        <button
                            type="button"
                            className="changes-refresh"
                            onClick={() => setOpen(false)}
                        >
                            Fold
                        </button>
                    )}
                </div>
            )}
            {thread.comments.map((comment) => (
                <div key={comment.id} className="review-thread-comment">
                    <p className="review-said-head">
                        {comment.author || "A deleted account"}, {ageSaid(comment.created_at, now)}
                    </p>
                    <UntrustedMarkdown text={comment.body} />
                </div>
            ))}
            {thread.can_reply && first && (
                <Reply thread={thread} commentId={first.id} place={place} />
            )}
        </section>
    );
}

interface ReplyProps {
    thread: ReviewThread;
    /** The thread's first comment, which GitHub takes replies under. */
    commentId: number;
    place: ThreadPlace;
}

/** A reply to a thread: kept in the draft as it is written, sent at once when asked. */
function Reply({ thread, commentId, place }: ReplyProps) {
    const key = draftKey(place.project, place.number);
    const text = useStore((state) => state.reviewDrafts[key]?.replies[thread.id]);
    const editReviewDraft = useStore((state) => state.editReviewDraft);
    const report = useStore((state) => state.report);
    const [writing, setWriting] = useState(text !== undefined);
    const [sending, setSending] = useState(false);
    const write = (said: string) =>
        editReviewDraft(key, place.head, (now) => withReply(now, thread.id, said));
    if (!writing) {
        return (
            <button type="button" className="changes-refresh" onClick={() => setWriting(true)}>
                Reply…
            </button>
        );
    }
    const said = text ?? "";
    const send = () => {
        if (said.trim() === "" || sending) {
            return;
        }
        setSending(true);
        api.projectReviewReply(place.project, place.number, commentId, said.trim())
            .then(() => {
                write("");
                setWriting(false);
                place.onChanged();
            })
            .catch(report)
            .finally(() => setSending(false));
    };
    return (
        <form
            className="review-reply"
            onSubmit={(event) => {
                event.preventDefault();
                send();
            }}
        >
            <textarea
                // biome-ignore lint/a11y/noAutofocus: opened by a press on Reply
                autoFocus
                aria-label="Reply"
                placeholder="Your reply. ⌘↩ sends it."
                rows={2}
                value={said}
                onChange={(event) => write(event.target.value)}
                onKeyDown={(event) => {
                    if (event.key === "Enter" && event.metaKey) {
                        event.preventDefault();
                        send();
                    }
                }}
            />
            <button
                type="button"
                className="changes-refresh"
                onClick={() => {
                    write("");
                    setWriting(false);
                }}
            >
                Cancel
            </button>
            <button type="submit" className="button" disabled={sending || said.trim() === ""}>
                {sending ? "Sending…" : "Reply"}
            </button>
        </form>
    );
}
