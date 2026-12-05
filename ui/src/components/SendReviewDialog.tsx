import { useEffect, useMemo, useState } from "react";
import { api } from "../api";
import type { PullUnderReview, Verdict } from "../api/types";
import { problemOf } from "../branchPrefix";
import type { FileInDiff } from "../diff";
import type { ReviewComment } from "../review";
import {
    draftKey,
    emptyDraft,
    sendRefusal,
    toSend,
    VERDICT_CHOICES,
    withoutReview,
} from "../reviewing";
import { useStore } from "../store";
import { Dialog } from "./Dialog";

interface Props {
    project: string;
    pull: PullUnderReview;
    /** Its diff as read, file by file, which the comments are checked against. */
    diffs: FileInDiff[];
    onClose(): void;
    /** Closes the dialog and reads the pull request again: once sent, or to send on a new head. */
    onRead(): void;
}

/**
 * Sends the review as one, on the head that was read: the summary, the verdict, and the
 * comments it will post, with those whose line is not there any more named apart. Whether the
 * head moved is asked as the dialog opens, and the core checks again as it sends: GitHub would
 * pin the comments to a commit the user did not read. The draft stays until it is sent.
 */
export function SendReviewDialog({ project, pull, diffs, onClose, onRead }: Props) {
    const key = draftKey(project, pull.number);
    const kept = useStore((state) => state.reviewDrafts[key]);
    const editReviewDraft = useStore((state) => state.editReviewDraft);
    const draft = useMemo(() => kept ?? emptyDraft(pull.head_oid), [kept, pull.head_oid]);
    const { review, leftOut } = useMemo(
        () => toSend(draft, diffs, pull.head_oid),
        [draft, diffs, pull.head_oid],
    );
    const refused = sendRefusal(review);
    const moved = useMovedHead(project, pull);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const edit = (change: { summary?: string; verdict?: Verdict }) =>
        editReviewDraft(key, pull.head_oid, (now) => ({ ...now, ...change }));
    const send = async () => {
        setBusy(true);
        setProblem(null);
        try {
            const sent = await api.projectReviewSend(project, pull.number, review);
            if (sent.kind === "head_moved") {
                moved.said(sent.now);
                return;
            }
            editReviewDraft(key, pull.head_oid, (now) => withoutReview(now, pull.head_oid));
            onRead();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    return (
        <Dialog
            title={`Review #${pull.number}`}
            size="medium"
            onClose={onClose}
            dismiss="Cancel"
            busy={busy}
            problem={problem}
            actions={
                moved.now === null ? (
                    <button
                        type="button"
                        className="button button-primary"
                        disabled={refused !== null}
                        title={refused ?? `Sends one review on ${pull.head_oid.slice(0, 7)}`}
                        onClick={() => void send()}
                    >
                        Send review
                    </button>
                ) : (
                    <button type="button" className="button button-primary" onClick={onRead}>
                        Read again
                    </button>
                )
            }
        >
            <div className="review-send">
                {moved.now !== null && (
                    <p className="review-moved" role="alert">
                        New commits were pushed since you read #{pull.number}: its head is{" "}
                        <code>{moved.now.slice(0, 7)}</code> now, not{" "}
                        <code>{pull.head_oid.slice(0, 7)}</code>. GitHub would pin your comments to
                        the commit you read. Read it again first; your comments stay.
                    </p>
                )}
                <label className="review-send-summary">
                    Summary
                    <textarea
                        rows={4}
                        value={draft.summary}
                        placeholder="What you think of it as a whole."
                        onChange={(event) => edit({ summary: event.target.value })}
                    />
                </label>
                <fieldset className="review-verdicts">
                    <legend>Verdict</legend>
                    {VERDICT_CHOICES.map(([value, label]) => (
                        <label key={value}>
                            <input
                                type="radio"
                                name="verdict"
                                value={value}
                                checked={draft.verdict === value}
                                onChange={() => edit({ verdict: value })}
                            />
                            {label}
                        </label>
                    ))}
                </fieldset>
                <Listed
                    heading={
                        review.comments.length === 0
                            ? "No comments on lines."
                            : `It posts ${review.comments.length} ${review.comments.length === 1 ? "comment" : "comments"} on lines:`
                    }
                    comments={review.comments.map((comment) => ({
                        where: `${comment.path}:${comment.line}`,
                        text: comment.body,
                    }))}
                />
                {leftOut.length > 0 && (
                    <Listed
                        heading="Left out, since their line is not in the diff read any more:"
                        comments={leftOut.map(placed)}
                    />
                )}
            </div>
        </Dialog>
    );
}

function placed(comment: ReviewComment) {
    return { where: `${comment.path}:${comment.line}`, text: comment.text };
}

function Listed({
    heading,
    comments,
}: {
    heading: string;
    comments: { where: string; text: string }[];
}) {
    return (
        <section className="review-send-list">
            <h3>{heading}</h3>
            {comments.length > 0 && (
                <ul>
                    {comments.map((comment) => (
                        <li key={`${comment.where} ${comment.text}`}>
                            <code className="review-oid">{comment.where}</code> {comment.text}
                        </li>
                    ))}
                </ul>
            )}
        </section>
    );
}

/**
 * The head the pull request moved to since it was read, asked once as the dialog opens, or
 * `null` while it is where it was; and a way to say what sending found.
 */
function useMovedHead(project: string, pull: PullUnderReview) {
    const [now, setNow] = useState<string | null>(null);
    useEffect(() => {
        let current = true;
        api.projectReviewHead(project, pull.number)
            .then((head) => current && head !== pull.head_oid && setNow(head))
            // Not hearing back changes nothing: the core checks again as it sends.
            .catch(() => undefined);
        return () => {
            current = false;
        };
    }, [project, pull.number, pull.head_oid]);
    return { now, said: setNow };
}
