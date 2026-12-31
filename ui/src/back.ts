import { createContext, useContext, useLayoutEffect, useRef, useState } from "react";

// Back on the phone screens (`phone/`): it closes one thing at a time, the last one opened, and
// leaves the page only once nothing is open. Everything Back closes is a layer in one list, whatever
// draws it: a dialog, a sheet, the open conversation. Whatever is added later (a file of a task's
// changes, a view that fills the screen, what a search found) joins by calling `useClosedByBack`
// alone, and nothing here changes for it. Which tab shows is no layer: Back never walks through tabs.
//
// The browser gives a page no say in its Back button, nor in a phone's own gesture, but for its
// history. So the page keeps as many entries in it as it has layers open. An entry holds its depth,
// how many layers were open there, and the browser's keys of the page's entries under it, and never
// what the layers are: that is in memory alone. After anything opens or closes, however it did, the
// two are brought to the same number (`settling`), in one step for all that changed at once. A layer
// closed by a button takes its entry back this way, one that Back asked to close and that stays, as
// a dialog may while it works, gets its entry again, and an entry reached by Forward, with nothing
// behind it any more, is left again.
//
// The list of entries is not the page's alone. A frame in it, as an agent's view or an app is, adds
// one each time it goes to another place in itself, by its own script or by a link, on top of the
// page's own, and the page is not told as the browser goes over it. Back goes back in the frame
// first then, as in any page. But so many entries back, counted by layers, is not far enough with a
// frame's among them: the page would wait for an arrival that never comes, and take the user's next
// Back for that. So it goes back to an entry of its own by that one's key (`ByKey`). The keys are in
// the entries since a page that is loaded again finds them there; what an older page wrote has none.
// Without a key, or in a browser that knows none, it goes by the count, which is right unless a
// frame added something.
//
// Chrome's Back button passes over all entries of a page that added one with nobody having touched
// it since it was loaded, or since the last Back. The next touch heals that, for all of them at
// once. A finger touches the page as it is lifted, and not at all where the browser took it for
// scrolling. Three things follow, and nothing may be built on their being otherwise.
//
// A conversation open again after the page loaded itself keeps the entry it had, as the history
// outlives the page; opened without a touch where there was none, Back can leave the page instead
// of closing it, until the page is touched. A layer that stayed open when Back asked is asked only
// once: pressed again before any touch, Back can go past it. A layer therefore stays only while it
// must, and never to ask whether the user is sure. And the sheet of a long press adds its entry
// while the finger is still down, whose lift heals it: only one that scrolls on from there, with no
// touch after it, leaves a sheet that Back goes past.
//
// Nor has the page a say in a Back pressed in the few milliseconds in which it is on its way back
// by itself, after a tap on a conversation's arrow: that is a second step, and leaves the page.
//
// In the phone app nothing of this holds. The app has the phone's Back in its own hands, and only has
// to know whether the page has something to close. So the page keeps its entries in memory there
// (`historyInApp`) and says how many layers are open. It never touches the browser's history there: an
// entry in that would take a Back for itself. The first time it says so, the app shows the page, which
// is therefore not before its screens are drawn.

/** Something open that Back closes. */
export interface Layer {
    /** Where it stands among the others: one with a higher place lies over one with a lower. */
    place: number;
    /**
     * Whether it lies over the screens as a whole, as a sheet and a dialog do. Any other belongs to a
     * conversation, which the store keeps as it was left.
     */
    over?: boolean;
    /** Asks it to close. It may stay. */
    close(): void;
}

/** What the page does next to its history. */
export type Settling =
    /** Adds entries, `depths` deep, one after the other. */
    | { does: "add"; depths: number[] }
    /** Goes back by so many entries. */
    | { does: "leave"; by: number };

/**
 * What brings the history, standing `depth` deep, to as many entries as there are layers `open`;
 * `null` when it stands there already.
 */
export function settling(depth: number, open: number): Settling | null {
    if (depth > open) {
        return { does: "leave", by: depth - open };
    }
    if (depth < open) {
        const depths = Array.from({ length: open - depth }, (_, step) => depth + step + 1);
        return { does: "add", depths };
    }
    return null;
}

/**
 * The layers the user asks to close by going to an entry `depth` deep, the uppermost first: one,
 * for Back pressed once. None for an entry as deep as the layers are, or deeper, as Forward's is.
 */
export function closedByGoing(layers: readonly Layer[], depth: number): Layer[] {
    const fromTop = [...layers].sort((one, other) => other.place - one.place);
    return fromTop.slice(0, Math.max(layers.length - depth, 0));
}

/** What an entry of the history holds. */
interface Entry {
    depth: number;
    /** The keys of the page's own entries under it, by their depth; `null` for one not known. */
    keys: (string | null)[];
}

