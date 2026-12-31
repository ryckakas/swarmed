import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
    type ByKey,
    closedByGoing,
    depthOf,
    historyInApp,
    historyOf,
    keysUnder,
    type Layer,
    Layers,
    type PageHistory,
    settling,
} from "./back";

describe("settling", () => {
    it("does nothing where the history has an entry for each layer", () => {
        expect(settling(0, 0)).toBeNull();
        expect(settling(2, 2)).toBeNull();
    });

    it("adds an entry for each layer without one, one after the other", () => {
        expect(settling(0, 1)).toEqual({ does: "add", depths: [1] });
        expect(settling(1, 3)).toEqual({ does: "add", depths: [2, 3] });
    });

    it("leaves the entries nothing is behind in one step", () => {
        expect(settling(1, 0)).toEqual({ does: "leave", by: 1 });
        expect(settling(3, 1)).toEqual({ does: "leave", by: 2 });
    });
});

describe("closedByGoing", () => {
    const at = (place: number): Layer => ({ place, close: () => undefined });
    const places = (layers: Layer[]) => layers.map((layer) => layer.place);

    it("is the uppermost layer for one entry back, whichever was added last", () => {
        expect(places(closedByGoing([at(2), at(1)], 1))).toEqual([2]);
    });

    it("is every layer over the entry gone to, the uppermost first", () => {
        expect(places(closedByGoing([at(1), at(3), at(2)], 1))).toEqual([3, 2]);
        expect(places(closedByGoing([at(1), at(2)], 0))).toEqual([2, 1]);
    });

    it("is none for an entry as deep as the layers, or deeper", () => {
        expect(closedByGoing([at(1)], 1)).toEqual([]);
        expect(closedByGoing([], 1)).toEqual([]);
        expect(closedByGoing([at(1)], 4)).toEqual([]);
    });
});

describe("depthOf", () => {
    it("reads what the page wrote, and takes anything else for no depth", () => {
        expect(depthOf({ depth: 2 })).toBe(2);
        for (const other of [null, undefined, "2", 2, {}, { depth: "2" }, { depth: -1 }]) {
            expect(depthOf(other)).toBe(0);
        }
    });
});

describe("keysUnder", () => {
    it("reads the key of each entry under it", () => {
        expect(keysUnder({ depth: 2, keys: ["list", "conversation"] })).toEqual([
            "list",
            "conversation",
        ]);
        expect(keysUnder(null)).toEqual([]);
    });

    it("knows none in an entry of an older page, nor in what is no key", () => {
        expect(keysUnder({ depth: 2 })).toEqual([null, null]);
        expect(keysUnder({ depth: 2, keys: "list" })).toEqual([null, null]);
        expect(keysUnder({ depth: 3, keys: [null, 4] })).toEqual([null, null, null]);
    });
});

/** A place in the browser's list. A frame's entry is the page's own one under it once more. */
interface Place {
    key: string;
    state: unknown;
}

/** A browser's history: going to another entry takes until `arrive` is called. */
class FakeHistory implements PageHistory {
    entries: Place[];
    at: number;
    left = false;
    /** What the browser says to the next way by key instead of going it. */
    refuses: "unknown" | "crossed" | null = null;
    /** Called once, as the page is next sent somewhere. */
    asSent: () => void = () => undefined;
    byKey?: ByKey;
    private made = 0;
    private ways: (() => void)[] = [];
    private listener: () => void = () => undefined;

    constructor(states: unknown[] = [null], { keyed = true } = {}) {
        this.entries = states.map((state) => this.place(state));
        this.at = states.length - 1;
        if (keyed) {
            this.byKey = {
                current: () => this.here().key,
                goTo: (key, refused) => this.send(() => this.goTo(key, refused)),
            };
        }
    }

    state() {
        return this.here().state;
    }
    push(state: unknown) {
        this.add(this.place(state));
    }
    go(by: number) {
        this.send(() => this.arriveAt(this.at + by));
    }
    onArrived(listener: () => void) {
        this.listener = listener;
    }
    /** A frame goes to another place in itself: the page is told nothing. */
    moveInFrame() {
        this.add(this.here());
    }
    /** How deep each entry is, a frame's as deep as the page's own under it. */
    depths(): number[] {
        return this.entries.map(({ state }) => depthOf(state));
    }
    /** Goes the next way the page was sent, and says whether there was one. */
    arrive(): boolean {
        const way = this.ways.shift();
        way?.();
        return way !== undefined;
    }

