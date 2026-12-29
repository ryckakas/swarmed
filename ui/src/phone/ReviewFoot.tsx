import { useContext, useState } from "react";
import { HostAway, NeedsHost } from "../components/NeedsHost";
import { SafePresses } from "../components/SafePresses";
import { useReview } from "../components/useReview";
import { TOO_MUCH, useUnkept } from "../keptNotes";
import { FOLLOWING, scrollKey } from "../scrollSpot";
import { useStore } from "../store";
import type { Source } from "../useChanges";
import { CommentsSheet } from "./CommentsSheet";
import { unsentSaid } from "./lots";
import { useLots } from "./useLots";

/** Said of comments that may have arrived: the longest that stands over the buttons. */
const MAYBE_SENT = "Maybe sent already: the Mac did not say if it got them.";

interface Props {
    /** The session on screen, which they are sent to. */
    sessionId: number;
    /** Whose comments it sends: the task's, or in a group's task those of one repository. */
    taskId: number;
    /** Whose changes are shown over it; `null` while that is not known yet. */
    source: Source | null;
    /** Whether something the agent asks stands over it, which says itself why it is off. */
    asked?: boolean;
}

/**
 * At the foot of the list of changes and of an open file: how many comments are not sent yet, which
 * opens them all (`CommentsSheet`), and Send, which hands those of `taskId` to the agent as one
 * message and shows the conversation it is in. What counts and sends them is `useReview`, as in the
 * window. It names those it does not send, of a group's other repositories.
 *
 * Its room is the same whatever it says, so nothing over it ever moves, and it takes no press in
 * its first moment: in a file it comes up where the box to write in was.
 */
export function ReviewFoot({ sessionId, taskId, source, asked = false }: Props) {
    const { comments, maybeSent, send } = useReview(taskId);
    const said = unsentSaid(useLots(sessionId), taskId);
    const away = useContext(HostAway);
    const [listing, setListing] = useState(false);
    const unkept = useUnkept({ kind: "comments", taskId });
    const some = comments.length > 0;
    const sendAll = () => {
        const { keepScroll, showOnPhone } = useStore.getState();
        send();
        // The conversation is drawn anew, wherever it was left: at its end, where the message is.
        keepScroll(sessionId, scrollKey(sessionId), FOLLOWING);
        showOnPhone(sessionId, { tab: "talk", file: null });
    };
    return (
        <section className="phone-review" aria-label="Your comments">
            <SafePresses moved={`${taskId} ${some}`}>
                <div className="phone-review-in">
                    <p className="phone-review-note">
                        <span className="phone-review-room" aria-hidden="true">
                            {MAYBE_SENT}
                        </span>
                        {some && <span>{noteSaid(away && !asked, maybeSent, unkept)}</span>}
                    </p>
                    {said === null ? (
                        <p className="phone-review-none">Tap a line in a file to comment on it.</p>
                    ) : (
                        <button
                            type="button"
                            className="phone-review-said"
                            aria-haspopup="dialog"
                            onClick={() => setListing(true)}
                        >
                            <span>{said}</span>
                        </button>
                    )}
                    {some && (
                        <NeedsHost>
                            <button type="button" className="button" onClick={sendAll}>
                                Send to the agent
                            </button>
                        </NeedsHost>
                    )}
                </div>
            </SafePresses>
            {listing && (
                <CommentsSheet
                    sessionId={sessionId}
                    source={source}
                    onClose={() => setListing(false)}
                />
            )}
        </section>
    );
}

/**
 * What stands over the buttons: why Send is off, that some were sent already, perhaps, or that the
 * phone does not keep them.
 */
function noteSaid(away: boolean, maybeSent: boolean, unkept: boolean): string | null {
    if (away) {
        return "You can send them when the Mac can be reached.";
    }
    if (maybeSent) {
        return MAYBE_SENT;
    }
    return unkept ? TOO_MUCH : null;
}