/** How deep the entry holding `state` is; 0 for one the page did not write. */
export function depthOf(state: unknown): number {
    const depth = (state as Partial<Entry> | null)?.depth;
    return Number.isSafeInteger(depth) && Number(depth) > 0 ? Number(depth) : 0;
}

/**
 * The keys of the page's own entries under the one holding `state`, by their depth: `null` for one
 * that is not known, as in an entry an older page wrote.
 */
export function keysUnder(state: unknown): (string | null)[] {
    const keys = (state as Partial<Entry> | null)?.keys;
    const held: unknown[] = Array.isArray(keys) ? keys : [];
    return Array.from({ length: depthOf(state) }, (_, depth) => {
        const key = held[depth];
        return typeof key === "string" ? key : null;
    });
}

/** Goes to an entry of the page's own by its key, however many of a frame's lie between. */
export interface ByKey {
    /** The key of the page's own entry that it is on, or on top of which it is on a frame's. */
    current(): string | null;
    /**
     * Goes to the entry with `key`. The page arrives later, or `refused` is called: `crossed` when
     * another way took the place of this one, as the user's own Back may, and ends in an arrival.
     */
    goTo(key: string, refused: (crossed: boolean) => void): void;
}

/** The page's history, as far as the layers need it: what a test stands in for. */
export interface PageHistory {
    /** What the entry the page is on holds. */
    state(): unknown;
    /** Adds an entry holding `state` after the one the page is on, and goes to it. */
    push(state: unknown): void;
    /** Goes `by` entries on, back when negative. The page arrives later, or never. */
    go(by: number): void;
    /** Calls `listener` whenever the page arrived at another entry. */
    onArrived(listener: () => void): void;
    /** Absent in a browser without the Navigation API. */
    byKey?: ByKey;
}

/** The history of the page in `page`. */
export function historyOf(page: Window): PageHistory {
    const history: PageHistory = {
        state: () => page.history.state,
        push: (state) => page.history.pushState(state, ""),
        go: (by) => page.history.go(by),
        onArrived: (listener) => page.addEventListener("popstate", listener),
    };
    // The types have it in every browser. Chrome has it from 102 on, on plain `http` too, but
    // Safari only from 26.2 on and Firefox from 147.
    const { navigation } = page as { navigation?: Navigation };
    return navigation ? { ...history, byKey: byKeyIn(navigation) } : history;
}

/** Goes by key with the browser's Navigation API. */
function byKeyIn(navigation: Navigation): ByKey {
    return {
        current: () => navigation.currentEntry?.key || null,
        goTo: (key, refused) => {
            // Both promises are settled before the page hears that it arrived, so they never stand
            // for that, only for a refusal. That breaks both, and each has to be caught.
            const { committed, finished } = navigation.traverseTo(key);
            committed?.catch((why: Partial<DOMException> | null) =>
                refused(why?.name === "AbortError"),
            );
            finished?.catch(() => undefined);
        },
    };
}

/** What the phone app has to do with Back: it hands it to the page while a layer is open there. */
export interface AppBack {
    /**
     * Tells the app how many layers are open: with none, Back is the app's own. The first time also
     * says that there is something to see.
     */
    layers(open: number): void;
    /** Calls `listener` for each Back the app hands to the page. */
    onBack(listener: () => void): void;
}

/**
 * The page's history inside the phone app: entries in memory, one for each layer and one for the
 * page itself, which `app` hears the number of. A way arrives at once, and there is no Forward.
 *
 * The app is told by `soon`, once everything that changes at once has changed. A layer that Back
 * asked to close and that stays has its entry again by then: the app never hears in between that
 * nothing is open, or it would close itself at the next Back. It is told after each Back, also where
 * the number is the same, and first of all once the page is `drawn`, whatever opened by then.
 */
export function historyInApp(
    app: AppBack,
    drawn: Promise<void>,
    soon: (step: () => void) => void = (step) => queueMicrotask(step),
): PageHistory {
    let entries: unknown[] = [null];
    let arrived: () => void = () => undefined;
    let telling = false;
    const tell = (when = soon) => {
        if (telling) {
            return;
        }
        telling = true;
        when(() => {
            telling = false;
            app.layers(entries.length - 1);
        });
    };
    const goBack = (by: number) => {
        entries = entries.slice(0, Math.max(entries.length - by, 1));
        arrived();
        // After what arriving set off, which `soon` runs in the order it was asked for.
        tell();
    };
    app.onBack(() => goBack(1));
    tell((step) => void drawn.then(step));
    return {
        state: () => entries.at(-1),
        push: (state) => {
            entries = [...entries, state];
            tell();
        },
        go: (by) => goBack(-by),
        onArrived: (listener) => {
            arrived = listener;
        },
    };
}

