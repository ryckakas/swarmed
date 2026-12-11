// Sessions in windows of their own, in `pnpm dev`. A browser has no windows of Swarmed's: popping
// a session out opens its window's page, `?session=<id>`, in a tab of its own, or brings that tab
// forward if this one opened it. Each tab has its own sample data and memory, so no draft travels
// between them, and the tab this one opened is not heard of again: Dock back closes it, and
// showing another session from it does nothing.

import type { Api } from "./client";

type WindowsApi = Pick<
    Api,
    | "sessionWindowOpen"
    | "sessionWindowForward"
    | "sessionWindowDraft"
    | "sessionWindowDock"
    | "sessionShow"
    | "sessionWindows"
    | "onSessionWindowClosed"
    | "onWindowCloseAsked"
    | "configurationSaved"
    | "onConfigurationSaved"
>;

/** The window calls of the sample: a tab for each session popped out. */
export function windowsApi(): WindowsApi {
    const tabs = new Map<number, Window>();
    return {
        sessionWindowOpen: async (id) => {
            const tab = tabs.get(id);
            if (tab && !tab.closed) {
                tab.focus();
                return false;
            }
            const opened = window.open(`?session=${id}`, `swarmed-session-${id}`);
            if (opened) {
                tabs.set(id, opened);
            }
            // The tab has memory of its own: the draft stays where it was typed.
            return false;
        },
        sessionWindowForward: async (id) => {
            const tab = tabs.get(id);
            tab?.focus();
            return tab !== undefined && !tab.closed;
        },
        sessionWindowDraft: async () => null,
        sessionWindowDock: async () => {
            window.close();
        },
        sessionShow: async () => undefined,
        sessionWindows: async () => [],
        onSessionWindowClosed: async () => () => undefined,
        onWindowCloseAsked: async () => () => undefined,
        // Each tab has its own sample configuration: nothing to tell the others.
        configurationSaved: async () => undefined,
        onConfigurationSaved: async () => () => undefined,
    };
}
