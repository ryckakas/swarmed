import { createElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { LINK_UP, type LinkStanding, type PhoneApp, type RemoteLink } from "../api/client";
import { sampleProjects } from "../api/mock";
import type { AgentEvent, Session } from "../api/types";
import { HtmlView } from "../components/HtmlView";
import { McpAppView } from "../components/McpAppView";
import { useElsewhere } from "../components/OnTheMac";
import { RemoteGate } from "../components/PairScreen";
import { Touch } from "../components/touch";
import { UpdatedNotice } from "../components/UpdatedNotice";
import { useStore } from "../store";
import { findSession } from "../tree";
import { Conversation } from "./Conversation";
import { LinkLine } from "./LinkLine";
import { MessageBox } from "./MessageBox";
import { PhoneScreens } from "./PhoneScreens";
import { OwnScreen, TaskList } from "./TaskList";
import { TABS } from "./tabs";

// The phone screens inside the sample's phone app.
vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    return { api: createMockApi("?remote&app") };
});
// There is no page to measure, and no portal can be drawn without one.
vi.mock("./useVisibleRoom", async () => {
    const { createContext } = await import("react");
    const room = { top: 0, height: 780, keyboard: false };
    return { FootAt: createContext(""), useVisibleRoom: () => room };
});
vi.mock("react-dom", () => ({ createPortal: (children: ReactNode) => children }));

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const { remote } = api;
const DOWN: LinkStanding = { up: false, kind: "offline", since: 1000, trying: false };
/** The sample's session that waits with a request. */
const SESSION = 1;
/** A newer version is there, and something typed and not sent keeps it waiting. */
const UPDATED = { uiNewer: true, compactKeeps: { [SESSION]: "the plan" } };

const screens = () => renderToStaticMarkup(createElement(PhoneScreens, { always: true }));
const touched = (children: ReactNode) =>
    renderToStaticMarkup(createElement(Touch, { value: true }, children));

/** Has the page be in the sample's app, but for `part` of it. */
function inAppWith(part: Partial<PhoneApp>) {
    if (remote?.app === undefined) {
        throw new Error("the sample is in no app");
    }
    api.remote = { ...remote, app: { ...remote.app, ...part } };
}

/** Says where what the host does serve is shown. */
const Where = () => useElsewhere("overview");

/** What stands in `html` from the first `<tag` to the end of that element. */
function part(html: string, tag: string): string {
    return new RegExp(`<${tag}[ >].*?</${tag}>`, "s").exec(html)?.[0] ?? "";
}

function sampleSession(): Session {
    const session = findSession(sampleProjects(), SESSION);
    if (session === undefined) {
        throw new Error("the sample has no such session");
    }
    return session;
}

beforeEach(() => {
    Object.assign(initial, {
        projects: [],
        load: "loading",
        link: LINK_UP,
        phoneTab: null,
        snoozeNow: Date.now(),
    });
});
afterEach(() => {
    Object.assign(initial, before);
    if (remote !== undefined) {
        api.remote = remote;
    }
});

describe("the screens before their first listing", () => {
    it.each(TABS.map(({ id }) => id))("have the head of %s and the bar where they stay", (id) => {
        initial.phoneTab = id;
        const waiting = screens();
        initial.load = "ready";
        const listed = screens();
        expect(part(waiting, "header")).not.toBe("");
        expect(part(waiting, "header")).toBe(part(listed, "header"));
        expect(part(waiting, "nav")).toBe(part(listed, "nav"));
        // What is around both is the same too: only what lies between them is another.
        const [over] = waiting.split("</header>");
        expect(listed.startsWith(`${over}</header>`)).toBe(true);
    });

    it.each(TABS.map(({ id }) => id))("say under the head of %s whom they wait for", (id) => {
        initial.phoneTab = id;
        const waiting = screens();
        const [, under = ""] = waiting.split("</header>");
        expect(under).toMatch(
            /^<div class="phone-scroll"><p class="phone-opening" role="status">Connecting to Studio…<\/p>/,
        );
        expect(under).toContain('class="skeleton"');
        initial.load = "ready";
        initial.projects = sampleProjects();
        const listed = screens();
        expect(listed).not.toContain("phone-opening");
        expect(listed).not.toContain("Studio");
    });

    it("have a line without a name where the app named no host", () => {
        inAppWith({ host: () => null });
        expect(screens()).toContain('<p class="phone-opening" role="status">Connecting…</p>');
    });

    it("stay while there is no link to read one over", () => {
        const waiting = screens();
        initial.link = DOWN;
        initial.load = { error: "The Mac did not answer." };
        expect(screens()).toBe(waiting);
    });

    it("make way for what the host refused", () => {
        initial.load = { error: "no such table: projects" };
        const html = screens();
        expect(html).toContain("no such table: projects");
        expect(html).toContain("Try again</button>");
        expect(html).not.toContain("phone-tabs");
    });

    it("are a browser's only once it has a listing", () => {
        const { app: _, ...browser } = remote as RemoteLink;
        api.remote = browser;
        expect(screens()).toContain('class="splash"');
        expect(screens()).not.toContain("phone-tabs");
        initial.load = { error: "The Mac did not answer." };
        initial.link = DOWN;
        expect(screens()).toContain("The Mac did not answer.");
        expect(screens()).not.toContain("phone-tabs");
    });
});