    private here(): Place {
        const place = this.entries[this.at];
        if (place === undefined) {
            throw new Error("the page was left");
        }
        return place;
    }
    private place(state: unknown): Place {
        this.made += 1;
        return { key: `key ${this.made}`, state };
    }
    private add(place: Place) {
        this.entries = [...this.entries.slice(0, this.at + 1), place];
        this.at += 1;
    }
    private send(way: () => void) {
        this.ways.push(way);
        const { asSent } = this;
        this.asSent = () => undefined;
        asSent();
    }
    private arriveAt(at: number) {
        const from = this.here();
        this.at = at;
        if (at < 0) {
            this.left = true;
        } else if (this.here() !== from) {
            this.listener();
        }
    }
    /** To the nearest entry with `key`, looked for further back first, as Chrome does. */
    private goTo(key: string, refused: (crossed: boolean) => void) {
        const { refuses } = this;
        this.refuses = null;
        const back = this.entries.slice(0, this.at).findLastIndex((one) => one.key === key);
        const to = back < 0 ? this.entries.findIndex((one) => one.key === key) : back;
        if (refuses !== null || to < 0) {
            refused(refuses === "crossed");
        } else {
            this.arriveAt(to);
        }
    }
}

/** A page with its history, where what is due runs once the test says so. */
function page(history = new FakeHistory()) {
    let due: (() => void)[] = [];
    const layers = new Layers(history, (step) => due.push(step));
    /** Runs what is due and lets the page arrive, until neither is left. */
    const settle = () => {
        do {
            const steps = due;
            due = [];
            for (const step of steps) {
                step();
            }
        } while (due.length > 0 || history.arrive());
    };
    const closed: string[] = [];
    /** Opens a layer called `name`, over the others unless given a place; `stays` refuses Back. */
    const open = (name: string, { place = layers.nextPlace(), stays = false } = {}) => {
        const close = layers.add({
            place,
            close: () => {
                closed.push(name);
                if (!stays) {
                    close();
                }
            },
        });
        return close;
    };
    const go = (by: number) => {
        history.go(by);
        settle();
    };
    return { history, layers, open, settle, closed, back: () => go(-1), forward: () => go(1), go };
}

/** A browser that goes to an entry by its key, and one that can only count. */
const BROWSERS = [
    { goes: "by key", keyed: true },
    { goes: "by the count", keyed: false },
];

