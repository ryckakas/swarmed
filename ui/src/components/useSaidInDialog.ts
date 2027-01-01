import { useContext, useState } from "react";
import { useStore } from "../store";
import { HostAway, WHEN_REACHED } from "./NeedsHost";
import { useTouch } from "./touch";

/** What a dialog says of what was pressed in it, which the app says elsewhere by itself. */
export interface SaidInDialog {
    /** Its `problem`: what went wrong last with what was pressed in it, or why that is off. */
    problem: string | null;
    /** Whether the answer to what was pressed is still out, for the dialog's `busy`. */
    busy: boolean;
    /** Has what went wrong with `did` said, if the dialog is still open by then. */
    after(did: Promise<unknown>): Promise<void>;
}

/**
 * Says in a dialog what the app says of a press in it at the top of the phone screens, which the
 * dialog can lie over: what went wrong, and that the Mac cannot be reached. With a pointer it says
 * nothing: there the app's line is above the conversation, and read beside the dialog.
 */
export function useSaidInDialog(): SaidInDialog {
    const touch = useTouch();
    const away = useContext(HostAway);
    const [wrong, setWrong] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    return {
        problem: touch ? (wrong ?? (away ? WHEN_REACHED : null)) : null,
        busy,
        after: async (did) => {
            setBusy(true);
            await did;
            setBusy(false);
            // Still open, so it did not go through, and that was what was said last.
            setWrong(useStore.getState().problem);
        },
    };
}
