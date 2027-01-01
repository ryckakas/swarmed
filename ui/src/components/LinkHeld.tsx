import { useEffect } from "react";
import { api } from "../api";
import { linkHeldSaid } from "../links";
import { showHeldLink, useStore } from "../store";
import { useWords } from "../useWords";

/**
 * The notice of a `swarmed://` link that came while the user was busy (`linkHeld`): what it
 * names, with Show, which opens it exactly as it would have opened, and Dismiss. It is laid
 * over the conversation's header, below the window's other notices, holding no room of its own,
 * so it moves nothing and takes no key: the user is typing. It also hands what is on screen back
 * to the user at their next key or press (`linkMoved`), in the main window, which alone opens
 * links.
 */
export function LinkHeld() {
    useLinkMovedUntilInput();
    const held = useStore((state) => state.linkHeld);
    const dismiss = useStore((state) => state.dismissHeldLink);
    const words = useWords();
    if (held === null || held.target === null) {
        return null;
    }
    return (
        <div className="link-held-room">
            <div className="link-held" role="status">
                <span>{linkHeldSaid(held.target, words)}</span>
                <span className="link-held-buttons">
                    <button type="button" className="button" onClick={() => showHeldLink(api)}>
                        Show
                    </button>
                    <button type="button" className="button" onClick={dismiss}>
                        Dismiss
                    </button>
                </span>
            </div>
        </div>
    );
}

/**
 * Clears `linkMoved` at the window's next key or press, before whatever it does: from then on
 * what appears may take the keyboard as it always does.
 */
function useLinkMovedUntilInput() {
    useEffect(() => {
        const input = () => {
            const { linkMoved, noteUserInput } = useStore.getState();
            if (linkMoved) {
                noteUserInput();
            }
        };
        window.addEventListener("pointerdown", input, true);
        window.addEventListener("keydown", input, true);
        return () => {
            window.removeEventListener("pointerdown", input, true);
            window.removeEventListener("keydown", input, true);
        };
    }, []);
}
