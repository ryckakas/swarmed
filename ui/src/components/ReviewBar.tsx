import { useWords } from "../useWords";
import { NeedsHost } from "./NeedsHost";
import { useReview } from "./useReview";

/** Why comments are marked as maybe sent, and what to do about it. */
export const MAYBE_SENT_HINT =
    "The Mac did not say whether it got them. Look in the conversation before you send them again.";

/**
 * The comments made so far on the task's diff and files, with the way to send them to the session
 * on screen as one message. It comes with a comment's first letter, so it stands under what
 * scrolls, at the foot of the changes and of a file read in the panel: the line being commented on
 * stays where it is. Where the agent may have some of them already, it says so beside the count: to
 * send them again is then a decision.
 */
export function ReviewBar({ taskId }: { taskId: number }) {
    const words = useWords();
    const { comments, maybeSent, send, discard } = useReview(taskId);
    if (comments.length === 0) {
        return null;
    }
    return (
        <div className="review-bar">
            <span className="review-bar-said">
                {comments.length} {comments.length === 1 ? "comment" : "comments"}
                {maybeSent && (
                    <span className="review-bar-maybe" title={MAYBE_SENT_HINT}>
                        maybe sent already
                    </span>
                )}
            </span>
            <button type="button" className="changes-refresh" onClick={discard}>
                Discard
            </button>
            <NeedsHost>
                <button
                    type="button"
                    className="button"
                    title={words.sendToSessionHint}
                    onClick={send}
                >
                    {words.sendToSession}
                </button>
            </NeedsHost>
        </div>
    );
}
