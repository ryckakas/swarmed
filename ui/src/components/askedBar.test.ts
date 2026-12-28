import { createElement, type ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { SAFE_AFTER_MS } from "../safePress";
import { ASKED_BAR } from "../scrollSpot";
import { drawnAgain, forgotten } from "../testHooks";
import type { AppItem } from "../transcript";
import { FullViews, type Views } from "./fullView";
import { HtmlView } from "./HtmlView";
import { McpAppView } from "./McpAppView";
import { SafePresses } from "./SafePresses";
import { Touch } from "./touch";

// What a view and an app ask the user over their frame, and what a press there does and when.

type Does = Record<string, unknown>;
const { parts, told, opened, sent, place, FRAME } = vi.hoisted(() => {
    const told: Record<string, unknown>[] = [];
    const inside = { postMessage: (message: Record<string, unknown>) => told.push(message) };
    return {
        parts: [] as Record<string, unknown>[],
        told,
        opened: [] as string[],
        sent: [] as string[],
        place: { x: 0, y: 0, width: 380, height: 60 },
        FRAME: { contentWindow: inside, clientWidth: 380 },
    };
});
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));
vi.mock("../viewRule", async (original) => ({
    ...(await original<typeof import("../viewRule")>()),
    useViewRule: () => "held",
}));
vi.mock("../actions", () => ({
    sendOrQueue: async (_session: number, text: string) => void sent.push(text),
}));
vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    const served = { id: "a", policy: "", reaches: [], refused: [], address: "app:1" };
    const openLink = async (url: string) => void opened.push(url);
    const made = { viewUrl: async () => "view:1", appUrl: async () => served, openLink };
    return { api: { ...createMockApi(""), ...made } };
});
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Does, ...more: unknown[]) => {
            parts.push(does);
            if (does.ref) {
                const box = { clientWidth: 380, getBoundingClientRect: () => place };
                (does.ref as { current: unknown }).current = tag === "iframe" ? FRAME : box;
            }
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

/** An app's frame on the phone screens is watched for its size, which stays as it is here. */
class ResizeObserverStandIn {
    observe = () => undefined;
    disconnect = () => undefined;
}

/** What is to be done before the next frame is drawn. */
const frames = new Map<number, () => void>();

/** Draws a frame. */
function framed() {
    const due = [...frames.values()];
    frames.clear();
    for (const does of due) {
        does();
    }
}

let page = new EventTarget();
let now = 0;
let calls = 0;

/** What `node` comes to once all that it reads has been read. */
async function drawn(node: ReactNode) {
    let html = "";
    for (let reads = 0; reads < 4; reads++) {
        parts.length = 0;
        html = drawnAgain(node);
        await new Promise((done) => setTimeout(done, 0));
    }
    return html;
}

/** What the frame says to its host. */
function says(data: unknown) {
    page.dispatchEvent(Object.assign(new Event("message"), { data, source: FRAME.contentWindow }));
}

/** Tells the bar's press guard of `event`, and says whether it lets it through. */
function reaches(on: string, event: Does): boolean {
    const guard = parts.find(({ className }) => className === "request-safe");
    if (guard === undefined) {
        throw new Error("nothing is asked");
    }
    let through = true;
    const stop = () => {
        through = false;
    };
    (guard[on] as (event: Does) => void)({
        timeStamp: now,
        preventDefault: stop,
        stopPropagation: stop,
        ...event,
    });
    return through;
}

/** The click on the button that says `words`, if the guard lets one through now. */
function click(words: string) {
    const [button] = parts.flatMap(({ children, onClick }) => (children === words ? onClick : []));
    if (reaches("onClickCapture", {})) {
        (button as () => void)();
    }
}

/** Presses the button that says `words` with a pointer, which is down for `held` milliseconds. */
function press(words: string, held = 0) {
    const pointer = { pointerId: 1, isPrimary: true };
    reaches("onPointerDownCapture", pointer);
    now += held;
    const up = Object.assign(new Event("pointerup"), pointer);
    Object.defineProperty(up, "timeStamp", { value: now });
    page.dispatchEvent(up);
    click(words);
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
    permissions: [],
    callable: [],
    input: {},
    result: null,
} as unknown as AppItem;

/** A view and an app, each with how it asks to have an address opened. */
const BOTH = [
    [
        "a view",
        "view",
        createElement(HtmlView, { html: "<p>Hi</p>" }),
        (address: unknown) => says({ swarmedViewLink: address }),
    ],
    [
        "an app",
        "app",
        createElement(McpAppView, { item: APP, sessionId: 1 }),
        (url: unknown) => {
            calls += 1;
            says({ jsonrpc: "2.0", id: calls, method: "ui/open-link", params: { url } });
        },
    ],
] as const;

/** `node` in a conversation on the phone screens. */
const onPhone = (node: ReactNode) => {
    const views: Views = {
        full: null,
        open: () => undefined,
        close: () => undefined,
        head: () => null,
        covered: false,
    };
    return createElement(Touch, { value: true }, createElement(FullViews, { value: views }, node));
};

/** Asks an app's host to send `text` to the agent. */
function asksToSend(text: string) {
    const params = { content: { type: "text", text } };
    says({ jsonrpc: "2.0", id: "send", method: "ui/message", params });
}

beforeEach(() => {
    forgotten();
    page = new EventTarget();
    now = 5000;
    calls = 0;
    for (const list of [told, opened, sent]) {
        list.length = 0;
    }
    vi.spyOn(performance, "now").mockImplementation(() => now);
    vi.stubGlobal("window", page);
    vi.stubGlobal("document", page);
    vi.stubGlobal("ResizeObserver", ResizeObserverStandIn);
    frames.clear();
    place.y = 0;
    let asked = 0;
    vi.stubGlobal("requestAnimationFrame", (does: () => void) => {
        asked += 1;
        frames.set(asked, does);
        return asked;
    });
    vi.stubGlobal("cancelAnimationFrame", (which: number) => frames.delete(which));
    vi.stubGlobal("getComputedStyle", () => ({
        getPropertyValue: () => "",
        fontFamily: "a",
        fontSize: "13px",
        colorScheme: "dark",
    }));
});

describe.each(BOTH)("an address that %s asks to have opened", (_who, by, node, asks) => {
    it("is told with its host by itself, before the whole of it", async () => {
        await drawn(node);
        const long = `https://known.example.${"a".repeat(4000)}@other.example/way`;
        asks(long);
        expect(await drawn(node)).toContain(
            `<p>This ${by} asks to open <strong>other.example</strong></p><code class="html-view-address">${long}</code>`,
        );
    });

    it("is told alone where it is mail", async () => {
        await drawn(node);
        asks("mailto:nobody@example.test");
        expect(await drawn(node)).toContain(
            `<p>This ${by} asks to open </p><code class="html-view-address">mailto:nobody@example.test</code>`,
        );
    });

    it("is opened as it is shown, and once", async () => {
        await drawn(node);
        asks("HTTPS://Known.Example\\@other.example");
        expect(await drawn(node)).toContain(">https://known.example/@other.example</code>");
        now += SAFE_AFTER_MS;
        press("Open");
        expect(opened).toEqual(["https://known.example/@other.example"]);
        expect(await drawn(node)).not.toContain("asks to open");
        expect(opened).toHaveLength(1);
    });

    it("is not opened when it is dismissed", async () => {
        await drawn(node);
        asks("https://example.test/");
        await drawn(node);
        now += SAFE_AFTER_MS;
        press("Dismiss");
        expect(await drawn(node)).not.toContain("asks to open");
        expect(opened).toEqual([]);
    });

    it("stays until it is answered, whatever else is asked for meanwhile", async () => {
        await drawn(node);
        asks("https://one.example.test/");
        const first = await drawn(node);
        now += SAFE_AFTER_MS;
        asks("https://two.example.test/");
        asks("javascript:alert(1)");
        expect(await drawn(node)).toBe(first);
        press("Open");
        expect(opened).toEqual(["https://one.example.test/"]);
        await drawn(node);
        asks("https://two.example.test/");
        expect(await drawn(node)).toContain("<strong>two.example.test</strong>");
    });

    it("is not asked about where it is no web or mail address", async () => {
        await drawn(node);
        for (const other of ["file:///etc/hosts", "https://", "", 7, null]) {
            asks(other);
        }
        expect(await drawn(node)).not.toContain("asks to open");
    });

    it("takes no press in its first moment, by a pointer or a key", async () => {
        await drawn(node);
        asks("https://example.test/");
        await drawn(node);
        now += SAFE_AFTER_MS - 1;
        press("Open");
        // A key says only when it acted, and has no pointer.
        now += 400;
        asks("https://example.test/");
        expect(opened).toEqual([]);
        click("Open");
        expect(opened).toHaveLength(1);
        await drawn(node);
        asks("https://example.test/");
        await drawn(node);
        click("Open");
        expect(opened).toHaveLength(1);
        expect(await drawn(node)).toContain("asks to open");
    });

    it("takes no press that began before that was over, however long it is held", async () => {
        await drawn(node);
        asks("https://example.test/");
        await drawn(node);
        now += SAFE_AFTER_MS - 100;
        press("Open", 3000);
        expect(opened).toEqual([]);
        press("Open");
        expect(opened).toHaveLength(1);
    });

    it("takes no press just after it was moved, and then takes one again", async () => {
        await drawn(node);
        asks("https://example.test/");
        await drawn(node);
        now += SAFE_AFTER_MS;
        framed();
        place.y = -120;
        framed();
        press("Open");
        click("Open");
        now += SAFE_AFTER_MS - 1;
        framed();
        press("Open");
        expect(opened).toEqual([]);
        now += 1;
        framed();
        press("Open");
        expect(opened).toHaveLength(1);
        // And its place is looked at no longer than it stands.
        await drawn(node);
        expect(frames.size).toBe(0);
    });

    it("takes no press that began before it was moved, however long it is held", async () => {
        await drawn(node);
        asks("https://example.test/");
        await drawn(node);
        now += SAFE_AFTER_MS;
        framed();
        const pointer = { pointerId: 1, isPrimary: true };
        reaches("onPointerDownCapture", pointer);
        place.y = 40;
        now += 50;
        framed();
        now += SAFE_AFTER_MS;
        click("Open");
        expect(opened).toEqual([]);
    });

    it("is asked about under a finger as with a pointer", async () => {
        const phone = onPhone(node);
        const bar = (html: string) =>
            /<div class="request-safe">.*?<\/span><\/div><\/div>/.exec(html);
        await drawn(node);
        asks("https://example.test/");
        const here = bar(await drawn(node))?.[0];
        forgotten();
        await drawn(phone);
        asks("https://example.test/");
        expect(here).toContain("asks to open");
        expect(bar(await drawn(phone))?.[0]).toBe(here);
    });
});

it("is this bar alone that is watched for being moved, and no request of the agent's", async () => {
    const held = { children: "Allow?" };
    await drawn(createElement(SafePresses, held));
    expect(frames.size).toBe(0);
});

describe("a bar in which something is asked", () => {
    /** Whether one is drawn that a conversation pauses for (`useScrollSpot.ts`). */
    const pauses = () =>
        parts.some(({ className }) => String(className).split(" ").includes(ASKED_BAR));

    it.each(BOTH)("is what the conversation of %s pauses for, until it goes", async (...of) => {
        const [, , node, asks] = of;
        await drawn(node);
        expect(pauses()).toBe(false);
        asks("https://example.com/");
        await drawn(node);
        expect(pauses()).toBe(true);
        now += SAFE_AFTER_MS;
        press("Dismiss");
        await drawn(node);
        expect(pauses()).toBe(false);
    });

    it("is one too where an app asks to send something", async () => {
        const [, , app] = BOTH[1];
        await drawn(app);
        asksToSend("Hello");
        await drawn(app);
        expect(pauses()).toBe(true);
    });
});

describe("what an app asks", () => {
    const [, [, , app, asks]] = BOTH;

    it("is one thing at a time: another is refused until that is answered", async () => {
        await drawn(app);
        asks("https://one.example.test/");
        asks("https://two.example.test/");
        asksToSend("Why?");
        const refused = told.flatMap(({ id, error }) => (error ? [id] : []));
        expect(refused).toEqual([2, "send"]);
        const html = await drawn(app);
        expect(html).toContain("<strong>one.example.test</strong>");
        expect(html).not.toContain("Why?");
    });

    it("is sent as it is shown, and by no press in its first moment", async () => {
        await drawn(app);
        asksToSend("Why?");
        expect(await drawn(app)).toContain("<blockquote>Why?</blockquote>");
        press("Send");
        expect(sent).toEqual([]);
        now += SAFE_AFTER_MS;
        press("Send");
        expect(sent).toEqual(["Why?"]);
        expect(opened).toEqual([]);
    });
});