describe.each(BROWSERS)("Back, where the page goes $goes", ({ keyed }) => {
    const fresh = (states?: unknown[]) => page(new FakeHistory(states, { keyed }));

    it("closes one layer at a time, the uppermost first, then leaves the page", () => {
        const { history, open, settle, closed, back } = fresh();
        open("conversation");
        settle();
        open("sheet");
        settle();
        expect(history.depths()).toEqual([0, 1, 2]);
        back();
        expect(closed).toEqual(["sheet"]);
        back();
        expect(closed).toEqual(["sheet", "conversation"]);
        expect(history.left).toBe(false);
        back();
        expect(history.left).toBe(true);
    });

    it("takes one step to the list from a conversation that went straight on to others", () => {
        const { history, layers, settle, closed, back } = fresh();
        // The phone screens' one layer for a conversation, whichever session it shows by now.
        let shown = "first";
        layers.add({ place: layers.nextPlace(), close: () => closed.push(shown) });
        settle();
        for (const next of ["second", "third"]) {
            shown = next;
            settle();
        }
        expect(history.depths()).toEqual([0, 1]);
        back();
        expect(closed).toEqual(["third"]);
    });

    it("closes what lies on top, though what holds it was added after it", () => {
        const { layers, open, settle, closed, back } = fresh();
        // Drawn at once: the conversation takes its place first, its sheet's effect runs first.
        const conversation = layers.nextPlace();
        const sheet = layers.nextPlace();
        open("sheet", { place: sheet });
        open("conversation", { place: conversation });
        settle();
        back();
        expect(closed).toEqual(["sheet"]);
    });

    it("takes the entry back of a layer closed by a button, and closes nothing for it", () => {
        const { history, open, settle, closed, back } = fresh();
        open("conversation");
        const close = open("sheet");
        settle();
        close();
        settle();
        expect(history.at).toBe(1);
        expect(closed).toEqual([]);
        back();
        expect(closed).toEqual(["conversation"]);
    });

    it("leaves two entries at once for two layers closed at once", () => {
        const { history, open, settle, closed } = fresh();
        const one = open("conversation");
        const other = open("sheet");
        settle();
        one();
        other();
        settle();
        expect(history.at).toBe(0);
        expect(closed).toEqual([]);
    });

    it("moves nothing where one layer takes another's place", () => {
        const { history, open, settle } = fresh();
        const close = open("sheet");
        settle();
        const { entries } = history;
        close();
        open("dialog");
        settle();
        expect(history.entries).toBe(entries);
        expect(history.at).toBe(1);
    });

    it("gives a layer that stays its entry again, and asks it again the next time", () => {
        const { history, open, settle, closed, back } = fresh();
        open("conversation");
        open("dialog", { stays: true });
        settle();
        back();
        expect(history.at).toBe(2);
        back();
        expect(closed).toEqual(["dialog", "dialog"]);
    });

    it("closes each layer gone past, where the user goes several entries back", () => {
        const { history, open, settle, closed, go } = fresh();
        open("conversation");
        open("file");
        open("comment");
        settle();
        go(-2);
        expect(closed).toEqual(["comment", "file"]);
        expect(history.at).toBe(1);
    });

    it("closes a comment, then its file, then the conversation, and nothing under the one it closes", () => {
        const { history, open, settle, closed, back } = fresh();
        for (const name of ["conversation", "file", "comment"]) {
            open(name);
            settle();
        }
        for (const left of [
            ["comment"],
            ["comment", "file"],
            ["comment", "file", "conversation"],
        ]) {
            back();
            expect(closed).toEqual(left);
            expect(history.at).toBe(3 - left.length);
        }
        expect(history.left).toBe(false);
    });

    it("does so too where all three are there from the start, as after the full window", () => {
        const { history, layers, open, settle, closed, back } = fresh();
        // Each takes its place as it is drawn, and joins only once those in it did.
        const places = ["conversation", "file", "comment"].map((name) => ({
            name,
            place: layers.nextPlace(),
        }));
        for (const { name, place } of places.reverse()) {
            open(name, { place });
        }
        settle();
        expect(history.at).toBe(3);
        for (const left of [
            ["comment"],
            ["comment", "file"],
            ["comment", "file", "conversation"],
        ]) {
            back();
            expect(closed).toEqual(left);
        }
    });

    it("goes back from an entry Forward leads to, with nothing behind it any more", () => {
        const { history, open, settle, closed, back, forward } = fresh();
        open("conversation");
        settle();
        back();
        forward();
        expect(history.at).toBe(0);
        expect(closed).toEqual(["conversation"]);
        // The next layer takes that entry's place.
        open("sheet");
        settle();
        expect(history.depths()).toEqual([0, 1]);
    });

    it("waits for the page to arrive before it adds an entry", () => {
        const { history, open, settle, closed, back } = fresh();
        const close = open("sheet");
        settle();
        close();
        // The page is on its way back as the next opens.
        history.asSent = () => open("conversation");
        settle();
        expect(history.depths()).toEqual([0, 1]);
        expect(history.at).toBe(1);
        back();
        expect(closed).toEqual(["conversation"]);
    });

    it("keeps the entry a conversation had, in a page loaded again", () => {
        const { history, layers, open, settle } = fresh([null, { depth: 1 }]);
        open("conversation");
        layers.settleSoon();
        settle();
        expect(history.depths()).toEqual([0, 1]);
        expect(history.at).toBe(1);
    });

    it("leaves the entries of layers that are not open in a page loaded again", () => {
        const { history, layers, settle } = fresh([null, { depth: 1 }, { depth: 2 }]);
        layers.settleSoon();
        settle();
        expect(history.at).toBe(0);
    });
});

