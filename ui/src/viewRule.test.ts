import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { PageFound, ViewAnswer, WindowFound } from "./api/types";
import { consentKey } from "./mcpApps";

// Which rule a page shows agents' views by, found out with a Mac and a check that are made up here.

/** The page's link to its Mac, as far as this reads it. */
interface Link {
    app?: {
        offers: (offer: string) => boolean;
        onViewFailed: (listener: (view: string) => void) => () => void;
    };
    offers: (command: string) => boolean;
    connect: () => Promise<void>;
    paired: () => boolean;
    standing: () => { up: boolean };
    onStanding: (listener: () => void) => () => void;
}

const { api } = vi.hoisted(() => ({
    api: {} as {
        remote?: Link;
        viewRule: (found: PageFound | WindowFound) => Promise<ViewAnswer>;
    },
}));
vi.mock("./api", () => ({ api }));

/** A frame as a page has one, with somebody inside. */
class Frame extends EventTarget {
    readonly contentWindow = {};
    readonly has: Record<string, string> = {};
    className = "";
    src = "";
    there = false;
    setAttribute(name: string, value: string) {
        this.has[name] = value;
    }
    remove() {
        this.there = false;
    }
}

const HELD = { swarmedViewListHeld: true };
const NOT_HELD = { swarmedViewListHeld: false };
const CHECK = "http://192.0.2.7:24288/0123456789abcdef0123456789abcdef";

let frames: Frame[] = [];
let page = new EventTarget();
let asked: (PageFound | WindowFound)[] = [];
let up = true;
let standing = new Set<() => void>();

/** What the core says: the check first, and then whatever that said, as `viewRule` in the core does. */
async function core(found: PageFound | WindowFound): Promise<ViewAnswer> {
    asked.push(found);
    if (typeof found === "object" && "preconnectOff" in found) {
        return { rule: found.peerConnectionsOff && found.preconnectOff ? "held" : "after_press" };
    }
    if (found === "nowhere") {
        return { rule: "not_shown" };
    }
    if (found === "somewhere") {
        return { check: CHECK };
    }
    const held = JSON.stringify(found.checked) === JSON.stringify(HELD);
    return { rule: held ? "held" : "after_press" };
}

/** What `source` says to the page. */
function says(source: object | null, data: unknown) {
    page.dispatchEvent(Object.assign(new Event("message"), { source, data }));
}

/** The frame the check is loaded in, once it is there. */
async function checking(): Promise<Frame> {
    await vi.waitFor(() => expect(frames.filter(({ there }) => there)).toHaveLength(1));
    return frames.at(-1) as Frame;
}

/** The same once the check has loaded. */
async function loadedCheck(): Promise<Frame> {
    const frame = await checking();
    frame.dispatchEvent(new Event("load"));
    return frame;
}

/** The link goes down, or is back. */
function linkIs(now: boolean) {
    up = now;
    for (const listener of standing) {
        listener();
    }
}

/** Draws what `read` gives. */
function Reads({ read }: { read: () => unknown }) {
    return String(read());
}

/** The module as a page that was just loaded has it, with how a link fails there. */
async function loaded() {
    vi.resetModules();
    const { learnViewRule, useViewRule, ...times } = await import("./viewRule");
    const { LinkError } = await import("./api/client");
    const rule = () => renderToStaticMarkup(createElement(Reads, { read: useViewRule }));
    return { learn: () => learnViewRule(), rule, LinkError, ...times };
}

beforeEach(() => {
    frames = [];
    asked = [];
    up = true;
    page = new EventTarget();
    standing = new Set();
    api.viewRule = core;
    api.remote = {
        offers: () => true,
        connect: async () => undefined,
        paired: () => true,
        standing: () => ({ up }),
        onStanding: (listener) => {
            standing.add(listener);
            return () => standing.delete(listener);
        },
    };
    vi.useFakeTimers();
    vi.stubGlobal("window", page);
    vi.stubGlobal("document", {
        createElement: () => {
            const frame = new Frame();
            frames.push(frame);
            return frame;
        },
        body: {
            append: (frame: Frame) => {
                frame.there = true;
            },
        },
    });
});
afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

