import type { Session } from "../api/types";
import { SafePresses } from "../components/SafePresses";
import { StatusMark } from "../components/StatusMark";
import { standing } from "../deciding";
import { useWords } from "../useWords";
import "./needs.css";

/**
 * In the head of what lies over a conversation: how the session stands, and in its place, once it
 * waits for the user, the way to what it asks, which is docked right under there. The room for the
 * words is there all along, so that nothing moves as they come, and they take no press in their
 * first moment.
 */
export function Needs({ session, onPress }: { session: Session; onPress: () => void }) {
    const words = useWords();
    const said = words.status.waiting[0] ?? "Needs you";
    const waits = standing(session) === "waiting";
    return (
        <div className="phone-needs">
            <span className="phone-needs-room" aria-hidden="true">
                {said}
            </span>
            {!waits && (
                <StatusMark
                    status={standing(session)}
                    unread={session.unread}
                    background={session.background}
                />
            )}
            {/* There from the start, so that a screen reader tells what comes into it. */}
            <div role="status">
                {waits && (
                    <SafePresses>
                        <button type="button" className="phone-needs-button" onClick={onPress}>
                            {said}
                        </button>
                    </SafePresses>
                )}
            </div>
        </div>
    );
}
