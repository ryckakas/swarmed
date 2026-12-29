import { sendOrQueue } from "../actions";
import { AnswerGone, AnswerLost, type NamedPress } from "../api/client";
import { folderSeenFrom } from "../groups";
import { commentsGo, marked } from "../onTheirWay";
import { asMaybeSent, type ReviewComment, reviewMessage } from "../review";
import { NOTHING_ATTACHED } from "../sending";
import { useStore } from "../store";

/** The comments made on a task's lines, and what can be done with them. */
export interface Review {
    /**
     * Every comment made and not sent, wherever its line is by now: in a file that is folded, or
     * no longer in the diff at all. They are what is counted, and what `send` sends.
     */
    comments: ReviewComment[];
    /**
     * Whether the agent may have some of them already: the answer to an earlier `send` was lost, or
     * the Mac got them and no longer knows what came of them.
     */
    maybeSent: boolean;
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
 * that failed, before what was written since. Those whose answer was lost, or gone, may have
 * arrived: they come back too, marked so (`maybeSent`), and it is reported, as for a message in the
 * window's own box. A group's task's session is told a member's paths with the member's folder before them.
 */
export function useReview(taskId: number): Review {
    const comments = useStore((state) => state.reviews[taskId]) ?? NO_COMMENTS;
    const sessionId = useStore((state) => state.selectedSessionId);
    const send = () => {
        const { takeReview, putReviewBack, report, projects } = useStore.getState();
        if (sessionId === null) {
            return;
        }
        const going = takeReview(taskId);
        if (going.length === 0) {
            return;
        }
        const onTheirWay = commentsGo(taskId, { comments: going });
        const named = (press: NamedPress) => onTheirWay.now({ press: marked(press) });
        const message = reviewMessage(going, folderSeenFrom(projects, sessionId, taskId));
        sendOrQueue(sessionId, message, NOTHING_ATTACHED, { named }).then(
            onTheirWay.over,
            (error: unknown) => {
                report(error);
                const maybe = error instanceof AnswerLost || error instanceof AnswerGone;
                putReviewBack(taskId, maybe ? asMaybeSent(going) : going);
                onTheirWay.over();
            },
        );
    };
    return {
        comments,
        maybeSent: comments.some((comment) => comment.maybeSent),
        send,
        discard: () => useStore.getState().clearReview(taskId),
    };
}
