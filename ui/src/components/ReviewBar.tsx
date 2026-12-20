import { sendOrQueue } from "../actions";
import { reviewMessage } from "../review";
import { useStore } from "../store";
import { useWords } from "../useWords";

/**
 * The comments made so far on the task's diff and files, with the way to send them to the session
 * on screen as one message. Shown above the changes and above a file read in the panel.
 */
export function ReviewBar({ taskId }: { taskId: number }) {
    const words = useWords();
    const comments = useStore((state) => state.reviews[taskId]);
    const clearReview = useStore((state) => state.clearReview);
    const sessionId = useStore((state) => state.selectedSessionId);
    const report = useStore((state) => state.report);
    if (!comments || comments.length === 0) {
        return null;
    }
    const send = () => {
        if (sessionId === null) {
            return;
        }
        sendOrQueue(sessionId, reviewMessage(comments))
            .then(() => clearReview(taskId))
            .catch(report);
    };
    return (
        <div className="review-bar">
            <span>
                {comments.length} {comments.length === 1 ? "comment" : "comments"}
            </span>
            <button type="button" className="changes-refresh" onClick={() => clearReview(taskId)}>
                Discard
            </button>
            <button type="button" className="button" title={words.sendToSessionHint} onClick={send}>
                {words.sendToSession}
            </button>
        </div>
    );
}
