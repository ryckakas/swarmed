import type { ReactNode } from "react";
import { api } from "../api";

/** What a button says while it is being found out whether the Mac did what it was pressed for. */
const SOUGHT_SAID = "Checking…";

interface Props {
    /** What it says while it can be pressed. */
    label: ReactNode;
    /** What it says once it is pressed. */
    going: string;
    pressed: boolean;
    /** The Mac's answer was lost on the way, and it is asked what came of the press. */
    sought: boolean;
}

/**
 * What a button says that sends an answer to the Mac: its label, and once it is pressed that it is
 * being sent, and then found out. Pressed, it has the room of all three from the start, and is never
 * narrower than it was: no button beside it moves, neither as it is pressed nor later, under a
 * finger. The app's own window reaches its core directly, where an answer is there at once.
 */
export function PressSaid({ label, going, pressed, sought }: Props) {
    if (!pressed) {
        return label;
    }
    if (api.remote === undefined) {
        return going;
    }
    return (
        <span className="press-said">
            <span data-on={false}>{label}</span>
            <span data-on={!sought}>{going}</span>
            <span data-on={sought}>{SOUGHT_SAID}</span>
        </span>
    );
}
