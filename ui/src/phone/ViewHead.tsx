import type { Session } from "../api/types";
import { useClosedByBack } from "../back";
import { Needs } from "./Needs";
import { useFocusBack } from "./useFocusBack";
import "./view.css";

/**
 * Over a view or an app that fills the screen (`components/fullView.ts`), and drawn only while it
 * does: the way back to the conversation, which Back does by itself, what the view is called, and
 * whether the agent needs the user meanwhile. It is the app's own and is in sight at every height,
 * so that what a page draws is never taken for the app, however much of the screen that has.
 */
export function ViewHead(props: { session: Session; name: string; onClose: () => void }) {
    const { session, name, onClose } = props;
    useClosedByBack(onClose);
    useFocusBack();
    return (
        <header className="phone-view-head">
            <button
                type="button"
                className="phone-icon-button"
                aria-label="Close the view"
                onClick={onClose}
            >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M13 8H3.5M7.5 3.5 3 8l4.5 4.5" />
                </svg>
            </button>
            <h1>{name}</h1>
            <Needs session={session} onPress={onClose} />
        </header>
    );
}
