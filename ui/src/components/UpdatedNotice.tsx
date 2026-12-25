import { useStore } from "../store";
import { unsentPlaces } from "../unsent";
import { ReloadButton } from "./ReloadOffer";

/**
 * Says, in a browser elsewhere, that Swarmed was updated on the Mac and that the page waits to
 * load again for what was typed and not sent (`newerUi.ts`). Drawn only while it waits: with
 * nothing unsent the page loads at once. A line in the flow of the page, wrapping where the
 * screen is narrow, and of no layout, so that any screen can show it.
 */
export function UpdatedNotice() {
    const waits = useStore((state) => state.uiNewer && unsentPlaces(state).length > 0);
    return waits ? <UpdatedLine /> : null;
}

/** The line itself, whatever is unsent. */
function UpdatedLine() {
    return (
        <div className="updated-notice" role="status">
            <p>
                Swarmed was updated. This page loads again by itself once what you typed is sent or
                cleared. Reloading now loses it.
            </p>
            <ReloadButton />
        </div>
    );
}
