import { createElement, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { lookText, readLook } from "../look";
import { HELLO, TestApp, testPage } from "../testApp";
import { drawnAgain, forgotten } from "../testHooks";

// A page that the phone app kept, opened where nothing reaches its host: no ask is ever answered.

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));
// There is no page to measure, and no portal can be drawn without one.
vi.mock("./useVisibleRoom", async () => {
    const { createContext } = await import("react");
    const room = { top: 0, height: 780, keyboard: false };
    return { FootAt: createContext(""), useVisibleRoom: () => room };
});
vi.mock("react-dom", () => ({ createPortal: (children: ReactNode) => children }));
const drawIn = vi.hoisted(() => vi.fn());
vi.mock("../useAppearance", () => ({ useAppearance: () => undefined, drawIn }));

const LOOK = lookText({
    theme: "dark",
    palette: "plum",
    style: "plain",
    layout: "senior",
    text_scale: 120,
    custom_layout: null,
    stylesheet: "",
});

/** The page as the app opens it, which knows nothing yet: its parts are new each time. */
async function opened() {
    const port = new TestApp({ hello: null });
    vi.doMock("../api", async () => {
        const { bridgeTransport } = await import("../api/bridge");
        const { createHttpApi } = await import("../api/http");
        return { api: createHttpApi(bridgeTransport(port, testPage().page)) };
    });
    const { api } = await import("../api");
    const { RemoteGate } = await import("../components/PairScreen");
    const { takeKeptLook } = await import("../keptLook");
    const { connect, useStore } = await import("../store");
    const { PhoneScreens } = await import("./PhoneScreens");
    takeKeptLook(api.remote?.app, document);
    const disconnect = connect(api);
    const screens = createElement(PhoneScreens, { always: true });
    const draw = async () => {
        // A store drawn on the server is its initial state.
        Object.assign(useStore.getInitialState(), useStore.getState());
        const html = drawnAgain(createElement(RemoteGate, null, screens));
        await vi.advanceTimersByTimeAsync(0);
        return html;
    };
    const ends = () => {
        forgotten();
        disconnect();
    };
    return { port, app: api.remote?.app, draw, ends, useStore };
}

/** How long loading all of the screens may take, on a computer that is busy with other things too. */
const LOADS_MS = 60_000;

let page: Awaited<ReturnType<typeof opened>>;

beforeEach(async () => {
    vi.useFakeTimers();
    vi.resetModules();
    const listens = { addEventListener: () => undefined, removeEventListener: () => undefined };
    vi.stubGlobal("document", { ...listens, body: {}, visibilityState: "visible" });
    vi.stubGlobal("window", { ...listens, document, location: { hash: "", search: "" } });
    vi.stubGlobal("getComputedStyle", () => ({ backgroundColor: "rgb(26, 20, 32)" }));
    vi.stubGlobal("matchMedia", () => ({ ...listens, matches: false }));
    page = await opened();
}, LOADS_MS);
afterEach(() => {
    page.ends();
    drawIn.mockReset();
    vi.unstubAllGlobals();
    vi.useRealTimers();
});

describe("a page whose host answers nothing", () => {
    it("says that its screens are drawn at once in the look that the app kept", async () => {
        const { port, draw, useStore } = page;
        await draw();
        expect(port.toldOf("layers")).toEqual([]);
        port.says({ ...HELLO, offers: ["look"], look: { text: LOOK, background: null } });
        const html = await draw();
        expect(html).toContain("phone-tabs");
        expect(port.toldOf("layers")).toEqual([{ type: "layers", open: 0 }]);
        expect(useStore.getState()).toMatchObject({ look: readLook(LOOK), settings: null });
        // Its colour is there by then, beside the text as it was.
        const told = port.told.map(({ type }) => type);
        expect(told.indexOf("look")).toBeLessThan(told.indexOf("layers"));
        expect(port.toldOf("look")).toEqual([{ type: "look", text: LOOK, background: "#1a1420" }]);
        expect(port.asked.length).toBeGreaterThan(0);
    });

    it("says so within a second where the look that the app kept cannot be drawn", async () => {
        const { port, app, draw, useStore } = page;
        drawIn.mockImplementation((_: Document, chosen: unknown) => {
            if (chosen !== null) {
                throw new TypeError("no such look");
            }
        });
        const after = vi.fn();
        app?.onSaid(after);
        await draw();
        port.says({ ...HELLO, offers: ["look"], look: { text: LOOK, background: null } });
        expect(after).toHaveBeenCalledOnce();
        expect(drawIn).toHaveBeenLastCalledWith(document, null, null, "");
        expect(useStore.getState().look).toBeNull();
        expect(await draw()).toContain("phone-tabs");
        await vi.advanceTimersByTimeAsync(1000);
        expect(port.toldOf("layers")).toEqual([{ type: "layers", open: 0 }]);
        expect(port.toldOf("look")).toEqual([]);
    });

    it("says so after a second where the app has no look yet", async () => {
        const { port, draw } = page;
        port.says({ ...HELLO, offers: ["look"] });
        await draw();
        await vi.advanceTimersByTimeAsync(999);
        await draw();
        expect(port.toldOf("layers")).toEqual([]);
        await vi.advanceTimersByTimeAsync(1);
        expect(port.toldOf("layers")).toEqual([{ type: "layers", open: 0 }]);
        expect(port.toldOf("look")).toEqual([]);
    });
});
