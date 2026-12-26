import { sendOrQueue } from "../actions";
import { type ReviewComment, reviewMessage } from "../review";
import { useStore } from "../store";

/** The comments made on a task's lines, and what can be done with them. */
export interface Review {
    /**
     * Every comment made and not sent, wherever its line is by now: in a file that is folded, or
     * no longer in the diff at all. They are what is counted, and what `send` sends.
     */
    comments: ReviewComment[];
    /** Sends them to the session on screen as one message, or queues it while its agent is busy. */
    send(): void;
    /** Drops them. */
    discard(): void;
}

/** A reference that stays the same, so nothing is drawn again for want of comments. */
const NO_COMMENTS: ReviewComment[] = [];

/**
 * The review of task `taskId`, apart from how it is drawn. What is still being written goes with it.
 * The comments leave the store as they are sent, so a second press sends nothing, and come back if
 * that failed, before what was written since. One whose answer was lost may have arrived: it comes
 * back too, and is reported in those words, as a message in the window's own box is.
 */
export function useReview(taskId: number): Review {
    const comments = useStore((state) => state.reviews[taskId]) ?? NO_COMMENTS;
    const sessionId = useStore((state) => state.selectedSessionId);
    const send = () => {
        const { takeReview, putReviewBack, report } = useStore.getState();
        if (sessionId === null) {
            return;
        }
        const going = takeReview(taskId);
        if (going.length === 0) {
            return;
        }
        sendOrQueue(sessionId, reviewMessage(going)).catch((error: unknown) => {
            report(error);
            putReviewBack(taskId, going);
        });
    };
    return { comments, send, discard: () => useStore.getState().clearReview(taskId) };
}