describe("which rule a page elsewhere goes by", () => {
    it.each([
        [HELD, "held"],
        [NOT_HELD, "after_press"],
        ["anything", "after_press"],
    ])("is what the core makes of what the check said: %j", async (word, rule) => {
        const at = await loaded();
        expect(at.rule()).toBe("null");
        const learnt = at.learn();
        const frame = await checking();
        expect(frame.src).toBe(CHECK);
        expect(frame.has.sandbox).toBe("allow-scripts");
        expect(at.rule()).toBe("null");
        says(frame.contentWindow, word);
        await learnt;
        expect(at.rule()).toBe(rule);
        expect(asked).toEqual(["somewhere", { checked: word }]);
        expect(frame.there).toBe(false);
    });

    it("takes no word but that of the check's own frame", async () => {
        const at = await loaded();
        const learnt = at.learn();
        const frame = await checking();
        for (const other of [null, page, new Frame().contentWindow]) {
            says(other, HELD);
        }
        says(frame.contentWindow, NOT_HELD);
        await learnt;
        expect(asked).toEqual(["somewhere", { checked: NOT_HELD }]);
        expect(at.rule()).toBe("after_press");
    });

    it("takes only the first word", async () => {
        const at = await loaded();
        const learnt = at.learn();
        const frame = await checking();
        says(frame.contentWindow, NOT_HELD);
        says(frame.contentWindow, HELD);
        await learnt;
        says(frame.contentWindow, HELD);
        await at.learn();
        expect(asked).toEqual(["somewhere", { checked: NOT_HELD }]);
        expect(at.rule()).toBe("after_press");
    });

    it("is a press for each where the check says nothing in its time", async () => {
        const at = await loaded();
        const learnt = at.learn();
        const frame = await checking();
        // A slow link takes nothing of the time it has to speak.
        await vi.advanceTimersByTimeAsync(at.LOADED_WITHIN - 100);
        frame.dispatchEvent(new Event("load"));
        await vi.advanceTimersByTimeAsync(at.CHECK_WITHIN - 100);
        expect(at.rule()).toBe("null");
        await vi.advanceTimersByTimeAsync(100);
        await learnt;
        expect(asked).toEqual(["somewhere", { checked: null }]);
        expect(at.rule()).toBe("after_press");
        expect(frame.there).toBe(false);
        // A word that comes later changes nothing.
        says(frame.contentWindow, HELD);
        await at.learn();
        expect(at.rule()).toBe("after_press");
        expect(asked).toHaveLength(2);
    });

    it("is a press for each where the check does not load in its time", async () => {
        const at = await loaded();
        const learnt = at.learn();
        const frame = await checking();
        await vi.advanceTimersByTimeAsync(at.LOADED_WITHIN - 100);
        expect(at.rule()).toBe("null");
        await vi.advanceTimersByTimeAsync(100);
        await learnt;
        expect(asked).toEqual(["somewhere", { checked: null }]);
        expect(at.rule()).toBe("after_press");
        expect(frame.there).toBe(false);
    });

    it("is found out once, however often it is asked for", async () => {
        const at = await loaded();
        const both = [at.learn(), at.learn()];
        says((await checking()).contentWindow, HELD);
        await Promise.all(both);
        await at.learn();
        expect(frames).toHaveLength(1);
        expect(asked).toHaveLength(2);
    });

    it("is not shown where there is nowhere to load a view from, until there is", async () => {
        const link = api.remote as Link;
        api.remote = { ...link, offers: (command) => command !== "view_put" };
        const at = await loaded();
        await at.learn();
        expect(at.rule()).toBe("not_shown");
        expect(asked).toEqual(["nowhere"]);
        expect(frames).toEqual([]);
        api.remote = link;
        const learnt = at.learn();
        says((await checking()).contentWindow, HELD);
        await learnt;
        expect(at.rule()).toBe("held");
    });

    it("is not shown inside a phone app that does not bring views", async () => {
        const app = {
            offers: (offer: string) => offer !== "views",
            onViewFailed: () => () => undefined,
        };
        api.remote = { ...(api.remote as Link), app };
        const at = await loaded();
        await at.learn();
        expect(at.rule()).toBe("not_shown");
        expect(asked).toEqual(["nowhere"]);
    });

    it("is a press for each where the core cannot say", async () => {
        api.viewRule = () => Promise.reject(new Error("no such command: view_rule"));
        const at = await loaded();
        await at.learn();
        expect(at.rule()).toBe("after_press");
    });

    it("is found out by the next to ask where finding out broke off", async () => {
        const link = api.remote as Link;
        api.viewRule = () => Promise.reject(new Error("no such command: view_rule"));
        api.remote = {
            ...link,
            paired: () => {
                throw new Error("nothing is kept here");
            },
        };
        const at = await loaded();
        await expect(at.learn()).rejects.toThrow("nothing is kept here");
        expect(at.rule()).toBe("null");
        api.remote = link;
        api.viewRule = core;
        const learnt = at.learn();
        says((await checking()).contentWindow, HELD);
        await learnt;
        expect(at.rule()).toBe("held");
    });

    it("is a press for each where the core asks for a check once more", async () => {
        api.viewRule = async () => ({ check: CHECK });
        const at = await loaded();
        const learnt = at.learn();
        says((await checking()).contentWindow, HELD);
        await learnt;
        expect(at.rule()).toBe("after_press");
        expect(frames).toHaveLength(1);
    });
});

