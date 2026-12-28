import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { bridgeTransport } from "./api/bridge";
import type { AppSays } from "./api/bridgeMessages";
import type { AppLook, PhoneApp } from "./api/client";
import { createMockApi } from "./api/mock";
import type { CustomLayout, Settings, Stylesheet } from "./api/types";
import { hexOf, LONGEST_WAIT, takeKeptLook, useLookInApp } from "./keptLook";
import { customLayoutOf, type Look, type LookHeld, lookText, styleOf } from "./look";
import { useStore } from "./store";
import { HELLO, TestApp, testPage } from "./testApp";
import { drawnAgain, forgotten } from "./testHooks";
import { drawIn, useAppearance } from "./useAppearance";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("./testHooks")).hooks,
}));

const LOOK: Look = {
    theme: "dark",
    palette: "plum",
    style: "plain",
    layout: "senior",
    text_scale: 120,
    custom_layout: null,
    stylesheet: "body{}",
};
const KEPT: AppLook = { text: lookText(LOOK), background: "#1a1420" };
const SETTINGS = {
    theme: "light",
    palette: "forest",
    style: "colony",
    layout: "classic",
    text_scale: 100,
    editor: "vim",
} as Settings;
const SHEET = { applied: "p{}", accepted: "accepted{}", file: "file{}" } as Stylesheet;
const HOSTS: AppLook = {
    text: lookText({ ...LOOK, ...SETTINGS, stylesheet: "p{}" }),
    background: "#1a1420",
};
const NOTHING_READ: LookHeld = {
    settings: null,
    customLayout: null,
    layoutRead: false,
    stylesheet: null,
    look: null,
};
const ALL_READ = { ...NOTHING_READ, settings: SETTINGS, layoutRead: true, stylesheet: SHEET };

interface Element {
    id: string;
    textContent: string;
    remove(): void;
}

/** As much of a document as a look is drawn on. */
function blankPage() {
    const inHead: Element[] = [];
    const take = (element: Element) => {
        const at = inHead.indexOf(element);
        if (at >= 0) {
            inHead.splice(at, 1);
        }
    };
    const head = {
        appendChild(element: Element) {
            take(element);
            inHead.push(element);
            return element;
        },
        get lastElementChild() {
            return inHead.at(-1) ?? null;
        },
    };
    const root = { dataset: {} as Record<string, string>, style: { fontSize: "" } };
    const page = {
        documentElement: root,
        head,
        body: {},
        getElementById: (id: string) => inHead.find((element) => element.id === id) ?? null,
        createElement: () => {
            const element = { id: "", textContent: "", remove: () => take(element) };
            return element;
        },
    } as unknown as Document;
    return { page, root, inHead };
}

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
let blank = blankPage();
/** The colour behind the page, as the browser computes it. */
let behind = "rgb(26, 20, 32)";
let themeTurns = new Set<() => void>();

/** What the store holds, for what is drawn and for what is asked of it later. */
function holds(held: Partial<LookHeld>) {
    Object.assign(initial, held);
    useStore.setState(held);
}

/** As much of the screens' root as has to do with the look (`PhoneScreens`). */
function Root({ app, drawn }: { app: PhoneApp | undefined; drawn: () => void }) {
    useAppearance();
    useLookInApp(app, drawn);
    return null;
}

/** An app that keeps looks, or none with `null`, and the page's screens in it. */
function appWith(kept: AppLook | null, offers: Extract<AppSays, { type: "hello" }>["offers"]) {
    const port = new TestApp({ hello: null });
    const { app } = bridgeTransport(port, testPage().page);
    if (app === undefined) {
        throw new Error("the page is in no app");
    }
    const drawn = vi.fn();
    const says = () => port.says({ ...HELLO, offers, look: kept });
    const draw = () => drawnAgain(createElement(Root, { app, drawn }));
    return { app, port, drawn, says, draw };
}

const appKeeping = (kept: AppLook | null) => appWith(kept, ["look"]);

beforeEach(() => {
    vi.useFakeTimers();
    blank = blankPage();
    behind = "rgb(26, 20, 32)";
    themeTurns = new Set();
    vi.stubGlobal("document", blank.page);
    vi.stubGlobal("getComputedStyle", () => ({ backgroundColor: behind }));
    vi.stubGlobal("matchMedia", () => ({
        addEventListener: (_: string, heard: () => void) => themeTurns.add(heard),
        removeEventListener: (_: string, heard: () => void) => themeTurns.delete(heard),
    }));
    holds(NOTHING_READ);
});
afterEach(() => {
    forgotten();
    Object.assign(initial, before);
    useStore.setState(NOTHING_READ);
    vi.unstubAllGlobals();
    vi.useRealTimers();
});

