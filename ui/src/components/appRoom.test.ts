import { createElement } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { drawnAgain, forgotten } from "../testHooks";
import type { AppItem } from "../transcript";
import { FullViews, type Views } from "./fullView";
import { McpAppView } from "./McpAppView";
import { Touch } from "./touch";

// What an app is told of its room on the phone screens, where only the user says how large it is.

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
    const served = { id: "a", policy: "", reaches: [], refused: [], address: "app:1" };
    return { api: { ...createMockApi(""), appUrl: async () => served } };
});

type Does = Record<string, unknown> & { onClick?: () => void };
const { parts, told, FRAME } = vi.hoisted(() => {
    const told: Record<string, unknown>[] = [];
    const inside = { postMessage: (message: Record<string, unknown>) => told.push(message) };
    const FRAME = { contentWindow: inside, clientWidth: 0, clientHeight: 0 };
    return { parts: [] as { tag: unknown; does: Does }[], told, FRAME };
});
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Does, ...more: unknown[]) => {
            parts.push({ tag, does });
            if (does.ref) {
                const box = { clientWidth: 378, offsetHeight: 340 };
                (does.ref as { current: unknown }).current = tag === "iframe" ? FRAME : box;
            }
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

const APP = {
    kind: "app",
    key: 1,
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

/** What the browser says of the phone: it is used with a finger alone. */
const matchMedia = (query: string) => ({ matches: query === "(any-pointer: coarse)" });
const page = Object.assign(new EventTarget(), { matchMedia });
let full: string | null = null;
let watching = new Set<() => void>();

/** The app in a conversation on the phone screens as it is now, once all it reads has been read. */
async function drawn() {
    const views: Views = {
        full,
        open: (id) => {
            full = id;
        },
        close: () => undefined,
        // Its own is tested with the phone screens (`phone/viewFull.test.ts`).
        head: () => null,
        covered: false,
    };
    const app = createElement(McpAppView, { item: APP, sessionId: 1 });
    const node = createElement(
        Touch,
        { value: true },
        createElement(FullViews, { value: views }, app),
    );
    let html = "";
    for (let reads = 0; reads < 3; reads++) {
        parts.length = 0;
        html = drawnAgain(node);
        await new Promise((done) => setTimeout(done, 0));
    }
    return html;
}

/** What the app says to its host. */
function says(message: Record<string, unknown>) {
    const data = { jsonrpc: "2.0", ...message };
    page.dispatchEvent(Object.assign(new Event("message"), { data, source: FRAME.contentWindow }));
}

function starts(appCapabilities: unknown = {}) {
    says({ id: 1, method: "ui/initialize", params: { appCapabilities } });
    says({ method: "ui/notifications/initialized" });
}

/** Its frame has another size, which the browser says. */
function sized(width: number, height: number) {
    Object.assign(FRAME, { clientWidth: width, clientHeight: height });
    for (const sees of watching) {
        sees();
    }
}

/** The user has it fill the screen, 412 by 680. */
async function fills() {
    parts.find(({ does }) => does.children === "Full screen")?.does.onClick?.();
    Object.assign(FRAME, { clientWidth: 412, clientHeight: 680 });
    return await drawn();
}

/** What it was told of its room since the handshake. */
const rooms = () =>
    told.flatMap((message) =>
        message.method === "ui/notifications/host-context-changed" ? [message.params] : [],
    );
const room = (mode: string, width: number, height: number) => ({
    displayMode: mode,
    availableDisplayModes: [mode],
    containerDimensions: { width, height },
});

beforeEach(() => {
    forgotten();
    full = null;
    watching = new Set();
    told.length = 0;
    Object.assign(FRAME, { clientWidth: 378, clientHeight: 240 });
    vi.stubGlobal("window", page);
    vi.stubGlobal("getComputedStyle", () => ({
        getPropertyValue: () => "",
        fontFamily: "a",
        fontSize: "13px",
        colorScheme: "dark",
    }));
    vi.stubGlobal(
        "ResizeObserver",
        class {
            private readonly sees: () => void;
            constructor(sees: () => void) {
                this.sees = sees;
            }
            // As a browser's does: it tells the size there is first.
            observe() {
                watching.add(this.sees);
                this.sees();
            }
            disconnect() {
                watching.delete(this.sees);
            }
        },
    );
});

describe("an app on the phone screens", () => {
    it("is told its room in the handshake, and nothing before it is ready to hear it", async () => {
        await drawn();
        sized(380, 240);
        expect(told).toEqual([]);
        starts();
        const phone = { platform: "mobile", deviceCapabilities: { touch: true, hover: false } };
        const hostContext = { ...room("inline", 380, 240), ...phone };
        expect(told[0]).toMatchObject({ result: { hostContext } });
        expect(rooms()).toEqual([]);
    });

    it("is told of what changed between the handshake and its being ready", async () => {
        await drawn();
        says({ id: 1, method: "ui/initialize", params: {} });
        sized(380, 200);
        expect(rooms()).toEqual([]);
        says({ method: "ui/notifications/initialized" });
        expect(rooms()).toEqual([room("inline", 380, 200)]);
    });

    it("is told as it fills the screen, as that changes, and as it is over", async () => {
        await drawn();
        starts();
        const html = await fills();
        expect(html).toContain('data-full="true"');
        // As it opens, then with the keyboard. What says nothing new is not told, nor that it is
        // folded away.
        sized(412, 380);
        sized(412, 380);
        sized(0, 0);
        full = null;
        Object.assign(FRAME, { clientWidth: 378, clientHeight: 240 });
        await drawn();
        expect(rooms()).toEqual([
            room("fullscreen", 412, 680),
            room("fullscreen", 412, 380),
            room("inline", 378, 240),
        ]);
    });

    it("hears of more room alone where it does not support the full screen", async () => {
        await drawn();
        starts({ availableDisplayModes: ["inline"] });
        await fills();
        expect(rooms()).toEqual([room("inline", 412, 680)]);
    });

    it("cannot have itself fill the screen, nor leave it", async () => {
        const wants = (mode: string) => {
            says({ id: mode, method: "ui/request-display-mode", params: { mode } });
            return told.find((message) => message.id === mode)?.result;
        };
        await drawn();
        starts();
        expect(wants("fullscreen")).toEqual({ mode: "inline" });
        expect(full).toBeNull();
        await fills();
        const opened = full;
        expect(opened).not.toBeNull();
        expect(wants("inline")).toEqual({ mode: "fullscreen" });
        expect(full).toBe(opened);
    });
});
