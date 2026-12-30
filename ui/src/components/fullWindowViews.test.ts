import { createElement, type ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { MAX_APP_HEIGHT } from "../mcpApps";
import { drawnAgain, forgotten } from "../testHooks";
import type { AppItem } from "../transcript";
import { HtmlView } from "./HtmlView";
import { McpAppView } from "./McpAppView";

// What fills the screen on the phone screens (`fullView.ts`) changes nothing in the full window.
// The markup and the messages here were taken from it before that was built, but for what is asked
// over the frame, which is the same in both (`AskedBar.tsx`).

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
    const served = { id: "a", policy: "", reaches: [], refused: ["x"], address: "app:1" };
    const made = { viewUrl: async () => "view:1", appUrl: async () => served };
    return { api: { ...createMockApi(""), ...made } };
});

type Does = Record<string, unknown> & { onClick?: () => void };
const { parts, told, FRAME } = vi.hoisted(() => {
    const told: unknown[] = [];
    const inside = { postMessage: (message: unknown) => told.push(message) };
    return { parts: [] as Does[], told, FRAME: { contentWindow: inside, clientWidth: 380 } };
});
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Does, ...more: unknown[]) => {
            parts.push(does);
            if (does.ref) {
                const box = { clientWidth: 380, getBoundingClientRect: () => ({}) };
                (does.ref as { current: unknown }).current = tag === "iframe" ? FRAME : box;
            }
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

const page = new EventTarget();

/** What `node` comes to once all that it reads has been read. */
async function drawn(node: ReactNode) {
    for (let reads = 0; reads < 4; reads++) {
        drawnAgain(node);
        await new Promise((done) => setTimeout(done, 0));
    }
    parts.length = 0;
    return drawnAgain(node);
}

/** What the frame says to its host. */
function says(data: unknown) {
    page.dispatchEvent(Object.assign(new Event("message"), { data, source: FRAME.contentWindow }));
}

const APP = {
    kind: "app",
    key: 1,
    toolUseId: "t",
    server: "invoices",
    tool: "chart",
    document: "d",
    note: null,
    csp: { connect: [], resources: [], frames: [], base_uris: [] },
    permissions: ["camera"],
    callable: [],
    input: {},
    result: null,
} as unknown as AppItem;

const CHEVRON =
    '<svg class="fold-chevron" viewBox="0 0 10 10" aria-hidden="true"><path d="M3.5 1.5 7 5 3.5 8.5"></path></svg>';
const button = (says: string) => `<button type="button" class="changes-refresh">${says}</button>`;
const note = (says: string) => `<p class="html-view-note">${says}</p>`;
const asked = (what: string, yes: string) =>
    `<div class="request-safe"><div class="html-view-note html-view-asked">${what}<span class="html-view-choices">${button(yes)}${button("Dismiss")}</span></div></div>`;
const fold = (open: boolean, name: string) =>
    `<button type="button" class="html-view-fold" aria-expanded="${open}">${CHEVRON}${name}</button>`;
const frame = (title: string, src: string, rest: string) =>
    `<iframe class="html-view-frame" title="${title}" sandbox="allow-scripts" referrerPolicy="no-referrer" src="${src}" ${rest}></iframe>`;

beforeEach(() => {
    forgotten();
    told.length = 0;
    vi.stubGlobal("window", page);
    vi.stubGlobal("document", page);
    vi.stubGlobal("requestAnimationFrame", () => 0);
    vi.stubGlobal("cancelAnimationFrame", () => undefined);
    vi.stubGlobal("getComputedStyle", () => ({
        getPropertyValue: () => "",
        fontFamily: "a",
        fontSize: "13px",
        colorScheme: "dark",
    }));
});

describe("in the full window", () => {
    it("a view is drawn as tall as it asks to be, with nothing round it and no more to press", async () => {
        const NAME = "View from the species, sandboxed";
        const head = (open: boolean) =>
            `<div class="html-view-head">${fold(open, `<span class="html-view-name">${NAME}</span>`)}${button("Open in browser")}${button("Show the source")}</div>`;
        const network = note(
            "This view asks for files from the network, which views cannot reach. Parts of it may be missing.",
        );
        const link = asked(
            `<div class="html-view-to"><p>This view asks to open <strong>example.com</strong></p><code class="html-view-address">https://example.com/</code></div>`,
            "Open",
        );
        const at = (rest: string) => frame(NAME, "view:1", rest);
        const html = '<p>Hi</p><img src="https://a.example/b.png">';
        const view = createElement(HtmlView, { html });
        expect(await drawn(view)).toBe(
            `<div class="html-view">${head(true)}${network}${at('style="height:120px"')}</div>`,
        );
        says({ swarmedViewHeight: 500 });
        says({ swarmedViewLink: "https://example.com/" });
        expect(await drawn(view)).toBe(
            `<div class="html-view">${head(true)}${network}${link}${at('style="height:500px"')}</div>`,
        );
        parts.find(({ className }) => className === "html-view-fold")?.onClick?.();
        expect(await drawn(view)).toBe(
            `<div class="html-view">${head(false)}${at('hidden="" style="height:500px"')}</div>`,
        );
        // Nothing of whether it scrolls, which it is told only once it is no longer followed.
        expect(told).toEqual([{ swarmedViewMeasure: true }]);
    });

    it("an app is drawn as tall as it asks to be, and told that this is its own to say", async () => {
        const head = `<div class="html-view-head">${fold(true, "App from the invoices server, sandboxed")}</div>`;
        const notes = `${note("Left out of what its server declared: x.")}${note("It asked for camera, which apps are not given here.")}`;
        const message = asked(
            "<span>This app asks to send this to the agent:</span><blockquote>Why?</blockquote>",
            "Send",
        );
        const at = (rest: string) => frame("App from invoices", "app:1", rest);
        const app = createElement(McpAppView, { item: APP, sessionId: 1 });
        expect(await drawn(app)).toBe(
            `<div class="html-view mcp-app">${head}${notes}${at('style="height:320px"')}</div>`,
        );
        const call = { jsonrpc: "2.0" };
        const both = { availableDisplayModes: ["inline", "fullscreen"] };
        says({ ...call, id: 1, method: "ui/initialize", params: { appCapabilities: both } });
        says({ ...call, method: "ui/notifications/initialized", params: {} });
        says({ ...call, id: 2, method: "ui/request-display-mode", params: { mode: "fullscreen" } });
        const content = { type: "text", text: "Why?" };
        says({ ...call, id: 3, method: "ui/message", params: { content } });
        says({ ...call, method: "ui/notifications/size-changed", params: { height: 700 } });
        expect(await drawn(app)).toBe(
            `<div class="html-view mcp-app">${head}${notes}${message}${at('style="height:700px"')}</div>`,
        );
        const [ready, ...later] = told as { method?: string; result?: Does }[];
        expect(ready?.result?.hostContext).toMatchObject({
            displayMode: "inline",
            availableDisplayModes: ["inline"],
            containerDimensions: { width: 380, maxHeight: MAX_APP_HEIGHT },
            platform: "desktop",
            deviceCapabilities: { touch: false },
        });
        expect(later.map(({ method, result }) => method ?? result)).toEqual([
            "ui/notifications/tool-input",
            "ui/notifications/tool-result",
            { mode: "inline" },
        ]);
    });
});
