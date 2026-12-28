import { createElement } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { sampleProjects } from "../api/mock";
import type { AgentEvent, Session } from "../api/types";
import { BackLayers, type Layer, Layers, type PageHistory } from "../back";
import { Touch } from "../components/touch";
import { useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { findSession } from "../tree";
import { Conversation } from "./Conversation";

// With effects that run and what the parts keep, as a view hears its frame in one, and closes with it.
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));
vi.mock("./useFocusBack", () => ({ useFocusBack: () => undefined }));
// What is drawn after what was said keeps things too, which the head of a view would shift.
vi.mock("./Dock", () => ({ Dock: () => null }));
vi.mock("./MessageBox", () => ({ MessageBox: () => null }));
vi.mock("./NextStrip", () => ({ NextStrip: () => null }));
vi.mock("../viewRule", async (original) => ({
    ...(await original<typeof import("../viewRule")>()),
    useViewRule: () => "held",
}));
vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    return { api: { ...createMockApi(""), viewUrl: async () => "view:1" } };
});

type Does = Record<string, unknown>;
const { parts, told, FRAME } = vi.hoisted(() => {
    const told: Record<string, unknown>[] = [];
    const inside = { postMessage: (message: Record<string, unknown>) => told.push(message) };
    return {
        parts: [] as { tag: unknown; does: Does; key: unknown }[],
        told,
        FRAME: { contentWindow: inside },
    };
});
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Does, key: unknown, ...more: unknown[]) => {
            parts.push({ tag, does, key });
            // Only what belongs to a view is there: the transcript has nothing to scroll.
            if (does.ref && String(does.className).startsWith("html-view")) {
                const box = { clientWidth: 378, offsetHeight: 340 };
                (does.ref as { current: unknown }).current = tag === "iframe" ? FRAME : box;
            }
            return runtime.jsxDEV(tag, does, key, ...more);
        },
    };
});

const SESSION = 1;
const page = new EventTarget();
const initial = useStore.getInitialState();
let open: Layer[] = [];

const view = (id: string, html = "<p>Hi</p>", data: unknown = null): AgentEvent => ({
    type: "view",
    id,
    title: `Chart ${id}`,
    html,
    data,
});
const NO_HISTORY: PageHistory = {
    state: () => null,
    push: () => undefined,
    go: () => undefined,
    onArrived: () => undefined,
};

/** The conversation on the phone screens as it is now, once all that it reads has been read. */
async function drawn(events: AgentEvent[], change: Partial<Session> = {}) {
    const session = findSession(sampleProjects(), SESSION);
    if (session === undefined) {
        throw new Error("the sample has no such session");
    }
    const layers = new Layers(NO_HISTORY);
    vi.spyOn(layers, "add").mockImplementation((layer) => {
        open.push(layer);
        return () => {
            open = open.filter((one) => one !== layer);
        };
    });
    const shown = createElement(Conversation, {
        session: { ...session, ...change },
        onBack: () => undefined,
    });
    const node = createElement(
        Touch,
        { value: true },
        createElement(BackLayers, { value: layers }, shown),
    );
    let html = "";
    for (let reads = 0; reads < 4; reads++) {
        // A store drawn on the server is its initial state.
        initial.events = { [SESSION]: events };
        initial.phoneShows = useStore.getState().phoneShows;
        parts.length = 0;
        html = drawnAgain(node);
        await new Promise((done) => setTimeout(done, 0));
    }
    return html;
}

/** Presses the button that says `words`, the last of them for more than one. */
function press(words: string) {
    const found = parts.filter(
        ({ tag, does }) =>
            tag === "button" && (does.children === words || does["aria-label"] === words),
    );
    const press = found.at(-1)?.does.onClick;
    if (typeof press !== "function") {
        throw new Error(`no button says ${words}`);
    }
    press();
}

/** What the frame says to its host. */
function says(data: unknown) {
    page.dispatchEvent(Object.assign(new Event("message"), { data, source: FRAME.contentWindow }));
}

const fullNow = () => useStore.getState().phoneShows[SESSION]?.view ?? null;
const frames = (html: string) => html.match(/<iframe[^>]*>/g);
const HEAD = 'class="phone-view-head"';

beforeEach(() => {
    forgotten();
    open = [];
    told.length = 0;
    initial.projects = sampleProjects();
    useStore.setState({ phoneShows: {}, projects: initial.projects });
    vi.stubGlobal("window", page);
    vi.stubGlobal("document", new EventTarget());
    vi.stubGlobal("getComputedStyle", () => ({
        getPropertyValue: () => "",
        fontFamily: "a",
        fontSize: "13px",
        colorScheme: "dark",
    }));
});