describe("the look that the app kept", () => {
    it("is on the page as the app's first word arrives, before anything is drawn or asked", () => {
        const { app, port, says } = appKeeping(KEPT);
        takeKeptLook(app, blank.page);
        expect(blank.root.dataset).toEqual({});
        says();
        expect(blank.root.dataset).toEqual({
            theme: "dark",
            palette: "plum",
            style: "plain",
            layout: "senior",
        });
        expect(blank.root.style.fontSize).not.toBe("");
        expect(blank.inHead.map(({ textContent }) => textContent)).toEqual(["", "body{}"]);
        expect(port.asked).toEqual([]);
        // It is no word of the host's: nothing may write it back there.
        expect(useStore.getState()).toMatchObject({ ...NOTHING_READ, look: LOOK });
    });

    it("is there too where the app had said its first word by then", () => {
        const { app, says } = appKeeping(KEPT);
        says();
        takeKeptLook(app, blank.page);
        expect(useStore.getState().look).toEqual(LOOK);
    });

    it("is passed over where it is none, and outside the app", () => {
        for (const kept of [null, { text: "not a look", background: null }]) {
            const { app, says } = appKeeping(kept);
            takeKeptLook(app, blank.page);
            says();
        }
        takeKeptLook(undefined, blank.page);
        expect(useStore.getState().look).toBeNull();
        expect(blank.root.dataset).toEqual({});
    });

    it("is undone where it cannot be drawn, and the page starts as one without it", () => {
        const { app, says } = appKeeping(KEPT);
        // The first part of the look is on the page by then.
        vi.spyOn(blank.page, "createElement").mockImplementationOnce(() => {
            throw new TypeError("no element");
        });
        takeKeptLook(app, blank.page);
        const after = vi.fn();
        app.onSaid(after);
        says();
        expect(after).toHaveBeenCalledOnce();
        expect(useStore.getState().look).toBeNull();
        const defaults = blankPage();
        drawIn(defaults.page, null, null, "");
        expect(blank.root).toEqual(defaults.root);
        expect(blank.root.dataset.palette).not.toBe(LOOK.palette);
        expect(blank.inHead.map(({ textContent }) => textContent)).toEqual([""]);
    });

    it("makes way for the host's, whose last part ends it", () => {
        const { app, says, draw } = appKeeping(KEPT);
        takeKeptLook(app, blank.page);
        says();
        holds({ look: LOOK });
        draw();
        expect(blank.root.dataset.palette).toBe("plum");
        holds({ settings: SETTINGS });
        draw();
        expect(blank.root.dataset.palette).toBe("forest");
        expect(blank.inHead.at(-1)?.textContent).toBe("body{}");
        useStore.setState({ layoutRead: true });
        expect(useStore.getState().look).toEqual(LOOK);
        useStore.setState({ stylesheet: SHEET });
        expect(useStore.getState().look).toBeNull();
        holds(ALL_READ);
        draw();
        expect(blank.inHead.at(-1)?.textContent).toBe("p{}");
    });

    describe("where the user took away what it has", () => {
        const custom: CustomLayout = { base: "classic", spacing: 130 };
        const had: Look = { ...LOOK, layout: "custom", custom_layout: custom };
        const off = { ...SHEET, applied: "" };
        const drawnCss = () => blank.inHead.map(({ textContent }) => textContent).join("");

        it.each<[string, Partial<LookHeld>, () => void]>([
            [
                "wording and layout",
                { settings: SETTINGS },
                () => {
                    expect(blank.root.dataset.style).toBe("swarm");
                    expect(styleOf(initial)).toBe("colony");
                    expect("custom" in blank.root.dataset).toBe(false);
                    expect(drawnCss()).toBe("body{}");
                },
            ],
            [
                "custom layout",
                { layoutRead: true },
                () => {
                    expect(customLayoutOf(initial)).toBeNull();
                    expect(drawnCss()).toBe("body{}");
                },
            ],
            [
                "stylesheet",
                { stylesheet: off },
                () => {
                    expect(blank.inHead.map(({ id }) => id)).toEqual(["custom-layout"]);
                    expect(drawnCss()).not.toBe("");
                },
            ],
        ])("draws no %s any more once that is said, whatever failed beside it", (_, said, gone) => {
            const { port, says, draw } = appKeeping({ ...KEPT, text: lookText(had) });
            says();
            holds({ look: had });
            draw();
            expect(blank.root.dataset).toMatchObject({ style: "plain", custom: "" });
            expect(blank.inHead).toHaveLength(2);
            expect(blank.inHead[0]?.textContent).not.toBe("");
            holds(said);
            draw();
            gone();
            expect(port.toldOf("look")).toEqual([]);
        });

        it("has the app keep a look without it", () => {
            const { port, says, draw } = appKeeping({ ...KEPT, text: lookText(had) });
            says();
            holds({ ...ALL_READ, stylesheet: off, look: had });
            draw();
            const [said, ...more] = port.toldOf("look");
            expect(more).toEqual([]);
            expect(JSON.parse(said?.text ?? "")).toEqual({
                theme: "light",
                palette: "forest",
                style: "colony",
                layout: "classic",
                text_scale: 100,
                custom_layout: null,
                stylesheet: "",
            });
        });
    });

    it("never reaches the host with a setting that is changed", async () => {
        const api = createMockApi("?remote");
        const hosts = await api.settings();
        const setSettings = vi.spyOn(api, "setSettings");
        useStore.setState({ look: LOOK });
        await useStore.getState().changeSettings(api, { text_scale: 90 });
        expect(setSettings.mock.calls).toEqual([[{ ...hosts, text_scale: 90 }]]);
        expect(hosts.palette).not.toBe(LOOK.palette);
    });
});

