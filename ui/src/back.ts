import { createContext, useContext, useLayoutEffect, useRef, useState } from "react";

// Back on the phone screens (`phone/`): it closes one thing at a time, the last one opened, and
// leaves the page only once nothing is open. Everything Back closes is a layer in one list, whatever
// draws it: a dialog, a sheet, the open conversation. Whatever is added later (a file of a task's
// changes, a view that fills the screen, what a search found) joins by calling `useClosedByBack`
// alone, and nothing here changes for it. Which tab shows is no layer: Back never walks through tabs.
//
// The browser gives a page no say in its Back button, nor in a phone's own gesture, but for its
// history. So the page keeps as many entries in it as it has layers open. An entry holds only its
// depth, how many layers were open there, and never what they are: that is in memory alone. After
// anything opens or closes, however it did, the two are brought to the same number (`settling`),
// in one step for all that changed at once. A layer closed by a button takes its entry back this
// way, one that Back asked to close and that stays, as a dialog may while it works, gets its
// entry again, and an entry reached by Forward, with nothing behind it any more, is left again.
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

/** Something open that Back closes. */
export interface Layer {
    /** Where it stands among the others: one with a higher place lies over one with a lower. */
    place: number;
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
}

/** How deep the entry holding `state` is; 0 for one the page did not write. */
export function depthOf(state: unknown): number {
    const depth = (state as Partial<Entry> | null)?.depth;
    return Number.isSafeInteger(depth) && Number(depth) > 0 ? Number(depth) : 0;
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
}

/** The history of the page in `page`. */
export function historyOf(page: Window): PageHistory {
    return {
        state: () => page.history.state,
        push: (state) => page.history.pushState(state, ""),
        go: (by) => page.history.go(by),
        onArrived: (listener) => page.addEventListener("popstate", listener),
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
    /** How deep the page goes by itself, until it arrives: that is no Back of the user's. */
    private goingTo: number | null = null;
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
        this.settleSoon();
        return () => {
            this.open = this.open.filter((one) => one !== layer);
            this.settleSoon();
        };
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
        const byItself = depth === this.goingTo;
        this.goingTo = null;
        for (const layer of byItself ? [] : closedByGoing(this.open, depth)) {
            layer.close();
        }
        this.settleSoon();
    }

    private settle() {
        // An entry added while the page is on its way would be added in the wrong place.
        if (this.goingTo !== null) {
            return;
        }
        const depth = depthOf(this.history.state());
        const next = settling(depth, this.open.length);
        if (next?.does === "add") {
            for (const one of next.depths) {
                this.history.push({ depth: one } satisfies Entry);
            }
        } else if (next?.does === "leave") {
            this.goingTo = depth - next.by;
            this.history.go(-next.by);
        }
    }
}

/** The layers of the phone screens around a part; none anywhere else. */
export const BackLayers = createContext<Layers | null>(null);

/**
 * Makes what calls this a layer that Back closes, by `onClose`, for as long as it is drawn; with
 * `null` it stays open then, as while it works. Does nothing outside the phone screens, so that a
 * part both they and the desktop show just calls it.
 */
export function useClosedByBack(onClose: (() => void) | null): void {
    const layers = useContext(BackLayers);
    // Taken as it is first drawn, which a part is before those in it. Its effects run after theirs.
    const [place] = useState(() => layers?.nextPlace() ?? 0);
    const close = useRef(onClose);
    useLayoutEffect(() => {
        close.current = onClose;
    });
    useLayoutEffect(() => layers?.add({ place, close: () => close.current?.() }), [layers, place]);
}
