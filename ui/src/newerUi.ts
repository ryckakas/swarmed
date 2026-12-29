import type { RemoteLink } from "./api/client";
import { handOverDrafts } from "./keepDrafts";
import { useKept } from "./keptNotes";
import { keepOnScreen, useStore } from "./store";
import { unsentWaits } from "./unsentWaits";

// A page in a browser elsewhere stays open for days, while Swarmed on the Mac is updated under
// it: it then calls commands that may have changed, and a part it loads on demand is no longer
// there. So once the Mac serves another UI (`RemoteLink.onUiChanged`), the page loads itself
// again, back in the sessions it showed. What was typed and not sent is in memory only
// (`unsent.ts`), so while there is any the page waits, and says so (`UpdatedNotice.tsx`). The phone
// app keeps text for the next page, so there it waits only for what is not kept, or is on the screen
// (`unsentWaits.ts`).
//
// While the phone's photo chooser is open, the page waits too, though nothing is unsent so far: what
// is picked there comes to this very page (`phone/choosing.ts`).
//
// A message leaves its box as Send is pressed, before the Mac has it, and comes back if it could
// not be sent. And a page that loads while the Mac cannot be reached, as often on a phone, is gone
// for the browser's own error page. So nothing unsent is not enough: the calls under way are
// waited for, and the Mac to answer (`RemoteLink.settled`), then it is looked at again. Every page
// takes the UI of its own first listing for its own, so one that was just loaded finds nothing
// newer and never goes round.

/** Whether the page waits, for what is unsent or for a photo that is being chosen. */
function isWaiting(): boolean {
    const state = useStore.getState();
    return state.choosingPhotos || unsentWaits(state, useKept.getState()).places.length > 0;
}

/**
 * Whether the page can load itself again now. What was typed last is handed to the phone app first,
 * and may be found to be more than it keeps.
 */
function mayLoad(): boolean {
    if (isWaiting()) {
        return false;
    }
    handOverDrafts();
    return !isWaiting();
}

/** Loads the page this window shows once more, by its own address. */
function loadPage() {
    window.location.reload();
}

/**
 * Loads the page again with the sessions on screen opened in it. What is unsent goes, but for what
 * the phone app keeps: it is for the caller to look, or to say so to the user who asks for it.
 * `load` is the browser's own part.
 */
export function reloadPage(load: () => void = loadPage) {
    handOverDrafts();
    keepOnScreen();
    load();
}

/**
 * Loads the page again once the Mac of `link` serves a newer UI and the page waits for nothing, at
 * once or as soon as the last of it was sent or cleared. Returns what stops that.
 */
export function followNewerUi(link: RemoteLink, load?: () => void): () => void {
    let over = false;
    let settling = false;
    const look = async () => {
        if (settling || over || !mayLoad()) {
            return;
        }
        settling = true;
        await link.settled();
        settling = false;
        // What came back, or was typed meanwhile, is waited for as before.
        if (!over && mayLoad()) {
            over = true;
            reloadPage(load);
        }
    };
    const lookAgain = () => {
        if (useStore.getState().uiNewer) {
            void look();
        }
    };
    const unwatch = [useStore.subscribe(lookAgain), useKept.subscribe(lookAgain)];
    // The store's change has it looked at, unless the store knew already, from before pairing
    // was lost and won again.
    const unlisten = link.onUiChanged(() => {
        useStore.setState({ uiNewer: true });
        void look();
    });
    return () => {
        over = true;
        for (const stop of unwatch) {
            stop();
        }
        unlisten();
    };
}
