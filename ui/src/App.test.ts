import { readFileSync } from "node:fs";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { useStore } from "./store";

// Where the window's notices stand, which is `App`'s to say. What draws one, or needs a page, is
// stood in for by an empty box named after it. The problem, the splash and the failed load are
// `App`'s own.
const { box } = await vi.hoisted(async () => {
    const react = await import("react");
    return { box: (name: string) => () => react.createElement("div", { className: name }) };
});
vi.mock("./components/Sidebar", () => ({ Sidebar: box("sidebar") }));
vi.mock("./components/SessionPane", () => ({ SessionPane: box("sessions") }));
vi.mock("./components/TaskPanel", () => ({ TaskPanel: box("task-panel") }));
vi.mock("./components/BrowserPane", () => ({
    BrowserColumn: box("browser"),
    useBrowserAsked: () => undefined,
}));
vi.mock("./components/DevicePane", () => ({
    DeviceColumn: box("device"),
    useDeviceAsked: () => undefined,
}));
vi.mock("./components/LinkHeld", () => ({ LinkHeld: box("link-held") }));
vi.mock("./components/StylesheetNotice", () => ({
    StylesheetNotice: box("stylesheet-notice"),
    ChangedOnDisk: () => null,
    useChangedAgain: () => false,
}));
vi.mock("./components/UpdatedNotice", () => ({ UpdatedNotice: box("updated-notice") }));
vi.mock("./components/UsageNotice", () => ({ UsageNotice: box("usage-notice") }));

/** An element as it was drawn: its class, and the elements in it. */
interface Drawn {
    name: string;
    inside: Drawn[];
}

/** What `html` draws, in one element without a class. */
function read(html: string): Drawn {
    const root: Drawn = { name: "", inside: [] };
    const open = [root];
    for (const [tag, closes, attributes = ""] of html.matchAll(/<(\/?)[a-z][a-z0-9]*([^>]*)>/gi)) {
        if (closes) {
            open.pop();
            continue;
        }
        const element = { name: /class="([^"]*)"/.exec(attributes)?.[1] ?? "", inside: [] };
        open.at(-1)?.inside.push(element);
        if (!tag.endsWith("/>")) {
            open.push(element);
        }
    }
    return root;
}

/** The classes of what stands directly in the one element with the class `name`, in order. */
function standingIn(drawn: Drawn, name: string): string[] {
    const found: Drawn[] = [];
    const look = (element: Drawn) => {
        if (element.name === name) {
            found.push(element);
        }
        element.inside.forEach(look);
    };
    look(drawn);
    expect(found).toHaveLength(1);
    return found.flatMap((element) => element.inside.map((inside) => inside.name));
}

/** The window with a problem showing, its projects as `load` says. */
function drawn(load: ReturnType<typeof useStore.getState>["load"]): Drawn {
    const initial = useStore.getInitialState();
    const before = { load: initial.load, problem: initial.problem };
    vi.stubGlobal("window", { innerWidth: 1440 });
    Object.assign(initial, { load, problem: "It went wrong" });
    try {
        return read(renderToStaticMarkup(createElement(App)));
    } finally {
        Object.assign(initial, before);
    }
}

afterEach(() => vi.unstubAllGlobals());

/** What the conversation's column starts with: what the window is dragged by, and what it says. */
const TOP = ["drag-strip", "window-notices", "link-held"];
const SAID = ["problem", "stylesheet-notice", "updated-notice"];

describe("the window's notices", () => {
    it("stand in the conversation's column, with the browser and the device beside it", () => {
        const window = drawn("ready");
        expect(standingIn(window, "main")).toEqual(["main-body"]);
        expect(standingIn(window, "main-body")).toEqual(["main-column", "browser", "device"]);
        expect(standingIn(window, "main-column")).toEqual([...TOP, "sessions"]);
        expect(standingIn(window, "window-notices")).toEqual([...SAID, "usage-notice"]);
    });

    it("stand in the same place while the projects are read, and once that failed", () => {
        for (const [load, shown] of [
            ["loading", "splash"],
            [{ error: "no such file" }, "notice"],
        ] as const) {
            const window = drawn(load);
            expect(standingIn(window, "main-body")).toEqual(["main-column"]);
            expect(standingIn(window, "main-column")).toEqual([...TOP, shown]);
            expect(standingIn(window, "window-notices")).toEqual(SAID);
        }
    });
});

describe("the panes beside the conversation", () => {
    it("reach up over nothing: no margin is made of the title bar's height", () => {
        // From the disk, as Vitest has every stylesheet that is imported empty.
        const css = readFileSync(new URL("./styles/app.css", import.meta.url), "utf8");
        expect(css).toContain("\n.browser-pane {");
        expect(css).toContain("\n.device-pane {");
        expect(css.match(/margin[a-z-]*:[^;}]*--titlebar-height[^;}]*/g)).toBeNull();
    });
});