describe("the page inside the phone app", () => {
    const drawn = (children: ReactNode = "the screens") =>
        renderToStaticMarkup(createElement(RemoteGate, null, children));
    const theScreens = createElement(PhoneScreens, { always: true });

    it("is empty before the app's first word", () => {
        inAppWith({ said: () => false, host: () => null });
        expect(drawn(theScreens)).toBe('<div class="screens-waiting"></div>');
    });

    it("has the screens in their places with that word, which can name no host", () => {
        expect(drawn(theScreens)).toBe(screens());
        expect(drawn(theScreens)).toContain("Connecting to Studio…</p>");
        inAppWith({ host: () => null });
        expect(drawn(theScreens)).toContain("Connecting…</p>");
        expect(drawn(theScreens)).toContain("phone-tabs");
    });

    it("draws its screens without the Mac, and never asks to be paired", () => {
        expect(drawn()).toBe("the screens");
        api.remote = { ...(remote as RemoteLink), paired: () => false };
        expect(drawn()).toBe("the screens");
    });

    it("waits for its Mac in a browser, and asks an unpaired one to pair", () => {
        const { app: _, ...browser } = remote as RemoteLink;
        api.remote = browser;
        expect(drawn()).toContain("Reaching Swarmed on the Mac…");
        vi.stubGlobal("window", { location: { hash: "" }, navigator: { userAgent: "" } });
        api.remote = { ...browser, paired: () => false };
        expect(drawn()).toContain("Pair this browser with your Mac");
        vi.unstubAllGlobals();
    });
});

describe("a newer version that waits for what is unsent", () => {
    // React keeps apart, by an empty comment, what it put a word into.
    const said = () =>
        renderToStaticMarkup(createElement(UpdatedNotice)).replaceAll("<!-- -->", "");

    beforeEach(() => {
        Object.assign(initial, UPDATED);
    });

    it("loads by itself in the app, where nobody knows of a page", () => {
        expect(said()).toContain(
            "<p>Swarmed was updated. The new version loads by itself once what you typed is sent or cleared. Reloading now loses it.</p>",
        );
        expect(said()).toContain(">Reload</button>");
    });

    it("is a page that loads again in a browser", () => {
        const { app: _, ...browser } = remote as RemoteLink;
        api.remote = browser;
        expect(said()).toContain(
            "<p>Swarmed was updated. This page loads again by itself once what you typed is sent or cleared. Reloading now loses it.</p>",
        );
        expect(said()).toContain(">Reload</button>");
    });
});

describe("the line about the link", () => {
    const line = (says: "away" | "back" = "away") => {
        initial.link = says === "away" ? DOWN : LINK_UP;
        const last = { up: false, kind: "connecting", since: 1000, trying: false } as const;
        return renderToStaticMarkup(createElement(LinkLine, { line: { says, last, screen: "a" } }));
    };
    const LEADS = ">Phone app</button>";

    it("leads to the app's own screen, from the start and in the same place", () => {
        expect(line()).toContain(LEADS);
        // It stays there, unseen, as the Mac answers again.
        expect(line("back")).toContain(LEADS);
        const none = createElement(LinkLine, { line: { says: "nothing", last: null, screen: "" } });
        expect(renderToStaticMarkup(none)).not.toContain("<button");
    });

    it("does not where the app is an older one, and never in a browser", () => {
        inAppWith({ offers: () => false });
        expect(line()).not.toContain(LEADS);
        const { app: _, ...browser } = remote as RemoteLink;
        api.remote = browser;
        expect(line()).not.toContain(LEADS);
        expect(line()).toContain("Try again");
    });

    it("keeps room for no answer while the link is only being made, and does not say it", () => {
        expect(line()).toContain('<p class="phone-link-away">Connecting to the Mac.</p>');
        expect(line()).toMatch(
            /<p class="phone-link-room" aria-hidden="true">No answer from the Mac since [^<]*<\/p>/,
        );
    });
});

/** The entry as it is pressed: tests have no page to press it on, so what it draws is asked. */
function PressedEntry() {
    const entry = OwnScreen();
    entry?.props.children.props.onClick();
    return entry;
}