describe("Back over the entries of a frame", () => {
    /** A conversation with an agent's view over the full screen, and how to close each. */
    function withView(history?: FakeHistory) {
        const on = page(history);
        const closeConversation = on.open("conversation");
        on.settle();
        const closeView = on.open("view");
        on.settle();
        return { ...on, closeConversation, closeView };
    }

    it.each([1, 2])(
        "closes the conversation at once, however often its view moved in itself: %i",
        (moves) => {
            const { history, closeView, settle, closed, back } = withView();
            for (let moved = 0; moved < moves; moved += 1) {
                history.moveInFrame();
            }
            closeView();
            settle();
            expect(depthOf(history.state())).toBe(1);
            expect(closed).toEqual([]);
            back();
            expect(closed).toEqual(["conversation"]);
            expect(history.left).toBe(false);
        },
    );

    it("goes back in the view first, then closes it, then the conversation", () => {
        const { history, closed, back } = withView();
        history.moveInFrame();
        back();
        expect(closed).toEqual([]);
        back();
        expect(closed).toEqual(["view"]);
        back();
        expect(closed).toEqual(["view", "conversation"]);
        expect(history.left).toBe(false);
    });

    it("is back at the list as a conversation closes over what its view added", () => {
        const { history, closeView, closeConversation, open, settle, closed, back } = withView();
        closeView();
        settle();
        // The view moves where it stands in the conversation, no longer over the full screen.
        history.moveInFrame();
        history.moveInFrame();
        closeConversation();
        settle();
        expect(history.at).toBe(0);
        open("another");
        settle();
        expect(history.depths()).toEqual([0, 1]);
        back();
        expect(closed).toEqual(["another"]);
        expect(history.left).toBe(false);
    });

    it("takes one step where the view and its conversation close at once", () => {
        const { history, closeView, closeConversation, settle, closed } = withView();
        history.moveInFrame();
        closeView();
        closeConversation();
        settle();
        expect(history.at).toBe(0);
        expect(closed).toEqual([]);
    });

    it("finds its own entries again in a page loaded again", () => {
        const { history } = withView();
        history.moveInFrame();
        const { layers, open, settle, closed, back } = page(history);
        open("conversation");
        layers.settleSoon();
        settle();
        expect(history.at).toBe(1);
        back();
        expect(closed).toEqual(["conversation"]);
        expect(history.left).toBe(false);
    });

    it("goes by the count from what an older page wrote, and by key from its own on it", () => {
        const history = new FakeHistory([null, { depth: 1 }]);
        const { open, settle, closed, back } = page(history);
        const closeConversation = open("conversation");
        const closeView = open("view");
        settle();
        history.moveInFrame();
        closeView();
        settle();
        expect(history.at).toBe(1);
        closeConversation();
        settle();
        expect(history.at).toBe(0);
        open("another");
        settle();
        back();
        expect(closed).toEqual(["another"]);
        expect(history.left).toBe(false);
    });

    it("costs one more Back without keys, and never leaves the page for it", () => {
        const { history, closeView, settle, closed, back } = withView(
            new FakeHistory([null], { keyed: false }),
        );
        history.moveInFrame();
        closeView();
        settle();
        back();
        expect(closed).toEqual([]);
        back();
        expect(closed).toEqual(["conversation"]);
        expect(history.left).toBe(false);
    });
});

