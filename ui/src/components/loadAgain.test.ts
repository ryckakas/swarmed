import { createElement, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LINK_UP, LinkError, type LinkStanding } from "../api/client";
import { useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import type { AppItem } from "../transcript";
import { FullViews, type Views } from "./fullView";
import { HtmlView } from "./HtmlView";
import { McpAppView } from "./McpAppView";
import { Touch } from "./touch";

// A view and an app whose document does not come, in the phone app's page, and what loads them again.

type Does = Record<string, unknown> & { onLoad?: (event: object) => void; onClick?: () => void };
const { now, parts, hears } = vi.hoisted(() => ({
    /** How many documents were handed over, and whether handing one over fails. */
    now: { given: 0, refuses: null as Error | null },
    parts: [] as Does[],
    hears: new Set<(view: string) => void>(),
}));
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));
vi.mock("../viewRule", async (original) => ({
    ...(await original<typeof import("../viewRule")>()),
    useViewRule: () => "held",
}));
vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    const api = createMockApi("?remote&app");
    const given = async () => {
        now.given += 1;
        if (now.refuses !== null) {
            throw now.refuses;
        }
        return `https://views.swarmed.invalid/${now.given}`;
    };
    const appUrl = async () => {
        const address = await given();
        return { id: `${now.given}`, policy: "", reaches: [], refused: [], address };
    };
    const onViewFailed = (listener: (view: string) => void) => {
        hears.add(listener);
        return () => hears.delete(listener);
    };
    const { remote } = api;
    const app = { ...remote?.app, onViewFailed };
    return { api: { ...api, viewUrl: given, appUrl, remote: { ...remote, app } } };
});
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Does, ...more: unknown[]) => {
            parts.push(does);
            if (does.ref) {
                const box = { clientWidth: 380, contentWindow: { postMessage: () => undefined } };
                (does.ref as { current: unknown }).current = box;
            }
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

const initial = useStore.getInitialState();
const DOWN: LinkStanding = { up: false, kind: "offline", since: 1000, trying: false };

/** `node` on the phone screens, once all that it reads has been read. */
async function drawn(node: ReactNode, reads = 4) {
    const views: Views = {
        full: null,
        open: () => undefined,
        close: () => undefined,
        head: () => null,
        covered: false,
    };
    const inside = createElement(FullViews, { value: views }, node);
    let html = "";
    for (let read = 0; read < reads; read++) {
        parts.length = 0;
        html = drawnAgain(createElement(Touch, { value: true }, inside));
        await new Promise((done) => setTimeout(done, 0));
    }
    return html;
}

/** The app says that nothing came into the frame of the document handed over as the `nth`. */
function lost(nth: number) {
    for (const listener of hears) {
        listener(`${nth}`);
    }
}

/** The frame of the `nth` has loaded, with whatever is in it. */
function loads(nth: number) {
    const frame = parts.find(({ src }) => src === `https://views.swarmed.invalid/${nth}`);
    frame?.onLoad?.({ currentTarget: {} });
}

/** Presses Load again, of which there is one. */
function pressed() {
    const presses = parts.flatMap(({ children, onClick }) =>
        children === "Load again" && onClick ? [onClick] : [],
    );
    expect(presses).toHaveLength(1);
    presses[0]?.();
}

const at = (nth: number) => `src="https://views.swarmed.invalid/${nth}"`;
const view = (html = "<p>Hi</p>") => createElement(HtmlView, { html });
const app = () => {
    const item = {
        kind: "app",
        toolUseId: "t",
        server: "invoices",
        tool: "chart",
        document: "d",
        note: null,
        csp: { connect: [], resources: [], frames: [], base_uris: [] },
        permissions: [],
        callable: [],
        input: {},
        result: null,
    } as unknown as AppItem;
    return createElement(McpAppView, { item, sessionId: 1 });
};
const NOT_LOADED = /<div class="view-not-loaded" role="status"><p>This (view|app) did not load\./;
const NEWER = "The newest version of this view did not load.";

beforeEach(() => {
    forgotten();
    now.given = 0;
    now.refuses = null;
    initial.link = LINK_UP;
    vi.stubGlobal("window", new EventTarget());
    vi.stubGlobal(
        "ResizeObserver",
        class {
            observe() {}
            disconnect() {}
        },
    );
    vi.stubGlobal("getComputedStyle", () => ({
        getPropertyValue: () => "",
        fontFamily: "a",
        fontSize: "13px",
        colorScheme: "dark",
    }));
});
afterEach(() => {
    forgotten();
    initial.link = LINK_UP;
    expect(hears.size).toBe(0);
});

describe.each([
    ["a view", view],
    ["an app", app],
])("%s that did not come into its frame", (_, shown) => {
    it("says so in its place, and comes with a press on Load again", async () => {
        expect(await drawn(shown())).toContain(at(1));
        lost(1);
        const html = await drawn(shown());
        expect(html).toMatch(NOT_LOADED);
        expect(html).not.toContain("<iframe");
        expect(now.given).toBe(1);
        pressed();
        const again = await drawn(shown());
        expect(again).toContain(at(2));
        expect(again).not.toMatch(NOT_LOADED);
    });

    it("says so as well where its frame says that it has loaded, whichever comes first", async () => {
        await drawn(shown());
        loads(1);
        await drawn(shown());
        lost(1);
        expect(await drawn(shown())).toMatch(NOT_LOADED);
    });

    it("is not touched by what is said of another, or of the try before", async () => {
        await drawn(shown());
        lost(7);
        expect(await drawn(shown())).toContain(at(1));
        lost(1);
        await drawn(shown());
        pressed();
        await drawn(shown());
        lost(1);
        expect(await drawn(shown())).toContain(at(2));
    });

    it("comes by itself as the link is back, once each time, and never with the link up", async () => {
        await drawn(shown());
        lost(1);
        await drawn(shown());
        initial.link = DOWN;
        const html = await drawn(shown());
        expect(html).toMatch(NOT_LOADED);
        // What needs the Mac is off as long as that cannot be reached.
        expect(html).toContain('<fieldset class="needs-host" disabled="">');
        expect(now.given).toBe(1);
        initial.link = LINK_UP;
        expect(await drawn(shown())).toContain(at(2));
        lost(2);
        expect(await drawn(shown(), 8)).toMatch(NOT_LOADED);
        expect(now.given).toBe(2);
    });

    it("says so where it could not even be handed over", async () => {
        initial.link = DOWN;
        now.refuses = new LinkError();
        expect(await drawn(shown())).toMatch(NOT_LOADED);
        now.refuses = null;
        initial.link = LINK_UP;
        expect(await drawn(shown())).toContain(at(2));
    });
});

describe("an update of a view that did not come", () => {
    it("leaves the one shown where it is, says so over it, and comes with a press", async () => {
        await drawn(view("<p>1 of 2</p>"));
        loads(1);
        expect(await drawn(view("<p>2 of 2</p>"))).toContain(at(2));
        lost(2);
        const html = await drawn(view("<p>2 of 2</p>"));
        expect(html).toContain(at(1));
        expect(html).not.toContain(at(2));
        expect(html).toContain(NEWER);
        expect(html).not.toMatch(NOT_LOADED);
        pressed();
        const again = await drawn(view("<p>2 of 2</p>"));
        expect(again).toContain(at(1));
        expect(again).toContain(at(3));
        expect(again).not.toContain(NEWER);
        loads(3);
        const updated = await drawn(view("<p>2 of 2</p>"));
        expect(updated).toContain(at(3));
        expect(updated).not.toContain(at(1));
    });

    it("says so in its place where it had taken that of the one before already", async () => {
        await drawn(view("<p>1 of 2</p>"));
        loads(1);
        await drawn(view("<p>2 of 2</p>"));
        loads(2);
        await drawn(view("<p>2 of 2</p>"));
        lost(2);
        expect(await drawn(view("<p>2 of 2</p>"))).toMatch(NOT_LOADED);
    });

    it("is none where the one before did not come, and the update did", async () => {
        await drawn(view("<p>1 of 2</p>"));
        await drawn(view("<p>2 of 2</p>"));
        lost(1);
        const html = await drawn(view("<p>2 of 2</p>"));
        expect(html).toContain(at(2));
        expect(html).not.toContain("did not load");
    });
});