describe("the entry at the end of the tasks", () => {
    const LEADS = /<button type="button" class="phone-row phone-quiet">Phone app<\/button>/;
    const tasks = () => renderToStaticMarkup(createElement(TaskList));

    beforeEach(() => {
        initial.load = "ready";
    });

    it("leads to the app's own screen while the Mac answers, under all that is listed", () => {
        initial.projects = sampleProjects();
        const [listed = "", after] = tasks().split(LEADS);
        expect(listed).toContain("storefront");
        expect(after).toBe("</div></div></main>");
    });

    it("is there before there is a repository", () => {
        const [listed, after] = tasks().split(LEADS);
        expect(listed).toContain("Add one on the Mac");
        expect(after).toBe("</div></div></main>");
    });

    it("is not where the app is an older one, and never in a browser", () => {
        inAppWith({ offers: () => false });
        expect(tasks()).not.toContain("Phone app");
        const { app: _, ...browser } = remote as RemoteLink;
        api.remote = browser;
        expect(tasks()).not.toContain("Phone app");
    });

    it("has the app show its own screen as it is pressed", () => {
        const showOwnScreen = vi.fn();
        inAppWith({ showOwnScreen });
        expect(renderToStaticMarkup(createElement(PressedEntry))).toMatch(LEADS);
        expect(showOwnScreen).toHaveBeenCalledOnce();
    });
});

describe("what the app does not bring", () => {
    const VIEW: AgentEvent = { type: "view", id: "v", title: "Chart", html: "<p>Hi</p>", data: 1 };
    const VIEW_SAID =
        "This view needs a newer version of the phone app. Until then it shows in Swarmed on the Mac.";
    const APP_SAID =
        "This app needs a newer version of the phone app. Until then it shows in Swarmed on the Mac.";
    const older = () => inAppWith({ offers: () => false });
    const box = () =>
        touched(createElement(MessageBox, { session: sampleSession(), asked: false }));

    it("is no way to add photos in an older one, and no other part of the box is gone", () => {
        expect(box()).toContain('aria-label="Add photos"');
        inAppWith({ offers: () => false });
        const without = box();
        expect(without).not.toContain("Add photos");
        expect(without).toContain('aria-label="Message"');
        expect(without).toContain("round-button-send");
    });

    it("is a view, which says so in its place", () => {
        const view = () => touched(createElement(HtmlView, { html: "<p>Hi</p>", title: "Chart" }));
        expect(view()).not.toContain(VIEW_SAID);
        older();
        expect(view()).toContain(`<p>${VIEW_SAID}</p>`);
        expect(view()).toContain("Chart");
        expect(view()).toContain("view-on-the-mac");
        expect(view()).not.toMatch(/<iframe|<button/);
    });

    it("is an app of an MCP server, which says so in its place", () => {
        const item = {
            kind: "app",
            toolUseId: "t",
            server: "weather",
            tool: "forecast",
            document: "<p>Hi</p>",
            csp: null,
            permissions: [],
            note: null,
            callable: [],
            input: null,
            result: null,
        } as unknown as Parameters<typeof McpAppView>[0]["item"];
        const app = () => touched(createElement(McpAppView, { item, sessionId: SESSION }));
        expect(app()).not.toContain(APP_SAID);
        older();
        expect(app()).toContain(`<p>${APP_SAID}</p>`);
        expect(app()).toContain("App from the weather server");
        expect(app()).not.toMatch(/<iframe|<button/);
    });

    it("is a full window: what is not on these screens is in Swarmed on the Mac", () => {
        const where = () => touched(createElement(Where));
        expect(where()).toBe("Swarmed on the Mac");
        const { app: _, ...browser } = remote as RemoteLink;
        api.remote = browser;
        expect(where()).toBe("the full window");
    });

    it("is not named on any screen, nor is a browser, a page, a pairing or a menu", () => {
        const names = /\bbrowser|\bpair(ed|ing)?\b|this page|full window|aria-label="Menu"/i;
        Object.assign(initial, { ...UPDATED, load: "ready" });
        // Its tasks have browsers of their own, whose marks are not about this page.
        initial.projects = sampleProjects().map((project) => ({
            ...project,
            tasks: project.tasks.map((task) => ({ ...task, browser: false })),
        }));
        const talk = { session: sampleSession(), onBack: () => undefined };
        initial.events = { [SESSION]: [{ type: "text", text: "Here it is." }, VIEW] };
        const all = [
            ...TABS.map(({ id }) => {
                initial.phoneTab = id;
                return screens();
            }),
            touched(createElement(Conversation, talk)),
        ];
        older();
        const without = touched(createElement(Conversation, talk));
        initial.load = "loading";
        for (const html of [...all, without, screens()]) {
            // What the Mac alone can do keeps its name, and is off here as anywhere else.
            expect(html.replace(">Open in browser</button>", "")).not.toMatch(names);
        }
        expect(all[0]).toContain("Swarmed was updated.");
        expect(all.at(-1)).toContain("Full screen</button>");
        expect(without).toContain(VIEW_SAID);
    });
});