describe("a view over the full screen", () => {
    it("stands in the conversation at one height, with a button that has it fill the screen", async () => {
        const html = await drawn([view("one")]);
        expect(html).toContain('<div class="html-view-room" style="--view-height:240px">');
        expect(html).toContain('data-full="false" data-more="false"');
        expect(html).toContain(">Full screen</button>");
        // How high the frame is, the stylesheet says.
        expect(frames(html)?.join("")).not.toContain("style");
        says({ swarmedViewHeight: 241 });
        expect(await drawn([view("one")])).toContain('data-full="false" data-more="true"');
        expect(html).not.toContain(HEAD);
    });

    it("has its head over it, with the way to what the agent asks, and the same frame", async () => {
        const events = [view("one")];
        const before = await drawn(events);
        press("Full screen");
        const html = await drawn(events);
        expect(html).toContain('data-covered="false" data-viewing="true"');
        // Its room is kept in the conversation, as high as it was there.
        expect(html).toContain('style="--view-height:240px;height:340px"');
        const [, over = ""] = html.split(HEAD);
        expect(over).toContain("<h1>View from the species: Chart one</h1>");
        expect(over).toContain(">Needs you</button>");
        expect(frames(html)).toEqual(frames(before));
        // What lies under takes no press, and is not `inert`, which the view would be with it.
        expect(html).not.toContain("inert");
        press("Needs you");
        expect(fullNow()).toBeNull();
        expect(await drawn(events)).toBe(before);
    });

    it("says how the session stands while nothing is asked", async () => {
        await drawn([view("one")], { status: "working" });
        press("Full screen");
        const html = await drawn([view("one")], { status: "working" });
        expect(html).toContain(HEAD);
        expect(html).not.toContain(">Needs you</button>");
    });

    it("unfolds, and leaves its source", async () => {
        await drawn([view("one")]);
        press("Show the source");
        expect(await drawn([view("one")])).toContain('<pre class="tool-body">');
        press("Full screen");
        const html = await drawn([view("one")]);
        expect(html).not.toContain('<pre class="tool-body">');
        expect(frames(html)?.join("")).not.toContain("hidden");
    });

    it("asks what its page wants between the head and the frame, in presses that are meant", async () => {
        await drawn([view("one")]);
        press("Full screen");
        await drawn([view("one")]);
        says({ swarmedViewLink: "https://example.com/" });
        const html = await drawn([view("one")]);
        const [, over = ""] = html.split(HEAD);
        expect(over.indexOf("asks to open")).toBeGreaterThan(0);
        expect(over.indexOf("asks to open")).toBeLessThan(over.indexOf("<iframe"));
        expect(over).toMatch(
            /<div class="request-safe"><div class="html-view-note[^>]*>.*asks to open/,
        );
    });

    it("is opened and closed by nothing that its page sends", async () => {
        const asks = [
            { swarmedViewScrolls: true },
            { swarmedViewFull: true },
            { swarmedViewHeight: 100_000 },
            { method: "ui/request-display-mode", jsonrpc: "2.0", id: 1 },
        ];
        await drawn([view("one")]);
        asks.forEach(says);
        await drawn([view("one")]);
        expect(fullNow()).toBeNull();
        press("Full screen");
        await drawn([view("one")]);
        const full = fullNow();
        expect(full).not.toBeNull();
        asks.forEach(says);
        await drawn([view("one")]);
        expect(fullNow()).toBe(full);
    });

    it("scrolls inside its frame for as long as it fills the screen", async () => {
        const scrolls = () =>
            told.flatMap((message) =>
                "swarmedViewScrolls" in message ? [message.swarmedViewScrolls] : [],
            );
        await drawn([view("one")]);
        expect(scrolls()).toEqual([false]);
        press("Full screen");
        await drawn([view("one")]);
        press("Close the view");
        await drawn([view("one")]);
        expect(scrolls()).toEqual([false, true, false]);
    });

    it("is one layer for Back, there only while it fills the screen", async () => {
        await drawn([view("one")]);
        expect(open).toEqual([]);
        press("Full screen");
        await drawn([view("one")]);
        expect(open).toHaveLength(1);
        open[0]?.close();
        expect(fullNow()).toBeNull();
        await drawn([view("one")]);
        expect(open).toEqual([]);
    });

    it("closes as it goes from the conversation, and as another goes it stays", async () => {
        const both = [view("one"), view("two")];
        await drawn(both);
        press("Full screen");
        const html = await drawn(both);
        expect(html).toContain("<h1>View from the species: Chart two</h1>");
        const full = fullNow();
        // The view that is not open asks for nothing as it goes.
        useStore.getState().showOnPhone(SESSION, { view: "another" });
        forgotten();
        expect(fullNow()).toBe("another");
        useStore.getState().showOnPhone(SESSION, { view: full });
        await drawn(both);
        expect(await drawn([{ type: "text", text: "Gone." }])).toContain('data-viewing="false"');
        expect(fullNow()).toBeNull();
    });

    it("stays as the conversation is read again, in the same row and sent nothing twice", async () => {
        const sent = () => view("one", "<p>Hi</p>", { n: 1 });
        const row = () => parts.find(({ does }) => does.className === "item item-view")?.key;
        // What is never stored is not there again, and what is comes as other objects.
        const heard: AgentEvent[] = [{ type: "context_now", used: 1 }, sent()];
        await drawn(heard);
        const load = parts.find(({ tag }) => tag === "iframe")?.does.onLoad;
        (load as (event: unknown) => void)({ currentTarget: FRAME });
        expect(told).toContainEqual({ swarmedViewData: { n: 1 } });
        press("Full screen");
        const before = await drawn(heard);
        const [full, key] = [fullNow(), row()];
        told.length = 0;
        expect(await drawn([sent()])).toBe(before.replace('data-key="1"', 'data-key="0"'));
        expect(fullNow()).toBe(full);
        expect(key).toBe(0);
        expect(row()).toBe(key);
        expect(told).toEqual([]);
        // The next update goes to it, as it always did.
        await drawn([sent(), view("one", "", { n: 2 })]);
        expect(told).toEqual([{ swarmedViewData: { n: 2 } }]);
    });

    it("leaves nothing of a session that is gone", async () => {
        await drawn([view("one")]);
        press("Full screen");
        await drawn([view("one")]);
        useStore.setState({ phoneShows: {} });
        forgotten();
        expect(useStore.getState().phoneShows).toEqual({});
    });
});
