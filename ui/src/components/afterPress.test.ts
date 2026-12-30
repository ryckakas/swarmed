import { createElement, type ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppShown, ViewRule } from "../api/types";
import { useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import type { AppItem } from "../transcript";
import { FullViews, type Views } from "./fullView";
import { HtmlView } from "./HtmlView";
import { McpAppView } from "./McpAppView";
import { Touch } from "./touch";

// How a view and an app show by the rule their page goes by (`viewRule.ts`), and what a press does.

const { now, parts, asked } = vi.hoisted(() => ({
    now: { rule: null as ViewRule | null, reaches: [] as string[], elsewhere: false, app: false },
    parts: [] as Record<string, unknown>[],
    asked: { views: [] as string[], apps: 0 },
}));
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));
vi.mock("../viewRule", async (original) => ({
    ...(await original<typeof import("../viewRule")>()),
    useViewRule: () => now.rule,
}));
vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    const viewUrl = async (document: string) => `view:${asked.views.push(document)}`;
    const appUrl = async (): Promise<AppShown & { address: string }> => {
        asked.apps += 1;
        return { id: "a", policy: "", reaches: now.reaches, refused: [], address: "app:1" };
    };
    const { remote } = createMockApi("?remote");
    const { remote: inApp } = createMockApi("?remote&app");
    const api = { ...createMockApi(""), viewUrl, appUrl };
    const elsewhere = () => (now.app ? inApp : remote);
    Object.defineProperty(api, "remote", { get: () => (now.elsewhere ? elsewhere() : undefined) });
    return { api };
});
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Record<string, unknown>, ...more: unknown[]) => {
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

/** What `node` comes to now: its first drawing, or once all that it reads has been read. */
async function drawn(node: ReactNode, reads = 4) {
    let html = "";
    for (let read = 0; read < reads; read++) {
        // A store drawn on the server is its initial state.
        initial.appsAllowed = useStore.getState().appsAllowed;
        parts.length = 0;
        html = drawnAgain(node);
        await new Promise((done) => setTimeout(done, 0));
    }
    return html;
}

/** Presses Show, of which there is one. */
function show() {
    const presses = parts.flatMap(({ children, onClick }) => (children === "Show" ? onClick : []));
    expect(presses).toHaveLength(1);
    for (const press of presses as (() => void)[]) {
        press();
    }
}

const count = (html: string, what: string) => html.split(what).length - 1;
const view = (html: string) => createElement(HtmlView, { html });
const app = (over: Partial<AppItem> = {}) => {
    const item = {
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
        ...over,
    } as unknown as AppItem;
    return createElement(McpAppView, { item, sessionId: 1 });
};
/** `node` on the phone screens, where the stylesheet says how high it stands. */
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

const CANNOT = "This version of macOS cannot keep a view off the network";
const NO_APP = "This version of macOS cannot keep an app off the network";

beforeEach(() => {
    forgotten();
    now.rule = "after_press";
    now.reaches = [];
    now.elsewhere = false;
    now.app = false;
    asked.views = [];
    asked.apps = 0;
    useStore.setState({ appsAllowed: [] });
    vi.stubGlobal("window", new EventTarget());
    vi.stubGlobal("getComputedStyle", () => ({
        getPropertyValue: () => "",
        fontFamily: "a",
        fontSize: "13px",
        colorScheme: "dark",
    }));
});

describe("a view on a page that cannot keep it off the network", () => {
    it("is neither handed over nor loaded before a press on Show", async () => {
        const html = await drawn(view("<p>Hi</p>"));
        expect(html).toContain(CANNOT);
        expect(html).toContain('<div class="after-press" style="min-height:120px">');
        expect(html).not.toContain("<iframe");
        expect(asked.views).toEqual([]);
        show();
        const shown = await drawn(view("<p>Hi</p>"));
        expect(shown).toContain('src="view:1"');
        expect(shown).not.toContain("after-press");
        expect(asked.views).toHaveLength(1);
        expect(asked.views[0]).toContain("<p>Hi</p>");
    });

    it("has the head it has anywhere", async () => {
        const head = (html: string) => html.split('<div class="after-press"')[0];
        const waiting = await drawn(view("<p>Hi</p>"));
        forgotten();
        now.rule = "held";
        const held = await drawn(view("<p>Hi</p>"));
        expect(held.startsWith(head(waiting) ?? "none")).toBe(true);
    });

    it("needs no other press drawn anew, and one of another HTML does", async () => {
        await drawn(view("<p>Hi</p>"));
        show();
        await drawn(view("<p>Hi</p>"));
        forgotten();
        expect(await drawn(view("<p>Hi</p>"))).toContain("<iframe");
        forgotten();
        expect(await drawn(view("<p>Hi there</p>"))).toContain(CANNOT);
    });

    it("needs no other press as its agent updates it", async () => {
        await drawn(view("<p>1 of 2</p>"));
        show();
        await drawn(view("<p>1 of 2</p>"));
        const updated = await drawn(view("<p>2 of 2</p>"));
        expect(updated).not.toContain("after-press");
        expect(updated).toContain('src="view:2"');
        expect(asked.views[1]).toContain("<p>2 of 2</p>");
    });

    it("waits on as its agent updates it before the press", async () => {
        await drawn(view("<p>1 of 2</p>"));
        expect(await drawn(view("<p>2 of 2</p>"))).toContain(CANNOT);
        expect(asked.views).toEqual([]);
    });

    it("is called a page where one is previewed", async () => {
        const page = createElement(HtmlView, { html: "<p>Hi</p>", label: "Page", preview: true });
        expect(await drawn(page)).toContain(
            "This version of macOS cannot keep a page off the network",
        );
    });

    it("stands as high as the stylesheet says on the phone screens", async () => {
        const html = await drawn(onPhone(view("<p>Hi</p>")));
        expect(html).toContain('<div class="after-press">');
        expect(html).toContain('disabled="">Full screen</button>');
    });
});

describe("a view on any other page", () => {
    it("holds its place as while it loads until the rule is known", async () => {
        now.rule = "held";
        const loading = await drawn(view("<p>Hi</p>"), 1);
        forgotten();
        asked.views = [];
        now.rule = null;
        expect(await drawn(view("<p>Hi</p>"))).toBe(loading);
        expect(loading).toContain('class="html-view-frame" style="height:120px"');
        expect(asked.views).toEqual([]);
    });

    it("shows by itself where it is kept in, and on the Mac where it is not shown", async () => {
        now.rule = "held";
        expect(await drawn(view("<p>Hi</p>"))).toContain('src="view:1"');
        forgotten();
        now.rule = "not_shown";
        const html = await drawn(view("<p>Hi</p>"));
        expect(html).toContain("This view shows in Swarmed on the Mac.");
        expect(html).not.toContain("<iframe");
    });
});

describe("an app on a page that cannot keep it off the network", () => {
    it("waits for a press where it names no address, which holds for its server's others", async () => {
        const html = await drawn(app());
        expect(html).toContain(NO_APP);
        expect(html).toContain('<div class="after-press" style="min-height:320px">');
        expect(html).not.toContain("<iframe");
        show();
        expect(await drawn(app())).toContain('src="app:1"');
        forgotten();
        expect(await drawn(app({ toolUseId: "u" }))).toContain('src="app:1"');
        forgotten();
        expect(await drawn(app({ server: "charts" }))).toContain(NO_APP);
    });

    it("has one box and one Show where it names addresses, and says what that cannot promise", async () => {
        now.reaches = ["https://a.example.com", "https://b.example.com"];
        const html = await drawn(app());
        expect(count(html, ">Show</button>")).toBe(1);
        expect(count(html, "mcp-app-consent")).toBe(2);
        expect(html).not.toContain("after-press");
        for (const address of now.reaches) {
            expect(html).toContain(`<code>${address}</code>`);
        }
        expect(html).toContain(
            "This version of macOS cannot keep an app to the addresses it names",
        );
        expect(html).toContain("that name the same addresses, until Swarmed quits.");
        expect(html).not.toContain("and nothing else");
        show();
        const shown = await drawn(app());
        expect(shown).toContain('src="app:1"');
        expect(shown).not.toContain("mcp-app-consent");
    });

    it("has the room of the app for that box, as the stylesheet says it on the phone screens", async () => {
        now.reaches = ["https://a.example.com"];
        const wide = await drawn(app());
        expect(wide).toContain('class="mcp-app-consent" data-room="true" style="min-height:320px"');
        forgotten();
        const phone = await drawn(onPhone(app()));
        expect(phone).toContain('class="mcp-app-consent" data-room="true"><p>');
    });

    it("asks for one that names addresses though one without was shown", async () => {
        await drawn(app());
        show();
        await drawn(app());
        forgotten();
        now.reaches = ["https://a.example.com"];
        expect(await drawn(app())).toContain("mcp-app-consent");
    });
});

describe("what cannot keep them in, in a paired browser", () => {
    beforeEach(() => {
        now.elsewhere = true;
    });

    it("is the browser, for a view and for an app", async () => {
        expect(await drawn(view("<p>Hi</p>"))).toContain("This browser cannot keep a view off");
        forgotten();
        const html = await drawn(app());
        expect(html).toContain("This browser cannot keep an app off the network");
        expect(html).toContain("load from or connect to, until this page is loaded again.");
        expect(html).not.toContain("macOS");
    });

    it("is the browser for an app that names addresses too", async () => {
        now.reaches = ["https://a.example.com"];
        const html = await drawn(app());
        expect(html).toContain("This browser cannot keep an app to the addresses it names");
        expect(html).toContain("that name the same addresses, until this page is loaded again.");
        expect(html).not.toContain("macOS");
    });
});

describe("what cannot keep them in, in the phone app", () => {
    const WEBVIEW = "Android System WebView on this phone cannot";

    beforeEach(() => {
        now.elsewhere = true;
        now.app = true;
    });

    it("is what the user updates there, for a view and for an app", async () => {
        expect(await drawn(view("<p>Hi</p>"))).toContain(
            `<p>${WEBVIEW} keep a view off the network: one that wants to can send out what is in it.</p>`,
        );
        forgotten();
        const html = await drawn(app());
        expect(html).toContain(`${WEBVIEW} keep an app off the network`);
        expect(html).toContain(
            "load from or connect to, until the phone app is started again at the latest.",
        );
    });

    it("is that for an app that names addresses too, and nothing there is a browser or a page", async () => {
        now.reaches = ["https://a.example.com"];
        for (const rule of ["after_press", "held"] as const) {
            forgotten();
            now.rule = rule;
            const html = await drawn(app());
            expect(html.includes(`${WEBVIEW} keep an app to the addresses it names`)).toBe(
                rule === "after_press",
            );
            expect(html).toContain(
                "the same addresses, until the phone app is started again at the latest.",
            );
            expect(html).not.toMatch(/this browser|this page|macOS/i);
        }
    });
});

describe("how long a yes holds", () => {
    it("goes by where the page is, also where an app is kept to its addresses", async () => {
        now.rule = "held";
        now.elsewhere = true;
        now.reaches = ["https://a.example.com"];
        const html = await drawn(app());
        expect(html).toContain("lets it reach these addresses, and nothing else");
        expect(html).toContain("that reach the same addresses, until this page is loaded again.");
        expect(html).not.toContain("Swarmed quits");
    });
});

describe("an app on any other page", () => {
    it("shows by itself where it is kept in, and names its addresses first if it has any", async () => {
        now.rule = "held";
        expect(await drawn(app())).toContain('src="app:1"');
        forgotten();
        now.reaches = ["https://a.example.com"];
        const html = await drawn(app());
        expect(html).toContain("lets it reach these addresses, and nothing else");
        expect(html).toContain("that reach the same addresses, until Swarmed quits.");
        expect(html).not.toContain("<iframe");
    });

    it("holds its place until the rule is known", async () => {
        now.rule = null;
        now.reaches = ["https://a.example.com"];
        const html = await drawn(app());
        expect(html).toContain('class="html-view-frame" style="height:320px"');
        expect(html).not.toContain(">Show</button>");
        expect(html).not.toContain("<iframe");
    });

    it("shows on the Mac where it is not shown", async () => {
        now.rule = "not_shown";
        expect(await drawn(app())).toContain("This app shows in Swarmed on the Mac.");
        expect(asked.apps).toBe(0);
    });
});
