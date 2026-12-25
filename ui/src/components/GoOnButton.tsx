import { useState } from "react";
import { api } from "../api";
import { useWords } from "../useWords";
import { NeedsHost } from "./NeedsHost";
import { macOnly } from "./OnTheMac";

/**
 * Go on, for a session whose agent stopped with an error: the core starts its agent again and
 * tells it to continue where it stopped, a message recorded as sent because the user chose
 * this, never as typed by them (`go_on.rs`). Its word is the same in every style, and apart
 * from waking a snoozed session. What went wrong goes to `onError`, in the core's words: the
 * session runs in another Swarmed, say.
 */
export function GoOnButton(props: {
    sessionId: number;
    className: string;
    onError(error: unknown): void;
}) {
    const { sessionId, className, onError } = props;
    const words = useWords();
    const [going, setGoing] = useState(false);
    const goOn = () => {
        setGoing(true);
        api.sessionGoOn(sessionId)
            .catch(onError)
            .finally(() => setGoing(false));
    };
    return (
        <NeedsHost>
            <button
                type="button"
                className={className}
                disabled={going}
                title="Starts the agent again and tells it “Continue where you stopped.”"
                onClick={goOn}
                {...macOnly("session_go_on")}
            >
                {words.goOn}
            </button>
        </NeedsHost>
    );
}
