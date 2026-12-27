import { api } from "../api";

/** What a button says while it is being found out whether the Mac did what it was pressed for. */
const SOUGHT_SAID = "Finding out…";

interface Props {
    /** What it says while it can be pressed. */
    label: string;
    /** What it says from the press on. */
    going: string;
    pressed: boolean;
    sought: boolean;
}

/**
 * What a button says that is pressed once: its `label`, `going` until the Mac has answered, and
 * once that answer was lost, that it is being found out. It has the room of all three all along, so
 * that nothing beside it moves as the words change, under a finger or not. The app's own window
 * reaches its core directly, where no answer is lost, and has the first two alone.
 */
export function PressSaid({ label, going, pressed, sought }: Props) {
    const answered = pressed ? going : label;
    if (api.remote === undefined) {
        return answered;
    }
    const now = pressed && sought ? SOUGHT_SAID : answered;
    return (
        <span className="press-said">
            {[label, going, SOUGHT_SAID].map((said) => (
                <span key={said} data-said={said === now}>
                    {said}
                </span>
            ))}
        </span>
    );
}
