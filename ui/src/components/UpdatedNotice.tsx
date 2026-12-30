import { useKept } from "../keptNotes";
import { inPhoneApp } from "../phoneApp";
import { useStore } from "../store";
import { unsentWhere } from "../unsent";
import { type Loss, unsentWaits } from "../unsentWaits";
import { ReloadButton } from "./ReloadOffer";

/** What becomes of what is typed as Reload is pressed, by what that loses. */
const RELOADING: Record<Loss, string> = {
    text: "Reloading now loses it.",
    photos: "Reloading now loses the photos.",
    nothing: "Reloading now keeps it.",
};

/**
 * Says, in a browser elsewhere and in the phone app, that Swarmed was updated on the Mac and that
 * the page waits to load again for what was typed and not sent (`newerUi.ts`). Drawn only while it
 * waits: with nothing to wait for the page loads at once. A line in the flow of the page, wrapping where
 * the screen is narrow, and of no layout, so that any screen can show it.
 */
export function UpdatedNotice() {
    const kept = useKept();
    const waits = useStore((state) => state.uiNewer && unsentWaits(state, kept).places.length > 0);
    return waits ? <UpdatedLine /> : null;
}

/**
 * The line itself, which names where to look for what is unsent, as that can be anywhere. Whoever
 * uses the phone app knows of no page.
 */
function UpdatedLine() {
    const kept = useKept();
    const where = useStore((state) => unsentWhere(unsentWaits(state, kept).places, state.projects));
    const loses = useStore((state) => unsentWaits(state, kept).loses);
    const typed = where === null ? "what you typed" : `what you typed in ${where}`;
    const loads = inPhoneApp() ? "The new version loads" : "This page loads again";
    return (
        <div className="updated-notice" role="status">
            <p>
                Swarmed was updated. {loads} by itself once {typed} is sent or cleared.{" "}
                {RELOADING[loses]}
            </p>
            <ReloadButton />
        </div>
    );
}
