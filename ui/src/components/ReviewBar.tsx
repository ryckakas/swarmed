import { useWords } from "../useWords";
import { NeedsHost } from "./NeedsHost";
import { useReview } from "./useReview";

/**
 * The comments made so far on the task's diff and files, with the way to send them to the session
 * on screen as one message. It comes with a comment's first letter, so it stands under what
 * scrolls, at the foot of the changes and of a file read in the panel: the line being commented on
 * stays where it is.
 */
export function ReviewBar({ taskId }: { taskId: number }) {
    const words = useWords();
    const { comments, send, discard } = useReview(taskId);
    if (comments.length === 0) {
        return null;
    }
    return (
        <div className="review-bar">
            <span>
                {comments.length} {comments.length === 1 ? "comment" : "comments"}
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