describe("a way by key that the browser refuses", () => {
    /** A conversation with a sheet closed by a button, as the browser `refuses` the way back. */
    function refused(refuses: "unknown" | "crossed") {
        const on = page();
        on.open("conversation");
        const close = on.open("sheet");
        on.settle();
        on.history.refuses = refuses;
        close();
        on.settle();
        return on;
    }

    it("is gone by the count", () => {
        const { history, closed, back } = refused("unknown");
        expect(history.at).toBe(1);
        expect(closed).toEqual([]);
        back();
        expect(closed).toEqual(["conversation"]);
        expect(history.left).toBe(false);
    });

    it("is let go of where the user's own Back took its place", () => {
        const { history, closed, back } = refused("crossed");
        // It does not go on by the count from where that one ends.
        expect(history.at).toBe(2);
        back();
        expect(history.at).toBe(1);
        expect(closed).toEqual([]);
        back();
        expect(closed).toEqual(["conversation"]);
        expect(history.left).toBe(false);
    });

    it("is not waited for then: what opens next is closed by the next Back", () => {
        const { history, open, settle, closed, back } = refused("crossed");
        open("file");
        settle();
        back();
        expect(closed).toEqual(["file"]);
        back();
        expect(closed).toEqual(["file", "conversation"]);
        expect(history.left).toBe(false);
    });

    it("changes nothing once the page arrived all the same", () => {
        const { history, open, settle, closed, back } = page();
        let late: (crossed: boolean) => void = () => undefined;
        const { byKey } = history;
        history.byKey = {
            current: () => byKey?.current() ?? null,
            goTo: (key, refused) => {
                late = refused;
                byKey?.goTo(key, refused);
            },
        };
        open("conversation");
        const close = open("sheet");
        settle();
        close();
        settle();
        late(false);
        settle();
        expect(history.at).toBe(1);
        back();
        expect(closed).toEqual(["conversation"]);
        expect(history.left).toBe(false);
    });
});

describe("historyOf", () => {
    /** A window whose Navigation API answers a way by key with `answer`. */
    function windowWith(answer: () => Promise<unknown>) {
        const navigation = {
            currentEntry: { key: "here" },
            traverseTo: vi.fn(() => ({ committed: answer(), finished: answer() })),
        };
        return { navigation, page: { navigation } as unknown as Window };
    }

    it("has no way by key in a browser without the Navigation API", () => {
        expect(historyOf({} as Window).byKey).toBeUndefined();
    });

    it("knows the entry it is on by its key, and none while there is none", () => {
        const { navigation, page } = windowWith(() => Promise.resolve());
        expect(historyOf(page).byKey?.current()).toBe("here");
        navigation.currentEntry.key = "";
        expect(historyOf(page).byKey?.current()).toBeNull();
    });

    it("says nothing of a way that is gone", async () => {
        const { navigation, page } = windowWith(() => Promise.resolve());
        const refused = vi.fn();
        historyOf(page).byKey?.goTo("list", refused);
        await new Promise((done) => setTimeout(done));
        expect(navigation.traverseTo).toHaveBeenCalledWith("list");
        expect(refused).not.toHaveBeenCalled();
    });

    // One left unheard would fail the run.
    it.each([
        ["InvalidStateError", false],
        ["AbortError", true],
    ])("hears both promises of a way refused with %s, and says so once", async (name, crossed) => {
        const { page } = windowWith(() => Promise.reject(new DOMException("no", name)));
        const refused = vi.fn();
        historyOf(page).byKey?.goTo("list", refused);
        await new Promise((done) => setTimeout(done));
        expect(refused.mock.calls).toEqual([[crossed]]);
    });
});