describe("which rule a page goes by whose check the phone app could not get", () => {
    let hears = new Set<(view: string) => void>();
    /** The app says that nothing came into the frame that was to load `view`. */
    const lost = (view = CHECK.slice(-32)) => {
        for (const listener of hears) {
            listener(view);
        }
    };

    beforeEach(() => {
        hears = new Set();
        const app = {
            offers: () => true,
            onViewFailed: (listener: (view: string) => void) => {
                hears.add(listener);
                return () => hears.delete(listener);
            },
        };
        api.remote = { ...(api.remote as Link), app };
    });

    it("is found out by another, as that says nothing of the browser", async () => {
        const at = await loaded();
        const learnt = at.learn();
        const first = await loadedCheck();
        lost("0b".repeat(16));
        expect(first.there).toBe(true);
        lost();
        expect(first.there).toBe(false);
        await vi.advanceTimersByTimeAsync(at.LOOK_AGAIN);
        says((await loadedCheck()).contentWindow, HELD);
        await learnt;
        expect(at.rule()).toBe("held");
        expect(asked).toEqual(["somewhere", "somewhere", { checked: HELD }]);
        expect(hears.size).toBe(0);
    });

    it("is a press for each where the second does not come either", async () => {
        const at = await loaded();
        const learnt = at.learn();
        await checking();
        lost();
        await vi.advanceTimersByTimeAsync(at.LOOK_AGAIN);
        await checking();
        lost();
        await learnt;
        expect(at.rule()).toBe("after_press");
        expect(asked).toEqual(["somewhere", "somewhere", { checked: null }]);
        expect(frames).toHaveLength(2);
    });

    it("waits for the link that it was lost with", async () => {
        const at = await loaded();
        const learnt = at.learn();
        await checking();
        linkIs(false);
        lost();
        await vi.advanceTimersByTimeAsync(10 * at.LOOK_AGAIN);
        expect(frames).toHaveLength(1);
        linkIs(true);
        says((await loadedCheck()).contentWindow, HELD);
        await learnt;
        expect(at.rule()).toBe("held");
    });
});

