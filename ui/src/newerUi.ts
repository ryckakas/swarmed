import type { RemoteLink } from "./api/client";
import { keepOnScreen, useStore } from "./store";
import { unsentPlaces } from "./unsent";

// A page in a browser elsewhere stays open for days, while Swarmed on the Mac is updated under
// it: it then calls commands that may have changed, and a part it loads on demand is no longer
// there. So once the Mac serves another UI (`RemoteLink.onUiChanged`), the page loads itself
// again, back in the sessions it showed. What was typed and not sent is in memory only
// (`unsent.ts`), so while there is any the page waits, and says so (`UpdatedNotice.tsx`).
//
// A message leaves its box as Send is pressed, before the Mac has it, and comes back if it could
// not be sent. And a page that loads while the Mac cannot be reached, as often on a phone, is gone
// for the browser's own error page. So nothing unsent is not enough: the calls under way are
// waited for, and the Mac to answer (`RemoteLink.settled`), then it is looked at again. Every page
// takes the UI of its own first listing for its own, so one that was just loaded finds nothing
// newer and never goes round.

/** Whether nothing would be lost by loading the page again now. */
function nothingUnsent(): boolean {
    return unsentPlaces(useStore.getState()).length === 0;
}

/** Loads the page this window shows once more, by its own address. */
function loadPage() {
    window.location.reload();
}

/**
 * Loads the page again with the sessions on screen opened in it. What is unsent goes: it is for
 * the caller to look, or to say so to the user who asks for it. `load` is the browser's own part.
 */
export function reloadPage(load: () => void = loadPage) {
    keepOnScreen();
    load();
}

/**
 * Loads the page again once the Mac of `link` serves a newer UI and nothing in the page is
 * unsent, at once or as soon as the last of it was sent or cleared. Returns what stops that.
 */
export function followNewerUi(link: RemoteLink, load?: () => void): () => void {
    let over = false;
    let settling = false;
    const look = async () => {
        if (settling || over || !nothingUnsent()) {
            return;
        }
        settling = true;
        await link.settled();
        settling = false;
        // What came back, or was typed meanwhile, is waited for as before.
        if (!over && nothingUnsent()) {
            over = true;
            reloadPage(load);
        }
    };
    const unwatch = useStore.subscribe((state) => {
        if (state.uiNewer) {
            void look();
        }
    });
    // The store's change has it looked at, unless the store knew already, from before pairing
    // was lost and won again.
    const unlisten = link.onUiChanged(() => {
        useStore.setState({ uiNewer: true });
        void look();
    });
    return () => {
        over = true;
        unwatch();
        unlisten();
    };
}