describe("what the app is given to keep", () => {
    it("is the host's look once all of it was said, with the colour behind the page", () => {
        const { port, says, draw } = appKeeping(null);
        says();
        draw();
        holds({ settings: SETTINGS, layoutRead: true });
        draw();
        expect(port.toldOf("look")).toEqual([]);
        holds(ALL_READ);
        draw();
        expect(port.toldOf("look")).toEqual([{ type: "look", ...HOSTS }]);
        expect(HOSTS.text).not.toMatch(/vim|accepted|file\{/);
    });

    it("is nothing where the host says what is kept", () => {
        const { port, says, draw } = appKeeping(HOSTS);
        says();
        holds(ALL_READ);
        draw();
        expect(port.toldOf("look")).toEqual([]);
    });

    it("is nothing of a start whose reads fail half way, but for the colour", () => {
        const { port, says, draw } = appKeeping(KEPT);
        says();
        holds({ look: LOOK });
        draw();
        holds({ settings: SETTINGS });
        draw();
        holds({ layoutRead: true });
        draw();
        expect(port.toldOf("look")).toEqual([]);
        behind = "rgb(255, 255, 255)";
        for (const turned of themeTurns) {
            turned();
        }
        expect(port.toldOf("look")).toEqual([
            { type: "look", text: KEPT.text, background: "#ffffff" },
        ]);
    });

    it("is no colour beside a text that is no look", () => {
        const { port, says, draw } = appKeeping({ text: "not a look", background: null });
        says();
        draw();
        expect(port.toldOf("look")).toEqual([]);
    });

    it("is the colour of now, as the phone goes dark or light under the page", () => {
        const { port, says, draw } = appKeeping(HOSTS);
        says();
        holds(ALL_READ);
        draw();
        behind = "rgb(255, 255, 255)";
        for (const turned of themeTurns) {
            turned();
        }
        expect(port.toldOf("look")).toEqual([
            { type: "look", text: HOSTS.text, background: "#ffffff" },
        ]);
        forgotten();
        expect(themeTurns.size).toBe(0);
    });

    it("is no colour where that is not plain", () => {
        expect(hexOf("rgb(26, 20, 32)")).toBe("#1a1420");
        expect(hexOf("rgb(0, 0, 9)")).toBe("#000009");
        for (const other of ["rgba(0, 0, 0, 0)", "rgba(1, 2, 3, 0.5)", "oklch(0.2 0 0)", ""]) {
            expect(hexOf(other)).toBeNull();
        }
    });
});

describe("the screens count as drawn", () => {
    it("at once in a look that is known, after the app has its colour", () => {
        const { port, drawn, says, draw } = appKeeping(null);
        drawn.mockImplementation(() => expect(port.toldOf("look")).toHaveLength(1));
        says();
        holds(ALL_READ);
        draw();
        expect(drawn).toHaveBeenCalledOnce();
    });

    it("at once in the kept look, without a word from the host", () => {
        const { drawn, says, draw } = appKeeping(KEPT);
        says();
        holds({ look: LOOK });
        draw();
        expect(drawn).toHaveBeenCalledOnce();
    });

    it("in the kept look after the app has the colour of now, where it kept another", () => {
        const { port, drawn, says, draw } = appKeeping(KEPT);
        behind = "rgb(255, 255, 255)";
        const told = { type: "look", text: KEPT.text, background: "#ffffff" };
        drawn.mockImplementation(() => expect(port.toldOf("look")).toEqual([told]));
        says();
        holds({ look: LOOK });
        draw();
        expect(drawn).toHaveBeenCalledOnce();
    });

    it("once the host has said its look, where none was kept", () => {
        const { drawn, says, draw } = appKeeping(null);
        says();
        draw();
        vi.advanceTimersByTime(LONGEST_WAIT / 2);
        expect(drawn).not.toHaveBeenCalled();
        holds(ALL_READ);
        draw();
        expect(drawn).toHaveBeenCalledOnce();
    });

    it("after a moment, where the host says nothing", () => {
        const { drawn, says, draw } = appKeeping(null);
        says();
        draw();
        // Drawn anew meanwhile, or with a part of the look, it waits no longer for that.
        vi.advanceTimersByTime(LONGEST_WAIT - 1);
        forgotten();
        holds({ settings: SETTINGS });
        draw();
        expect(drawn).not.toHaveBeenCalled();
        vi.advanceTimersByTime(1);
        expect(drawn).toHaveBeenCalledOnce();
    });

    it("at once in an app that keeps no look, which never has one", () => {
        const { port, drawn, says, draw } = appWith(null, []);
        says();
        draw();
        expect(drawn).toHaveBeenCalledOnce();
        holds(ALL_READ);
        draw();
        expect(port.toldOf("look")).toEqual([]);
    });

    it("in a browser, where nobody has to be told", () => {
        const drawn = vi.fn();
        drawnAgain(createElement(Root, { app: undefined, drawn }));
        expect(drawn).toHaveBeenCalledOnce();
    });
});