describe("historyInApp", () => {
    const settled = () => new Promise((done) => setTimeout(done));

    /** A page inside the phone app, which hears `told`, none as the page begins, and presses Back. */
    function inApp(drawn = Promise.resolve()) {
        const told: number[] = [];
        let press: () => void = () => undefined;
        const history = historyInApp(
            {
                layers: (open) => told.push(open),
                onBack: (listener) => {
                    press = listener;
                },
            },
            drawn,
        );
        // As in the page: what is due runs as a microtask.
        const layers = new Layers(history);
        const closed: string[] = [];
        const open = (name: string, { stays = false, over = false } = {}) => {
            const close = layers.add({
                place: layers.nextPlace(),
                over,
                close: () => {
                    closed.push(name);
                    if (!stays) {
                        close();
                    }
                },
            });
            return close;
        };
        const back = async () => {
            press();
            await settled();
        };
        return { told, layers, open, closed, back, press: () => press() };
    }

    beforeEach(() => {
        // The browser's own history: whatever asks for anything of it fails.
        const untouched = (name: string) =>
            new Proxy(
                {},
                {
                    get: (_, asked) => {
                        throw new Error(`${name}.${String(asked)} was touched`);
                    },
                },
            );
        const page = {
            history: untouched("history"),
            navigation: untouched("navigation"),
            addEventListener: (event: string) => {
                throw new Error(`${event} was listened to`);
            },
        };
        vi.stubGlobal("window", page);
        vi.stubGlobal("history", page.history);
        vi.stubGlobal("navigation", page.navigation);
    });
    afterEach(() => vi.unstubAllGlobals());

    it("closes layer by layer, and tells the app each time how many are left", async () => {
        const { told, open, closed, back } = inApp();
        for (const name of ["conversation", "file", "comment"]) {
            open(name);
            await settled();
        }
        expect(told).toEqual([0, 1, 2, 3]);
        await back();
        expect(closed).toEqual(["comment"]);
        await back();
        expect(closed).toEqual(["comment", "file"]);
        await back();
        expect(closed).toEqual(["comment", "file", "conversation"]);
        expect(told).toEqual([0, 1, 2, 3, 2, 1, 0]);
    });

    it("tells the app once of what opens or closes at once", async () => {
        const { told, open } = inApp();
        const closes = [open("conversation"), open("sheet")];
        await settled();
        expect(told).toEqual([0, 2]);
        for (const close of closes) {
            close();
        }
        await settled();
        expect(told).toEqual([0, 2, 0]);
    });

    it("tells the app of a layer closed by a button, and closes nothing for it", async () => {
        const { told, open, closed, back } = inApp();
        open("conversation");
        const close = open("sheet");
        await settled();
        close();
        await settled();
        expect(told).toEqual([0, 2, 1]);
        expect(closed).toEqual([]);
        await back();
        expect(closed).toEqual(["conversation"]);
    });

    it("gives a layer that stays its entry again, says so, and never that none is open", async () => {
        const { told, open, closed, back } = inApp();
        open("dialog", { stays: true });
        await settled();
        await back();
        expect(told).toEqual([0, 1, 1]);
        await back();
        expect(closed).toEqual(["dialog", "dialog"]);
        expect(told).toEqual([0, 1, 1, 1]);
    });

    it("closes every sheet and dialog at once, and none of a conversation's own layers", async () => {
        const { told, layers, open, closed, back } = inApp();
        open("conversation");
        open("file");
        open("sheet", { over: true });
        open("dialog", { over: true });
        await settled();
        expect(layers.everOver).toBe(2);
        layers.uncover();
        await settled();
        expect(closed).toEqual(["dialog", "sheet"]);
        expect(told).toEqual([0, 4, 2]);
        await back();
        expect(closed).toEqual(["dialog", "sheet", "file"]);
        // It counts those that were, not those that are.
        expect(layers.everOver).toBe(2);
    });

    it("leaves a dialog that stays, as one does that works", async () => {
        const { told, layers, open, closed } = inApp();
        open("sheet", { over: true });
        open("dialog", { over: true, stays: true });
        await settled();
        layers.uncover();
        await settled();
        expect(closed).toEqual(["dialog", "sheet"]);
        expect(told).toEqual([0, 2, 1]);
    });

    it("begins with none, for an app that still counts those of the page before", async () => {
        const { told, layers } = inApp();
        layers.settleSoon();
        await settled();
        expect(told).toEqual([0]);
    });

    it("tells the app nothing before the page is drawn, and then what is open by now", async () => {
        let isDrawn: () => void = () => undefined;
        const { told, open } = inApp(
            new Promise((done) => {
                isDrawn = done;
            }),
        );
        const close = open("conversation");
        open("sheet");
        await settled();
        close();
        await settled();
        expect(told).toEqual([]);
        isDrawn();
        await settled();
        expect(told).toEqual([1]);
        open("dialog");
        await settled();
        expect(told).toEqual([1, 2]);
    });

    it("closes nothing for a Back that comes with nothing open any more, and says so", async () => {
        const { told, open, closed, back } = inApp();
        const close = open("sheet");
        await settled();
        close();
        await settled();
        await back();
        expect(closed).toEqual([]);
        expect(told).toEqual([0, 1, 0, 0]);
        open("another");
        await settled();
        await back();
        expect(closed).toEqual(["another"]);
    });

    it("closes two layers for two Backs pressed before anything settled", async () => {
        const { told, open, closed, press } = inApp();
        open("conversation");
        open("sheet");
        await settled();
        press();
        press();
        await settled();
        expect(closed).toEqual(["sheet", "conversation"]);
        expect(told).toEqual([0, 2, 0]);
    });
});
