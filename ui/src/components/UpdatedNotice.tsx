import { inPhoneApp } from "../phoneApp";
import { useStore } from "../store";
import { unsentPlaces, unsentWhere } from "../unsent";
import { ReloadButton } from "./ReloadOffer";

/**
 * Says, in a browser elsewhere and in the phone app, that Swarmed was updated on the Mac and that
 * the page waits to load again for what was typed and not sent (`newerUi.ts`). Drawn only while it
 * waits: with nothing unsent the page loads at once. A line in the flow of the page, wrapping where
 * the screen is narrow, and of no layout, so that any screen can show it.
 */
export function UpdatedNotice() {
    const waits = useStore((state) => state.uiNewer && unsentPlaces(state).length > 0);
    return waits ? <UpdatedLine /> : null;
}

/**
 * The line itself, which names where to look for what is unsent, as that can be anywhere. Whoever
 * uses the phone app knows of no page.
 */
function UpdatedLine() {
    const where = useStore((state) => unsentWhere(unsentPlaces(state), state.projects));
    const typed = where === null ? "what you typed" : `what you typed in ${where}`;
    const loads = inPhoneApp() ? "The new version loads" : "This page loads again";
    return (
        <div className="updated-notice" role="status">
            <p>
                Swarmed was updated. {loads} by itself once {typed} is sent or cleared. Reloading
                now loses it.
            </p>
            <ReloadButton />
        </div>
    );
}