describe("which rule a page in the app's own window goes by", () => {
    /** A window in which each of the features is as given; `null` for a WebKit that cannot say. */
    function windowWith(peerConnections: boolean, preconnect: boolean | null) {
        delete api.remote;
        const supports = (what: string) => {
            if (preconnect === null) {
                throw new TypeError("no such list");
            }
            return what === "stylesheet" || (what === "preconnect" && preconnect);
        };
        vi.stubGlobal("document", { createElement: () => ({ relList: { supports } }) });
        vi.stubGlobal("RTCPeerConnection", peerConnections ? class {} : undefined);
    }

    it.each([
        [false, false, "held"],
        [true, false, "after_press"],
        [false, true, "after_press"],
        [true, true, "after_press"],
    ])("is what the core makes of a look at itself: %j, %j", async (peers, preconnect, rule) => {
        windowWith(peers, preconnect);
        const at = await loaded();
        await at.learn();
        expect(at.rule()).toBe(rule);
        // Told at once: no check is loaded.
        expect(asked).toEqual([{ peerConnectionsOff: !peers, preconnectOff: !preconnect }]);
        expect(frames).toEqual([]);
    });

    it("is a press for each where it cannot look", async () => {
        windowWith(false, null);
        const at = await loaded();
        await at.learn();
        expect(at.rule()).toBe("after_press");
        expect(asked).toEqual([]);
    });
});

describe("which rule a page goes by while its link is lost", () => {
    it("is asked for again once the link is back", async () => {
        const at = await loaded();
        api.viewRule = () => Promise.reject(new at.LinkError());
        linkIs(false);
        const learnt = at.learn();
        await vi.advanceTimersByTimeAsync(10 * at.LOOK_AGAIN);
        expect(at.rule()).toBe("null");
        expect(frames).toEqual([]);
        api.viewRule = core;
        linkIs(true);
        says((await checking()).contentWindow, HELD);
        await learnt;
        expect(at.rule()).toBe("held");
        expect(standing.size).toBe(0);
    });

    it("needs no second check for one that has spoken", async () => {
        const at = await loaded();
        const learnt = at.learn();
        const frame = await checking();
        api.viewRule = () => Promise.reject(new at.LinkError());
        linkIs(false);
        says(frame.contentWindow, HELD);
        await vi.advanceTimersByTimeAsync(at.LOOK_AGAIN);
        expect(at.rule()).toBe("null");
        api.viewRule = core;
        linkIs(true);
        await learnt;
        expect(at.rule()).toBe("held");
        expect(asked).toEqual(["somewhere", { checked: HELD }]);
        expect(frames).toHaveLength(1);
    });

    it("has a check that was silent meanwhile speak again", async () => {
        const at = await loaded();
        const learnt = at.learn();
        await loadedCheck();
        api.viewRule = () => Promise.reject(new at.LinkError());
        linkIs(false);
        await vi.advanceTimersByTimeAsync(at.CHECK_WITHIN + at.LOOK_AGAIN);
        expect(at.rule()).toBe("null");
        api.viewRule = core;
        linkIs(true);
        await vi.waitFor(() => expect(frames).toHaveLength(2));
        says((await checking()).contentWindow, HELD);
        await learnt;
        expect(at.rule()).toBe("held");
    });

    it("stays unknown with pairing lost, and is found out once that is won again", async () => {
        const link = api.remote as Link;
        const at = await loaded();
        api.viewRule = () => Promise.reject(new Error("This browser is not paired."));
        api.remote = { ...link, paired: () => false };
        await at.learn();
        expect(at.rule()).toBe("null");
        api.viewRule = core;
        api.remote = link;
        const learnt = at.learn();
        says((await checking()).contentWindow, HELD);
        await learnt;
        expect(at.rule()).toBe("held");
    });
});

describe("the key a press is remembered by", () => {
    it("is that of one view alone, and never an app's", async () => {
        const { viewKey } = await import("./viewRule");
        expect(viewKey("<p>a</p>")).toBe(viewKey("<p>a</p>"));
        expect(viewKey("<p>a</p>")).not.toBe(viewKey("<p>b</p>"));
        const app = consentKey("charts", ["https://a.example.com"]);
        for (const html of [app, "", '["charts",[]]']) {
            expect(viewKey(html)).not.toBe(app);
            expect(viewKey(html).startsWith("[")).toBe(false);
        }
        expect(app.startsWith("[")).toBe(true);
    });
});
