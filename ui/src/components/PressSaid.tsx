import { api } from "../api";

/** What a button says while it is being found out whether the Mac did what it was pressed for. */
const SOUGHT_SAID = "Finding out…";

/**
 * What a pressed button says until the Mac has answered: `going`, and once that answer was lost,
 * that it is being found out. It has the room of both from the press on, so that nothing beside it
 * moves as the words change. The app's own window reaches its core directly and has only the first.
 */
export function PressSaid({ going, sought }: { going: string; sought: boolean }) {
    if (api.remote === undefined) {
        return going;
    }
    return (
        <span className="press-said">
            <span data-on={!sought}>{going}</span>
            <span data-on={sought}>{SOUGHT_SAID}</span>
        </span>
    );
}
