import { reloadPage } from "../newerUi";
import { useStore } from "../store";
import { unsentPlaces } from "../unsent";
import type { MissingPart } from "./lazyPart";
import { TryAgain } from "./TryAgain";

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

interface Props extends MissingPart {
    said: string;
}

/**
 * Stands in for a part of the window whose code could not be loaded: says so (`said`), and offers
 * to try again, which brings it back where the link was lost, and to load the page again, which
 * does where its files are gone from the Mac (`onDemand.ts`). While something is unsent it says
 * what loading the page again would lose.
 */
export function ReloadOffer({ said, trying, onTry }: Props) {
    const loses = useStore((state) => unsentPlaces(state).length > 0);
    return (
        <div className="reload-offer">
            <p role="alert">{loses ? `${said} ${RELOAD_LOSES}` : said}</p>
            <TryAgain trying={trying} onTry={onTry} />
            <ReloadButton />
        </div>
    );
}
