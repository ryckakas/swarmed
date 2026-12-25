import { reloadPage } from "../newerUi";
import { useStore } from "../store";
import { unsentPlaces } from "../unsent";

/** What pressing Reload costs while something in the page is unsent. */
const RELOAD_LOSES = "Reloading now loses what you typed and have not sent.";

/** Loads the page again, back in the sessions on screen. */
export function ReloadButton() {
    return (
        <button type="button" className="button" onClick={() => reloadPage()}>
            Reload
        </button>
    );
}

/**
 * Stands in for a part of the window whose code could not be loaded: says so (`said`), and offers
 * to load the page again, which is what brings it back. Its files are gone from the Mac once
 * Swarmed was updated under an open page, and a browser may keep a failed load as failed. While
 * something is unsent it says what that would lose.
 */
export function ReloadOffer({ said }: { said: string }) {
    const loses = useStore((state) => unsentPlaces(state).length > 0);
    return (
        <div className="reload-offer" role="alert">
            <p>{loses ? `${said} ${RELOAD_LOSES}` : said}</p>
            <ReloadButton />
        </div>
    );
}
