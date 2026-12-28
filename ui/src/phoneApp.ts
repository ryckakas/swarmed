import { useSyncExternalStore } from "react";
import { api } from "./api";
import type { AppHost, AppOffer } from "./api/client";

// The phone app around the page, if there is one (`RemoteLink.app`). That it is there is all that
// tells such a page from one in a browser: never its address, its size or what the browser calls
// itself.
//
// The app and the host are updated apart from each other. So whatever needs more of the app than the
// link to the host asks for that by its name here, and is left out where the app does not bring it.

/** Whether this page is inside the phone app. */
export function inPhoneApp(): boolean {
    return api.remote?.app !== undefined;
}

/** Whether the app around this page has said its first word; in a browser there is none to wait for. */
export function useAppSaid(): boolean {
    return useOfApp(() => api.remote?.app?.said() ?? true);
}

/**
 * Whether what goes by the name `offer` can be had in this window: in a browser and on the Mac
 * always, inside the phone app where that version of it brings it.
 */
export function useOffered(offer: AppOffer): boolean {
    return useOfApp(() => api.remote?.app?.offers(offer) ?? true);
}

/** Has the phone app show its own screen over the page; `null` where there is none to be had. */
export function useOwnScreen(): (() => void) | null {
    const offered = useOffered("own-screen");
    const app = api.remote?.app;
    return offered && app !== undefined ? app.showOwnScreen : null;
}

/** The host this page is of, as the user named it in the phone app; `null` where that named none. */
export function useAppHost(): AppHost | null {
    return useOfApp(() => api.remote?.app?.host() ?? null);
}

/** What `read` reads of the app, again once the app has said its first word. */
function useOfApp<Read>(read: () => Read): Read {
    return useSyncExternalStore(onSaid, read, read);
}

function onSaid(listener: () => void): () => void {
    return api.remote?.app?.onSaid(listener) ?? (() => undefined);
}
