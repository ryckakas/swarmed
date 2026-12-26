import { api } from "../api";
import { SafePresses } from "../components/SafePresses";
import { StatusMark } from "../components/StatusMark";
import { FoldChevron } from "../components/TreeParts";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { nextWaiting } from "./waiting";
import "./waiting.css";

/**
 * In the conversation of session `sessionId`, the way straight to the next one that asks for
 * something, with nothing in between: a line between what was said and what is asked here, there
 * only while another waits. It comes by itself, close to the buttons of a request, so it takes no
 * press begun in its first moment, as a request does not. The conversation goes to the next session
 * in place, which is no step for Back: that still leads to the list.
 */
export function NextStrip({ sessionId }: { sessionId: number }) {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const now = useStore((state) => state.snoozeNow);
    const open = useStore((state) => state.open);
    const next = nextWaiting(projects, now, sessionId);
    // The room is there from the start, so that a screen reader tells what comes into it.
    return (
        <div className="phone-next-room" role="status">
            {next && (
                <SafePresses key={next.session.id}>
                    <button
                        type="button"
                        className="phone-row phone-next"
                        onClick={() => void open(api, next.session.id)}
                    >
                        <span className="phone-row-mark" aria-hidden="true">
                            <StatusMark
                                status={next.session.status}
                                unread={next.session.unread}
                                background={next.session.background}
                            />
                        </span>
                        <span className="phone-row-text">
                            <span className="phone-row-title">
                                Next: {next.session.title || words.untitled}
                            </span>
                            <span className="phone-row-note">
                                <span className="phone-status">{words.status.waiting[0]}</span>,{" "}
                                {next.waiting} waiting
                            </span>
                        </span>
                        <FoldChevron />
                    </button>
                </SafePresses>
            )}
        </div>
    );
}
