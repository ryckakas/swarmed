import { describe, expect, it } from "vitest";
import { closedByGoing, depthOf, type Layer, Layers, type PageHistory, settling } from "./back";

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

/** A browser's history: going to another entry takes until `arrive` is called. */
class FakeHistory implements PageHistory {
    entries: unknown[] = [null];
    at = 0;
    left = false;
    private going: number[] = [];
    private listener: () => void = () => undefined;

    constructor(entries: unknown[] = [null]) {
        this.entries = entries;
        this.at = entries.length - 1;
    }

    state() {
        return this.entries[this.at];
    }
    push(state: unknown) {
        this.entries = [...this.entries.slice(0, this.at + 1), state];
        this.at += 1;
    }
    go(by: number) {
        this.going.push(by);
    }
    onArrived(listener: () => void) {
        this.listener = listener;
    }
    /** Lets the page arrive where it was sent, and says whether it was on its way. */
    arrive(): boolean {
        const by = this.going.shift();
        if (by === undefined) {
            return false;
        }
        this.at += by;
        if (this.at < 0) {
            this.left = true;
        } else {
            this.listener();
        }
        return true;
    }
}

/** A page with its history, where what is due runs once the test says so. */
function page(entries?: unknown[]) {
    const history = new FakeHistory(entries);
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

describe("Back", () => {
    it("closes one layer at a time, the uppermost first, then leaves the page", () => {
        const { history, open, settle, closed, back } = page();
        open("conversation");
        settle();
        open("sheet");
        settle();
        expect(history.entries).toEqual([null, { depth: 1 }, { depth: 2 }]);
        back();
        expect(closed).toEqual(["sheet"]);
        back();
        expect(closed).toEqual(["sheet", "conversation"]);
        expect(history.left).toBe(false);
        back();
        expect(history.left).toBe(true);
    });

    it("takes one step to the list from a conversation that went straight on to others", () => {
        const { history, layers, settle, closed, back } = page();
        // The phone screens' one layer for a conversation, whichever session it shows by now.
        let shown = "first";
        layers.add({ place: layers.nextPlace(), close: () => closed.push(shown) });
        settle();
        for (const next of ["second", "third"]) {
            shown = next;
            settle();
        }
        expect(history.entries).toEqual([null, { depth: 1 }]);
        back();
        expect(closed).toEqual(["third"]);
    });

    it("closes what lies on top, though what holds it was added after it", () => {
        const { layers, open, settle, closed, back } = page();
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
        const { history, open, settle, closed, back } = page();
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
        const { history, open, settle, closed } = page();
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
        const { history, open, settle } = page();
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
        const { history, open, settle, closed, back } = page();
        open("conversation");
        open("dialog", { stays: true });
        settle();
        back();
        expect(history.at).toBe(2);
        back();
        expect(closed).toEqual(["dialog", "dialog"]);
    });

    it("closes each layer gone past, where the user goes several entries back", () => {
        const { history, open, settle, closed, go } = page();
        open("conversation");
        open("file");
        open("comment");
        settle();
        go(-2);
        expect(closed).toEqual(["comment", "file"]);
        expect(history.at).toBe(1);
    });

    it("closes a comment, then its file, then the conversation, and nothing under the one it closes", () => {
        const { history, open, settle, closed, back } = page();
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
        const { history, layers, open, settle, closed, back } = page();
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
        const { history, open, settle, closed, back, forward } = page();
        open("conversation");
        settle();
        back();
        forward();
        expect(history.at).toBe(0);
        expect(closed).toEqual(["conversation"]);
        // The next layer takes that entry's place.
        open("sheet");
        settle();
        expect(history.entries).toEqual([null, { depth: 1 }]);
    });

    it("waits for the page to arrive before it adds an entry", () => {
        const { history, open, settle, closed, back } = page();
        const close = open("sheet");
        settle();
        close();
        // The page is on its way back as the next opens.
        const { go } = history;
        history.go = (by) => {
            go.call(history, by);
            open("conversation");
        };
        settle();
        history.go = go;
        expect(history.entries).toEqual([null, { depth: 1 }]);
        expect(history.at).toBe(1);
        back();
        expect(closed).toEqual(["conversation"]);
    });

    it("keeps the entry a conversation had, in a page loaded again", () => {
        const { history, layers, open, settle } = page([null, { depth: 1 }]);
        open("conversation");
        layers.settleSoon();
        settle();
        expect(history.entries).toEqual([null, { depth: 1 }]);
        expect(history.at).toBe(1);
    });

    it("leaves the entries of layers that are not open in a page loaded again", () => {
        const { history, layers, settle } = page([null, { depth: 1 }, { depth: 2 }]);
        layers.settleSoon();
        settle();
        expect(history.at).toBe(0);
    });
});