/**
 * The layers open in a page, and its history kept in step with them. One for as long as the page
 * lasts: the phone screens may be drawn anew, or make room for the full window, while the page is
 * on its way to another entry, and what arrives then must not be taken for a Back of the user's.
 */
export class Layers {
    private open: Layer[] = [];
    private places = 0;
    private overs = 0;
    /** The way the page goes by itself, until it arrives: that is no Back of the user's. */
    private way: { to: number } | null = null;
    private readonly history: PageHistory;
    private readonly soon: (step: () => void) => void;

    /**
     * `soon` runs what it is given once everything that changes at once has changed. The browser's
     * own is called by its name: it refuses to be called as this object's.
     */
    constructor(
        history: PageHistory,
        soon: (step: () => void) => void = (step) => queueMicrotask(step),
    ) {
        this.history = history;
        this.soon = soon;
        history.onArrived(() => this.arrived());
    }

    /** A place over every layer there is. */
    nextPlace(): number {
        this.places += 1;
        return this.places;
    }

    /** Has Back close `layer`, until what this returns is called. */
    add(layer: Layer): () => void {
        this.open = [...this.open, layer];
        this.overs += layer.over === true ? 1 : 0;
        this.settleSoon();
        return () => {
            this.open = this.open.filter((one) => one !== layer);
            this.settleSoon();
        };
    }

    /** How many sheets and dialogs were opened on this page so far, by which one tells a new one. */
    get everOver(): number {
        return this.overs;
    }

    /** Closes every sheet and dialog, the uppermost first, as a Back for each of them would. */
    uncover() {
        for (const layer of closedByGoing(
            this.open.filter(({ over }) => over),
            0,
        )) {
            layer.close();
        }
    }

    /**
     * Brings the history to the layers there are, once all that changes now has. Every layer that
     * comes or goes does so itself; the phone screens do as they are first drawn, for the entries a
     * page loaded again finds of layers that are not open in it.
     */
    settleSoon() {
        this.soon(() => this.settle());
    }

    /** The page arrived at another entry: by itself, or as the user went there. */
    private arrived() {
        const depth = depthOf(this.history.state());
        const byItself = depth === this.way?.to;
        this.way = null;
        for (const layer of byItself ? [] : closedByGoing(this.open, depth)) {
            layer.close();
        }
        this.settleSoon();
    }

    private settle() {
        // An entry added while the page is on its way would be added in the wrong place.
        if (this.way !== null) {
            return;
        }
        const depth = depthOf(this.history.state());
        const next = settling(depth, this.open.length);
        if (next?.does === "add") {
            for (const one of next.depths) {
                this.push(one);
            }
        } else if (next?.does === "leave") {
            this.leave(depth, next.by);
        }
    }

    /** Adds an entry `depth` deep, one deeper than the one the page is on. */
    private push(depth: number) {
        const { byKey } = this.history;
        const keys = [...keysUnder(this.history.state()), byKey?.current() ?? null];
        this.history.push({ depth, keys } satisfies Entry);
    }

    /** Goes back by `by` of the page's own entries, from one `depth` deep. */
    private leave(depth: number, by: number) {
        const way = { to: depth - by };
        this.way = way;
        const { byKey } = this.history;
        const key = keysUnder(this.history.state())[way.to];
        if (!(byKey && key)) {
            this.history.go(-by);
            return;
        }
        byKey.goTo(key, (crossed) => {
            // Said late, it may arrive meanwhile, and be on another way by now.
            if (this.way !== way) {
                return;
            }
            if (crossed) {
                // So many back would be from where that other way ends, and could leave the page.
                this.way = null;
            } else {
                this.history.go(-by);
            }
        });
    }
}

/** The layers of the phone screens around a part; none anywhere else. */
export const BackLayers = createContext<Layers | null>(null);

/**
 * Makes what calls this a layer that Back closes, by `onClose`, for as long as it is drawn; with
 * `null` it stays open then, as while it works. Does nothing outside the phone screens, so that a
 * part both they and the desktop show just calls it. `over` is `Layer.over`.
 */
export function useClosedByBack(onClose: (() => void) | null, over = false): void {
    const layers = useContext(BackLayers);
    // Taken as it is first drawn, which a part is before those in it. Its effects run after theirs.
    const [place] = useState(() => layers?.nextPlace() ?? 0);
    const close = useRef(onClose);
    useLayoutEffect(() => {
        close.current = onClose;
    });
    useLayoutEffect(
        () => layers?.add({ place, over, close: () => close.current?.() }),
        [layers, place, over],
    );
}
