// `swarmed://` links handed to the app, for `pnpm dev`, where nothing outside can open one. A
// trigger word sent in any session hands the app a link as if it were clicked outside Swarmed,
// already resolved as the core would resolve it (`links.rs`); the app tells the main window,
// which takes the waiting links (`drainLinks` in `store.ts`). What the window then does is the
// window's own: nothing here sends, opens or fills anything.

import type { Api } from "./client";
import { SAMPLE_CLOSED_SESSION } from "./mockSchedules";
import type { LinkOpened } from "./types";

/** A link as it was clicked, and what the core makes of it. */
export interface SampleLink {
    url: string;
    opened: LinkOpened;
}

/** The draft of `link new`: it names a session as a mention would, which it does not become. */
const SEARCH_BOX = [
    "Add a search box to the storefront header.",
    "",
    "It should search product names as you type. [@3 Why does the CSV export drop the VAT column?] reads the same list.",
].join("\n");

/** The words that hand the sample app a link, each with the link and what the core made of it. */
export const LINK_WORDS: Record<string, SampleLink> = {
    // A draft with an agent and a model both offered, and a mode, which is never taken.
    "link new": {
        url: `swarmed://new/storefront?q=${encodeURIComponent(SEARCH_BOX)}&agent=opencode&model=openrouter/google/gemini-3-pro&mode=bypass`,
        opened: {
            target: {
                kind: "new_task",
                project: "storefront",
                text: SEARCH_BOX,
                agent: "opencode",
                model: "openrouter/google/gemini-3-pro",
            },
            refused: null,
            ignored: ["mode"],
        },
    },
    // Another draft for the same box, with a model Claude Code does not offer: onto what the
    // box holds, it waits beside it.
    "link typed": {
        url: "swarmed://new/storefront?q=Make%20the%20footer%20links%20readable%20in%20dark%20mode.&agent=claude&model=gpt-9",
        opened: {
            target: {
                kind: "new_task",
                project: "storefront",
                text: "Make the footer links readable in dark mode.",
                agent: "claude",
                model: "gpt-9",
            },
            refused: null,
            ignored: [],
        },
    },
    // No draft, only an agent and a model: onto what the box holds, it waits beside it until
    // its agent and model are used, so neither changes under typed words.
    "link picks": {
        url: "swarmed://new/storefront?agent=opencode&model=openrouter/google/gemini-3-pro",
        opened: {
            target: {
                kind: "new_task",
                project: "storefront",
                text: "",
                agent: "opencode",
                model: "openrouter/google/gemini-3-pro",
            },
            refused: null,
            ignored: [],
        },
    },
    // The session the sample's paused schedule goes into, closed.
    "link closed": {
        url: `swarmed://session/${SAMPLE_CLOSED_SESSION.id}`,
        opened: {
            target: {
                kind: "session",
                session_id: SAMPLE_CLOSED_SESSION.id,
                project: "storefront",
                task: "dark-mode",
                closed: true,
            },
            refused: null,
            ignored: [],
        },
    },
    // A task put away, whose session is still open.
    "link put away": {
        url: "swarmed://open/storefront/dark-mode",
        opened: {
            target: { kind: "task", project: "storefront", task: "dark-mode", put_away: true },
            refused: null,
            ignored: [],
        },
    },
    // A task with no session.
    "link no session": {
        url: "swarmed://open/storefront/shop-142",
        opened: {
            target: { kind: "task", project: "storefront", task: "shop-142", put_away: false },
            refused: null,
            ignored: [],
        },
    },
    // A repository the sample does not have.
    "link refused": {
        url: "swarmed://open/shop",
        opened: { target: null, refused: "no repository named shop", ignored: [] },
    },
};

/** The links handed to the sample app and not taken yet, and the main window listening. */
export class MockLinks {
    private waiting: LinkOpened[] = [];
    private readonly listeners = new Set<() => void>();

    /** Hands the app a link, as macOS does when one is clicked, and tells the window. */
    hand(link: SampleLink) {
        this.waiting.push(structuredClone(link.opened));
        for (const listener of this.listeners) {
            listener();
        }
    }

    /** What the window asks of the waiting links: taking them, and hearing of more. */
    api(): Pick<Api, "linksWaiting" | "onLinkWaiting"> {
        return {
            linksWaiting: async () => {
                const taken = this.waiting;
                this.waiting = [];
                return taken;
            },
            onLinkWaiting: async (listener) => {
                this.listeners.add(listener);
                return () => this.listeners.delete(listener);
            },
        };
    }
}
