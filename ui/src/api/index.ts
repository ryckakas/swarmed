import { appPort, bridgeTransport, pageAround } from "./bridge";
import type { Api } from "./client";
import { browserTransport, createHttpApi } from "./http";
import { createMockApi } from "./mock";
import { tauriApi } from "./tauri";

/** Tauri injects this global into its webview; a plain browser tab does not have it. */
const insideTauri = "__TAURI_INTERNALS__" in globalThis;

/**
 * The app's own window reaches the app through Tauri, and a page in the phone app reaches its host
 * through that (`bridge.ts`), in development too. A browser tab is the sample in
 * development (`pnpm dev`, which `?remote` makes a window elsewhere), and otherwise a window
 * elsewhere on the tailnet, served by the Mac (`http.ts`).
 */
function chosen(): Api {
    if (insideTauri) {
        return tauriApi;
    }
    const port = appPort();
    if (port !== null) {
        return createHttpApi(bridgeTransport(port, pageAround()));
    }
    if (import.meta.env.DEV) {
        // Tests run where there is no window, and so no address.
        return createMockApi(typeof window === "undefined" ? "" : window.location.search);
    }
    return createHttpApi(browserTransport());
}

export const api: Api = chosen();
export type { Api } from "./client";
export type * from "./types";
