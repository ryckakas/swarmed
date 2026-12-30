import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { whenMoved } from "./components/whenMoved";
import { pressMeant, SAFE_AFTER_MS } from "./safePress";
import { ASKED_BAR, FOLLOWING } from "./scrollSpot";
import { drawnAgain, forgotten } from "./testHooks";
import { type ScrollControl, useScrollSpot } from "./useScrollSpot";

// A conversation that follows what is written, while a view or an app in it asks something in its
// bar: the hook on a stand-in for the page, laid out here in pixels.

const { store } = vi.hoisted(() => ({
    store: {
        scrolls: {} as Record<string, unknown>,
        latestAsked: {} as Record<string, number>,
        keepScroll: (_session: number, place: string, spot: unknown) => {
            store.scrolls[place] = spot;
        },
    },
}));
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("./testHooks")).hooks,
}));
vi.mock("./store", () => ({
    useStore: Object.assign((read: (state: typeof store) => unknown) => read(store), {
        getState: () => store,
    }),
}));

const VIEW = 600;
const BAR = 155;
const LINE = 24;
/** Where the view is once a bar came in the last of the rows it starts with. */
const PAUSES = 1400 + BAR;
const PLACE = "session-3";

/** A row of the conversation, and the bar at the top of what is in it, if it has one. */
interface Row {
    number: number;
    height: number;
    bar: Element | null;
}

let rows: Row[];
let at: number;
let resized: () => void;
let frames: (() => void)[];
const scroller = { current: null as HTMLDivElement | null };
let control: ScrollControl;
let held: boolean;

/** How tall it is: never less than its view, as a browser says it. */
const tall = () =>
    Math.max(
        rows.reduce((sum, row) => sum + row.height, 0),
        VIEW,
    );
const end = () => tall() - VIEW;
const topOf = (row: Row) =>
    rows.slice(0, rows.indexOf(row)).reduce((sum, { height }) => sum + height, 0);
const drawn = (top: number, height: number) => ({
    x: 0,
    y: top,
    width: 380,
    height,
    top,
    bottom: top + height,
});

/** The element of a row, as the hook reads it. */
const rowElement = (row: Row) => ({
    getAttribute: () => String(row.number),
    getBoundingClientRect: () => drawn(topOf(row) - at, row.height),
});

function laidOut(): HTMLDivElement {
    const list = Object.assign(new EventTarget(), {
        querySelector: (what: string) => {
            const row = rows.find(({ number }) => what.includes(`"${number}"`));
            return row ? rowElement(row) : null;
        },
    });
    Object.defineProperty(list, "children", { get: () => rows.map(rowElement) });
    const element = Object.assign(new EventTarget(), {
        firstElementChild: list,
        clientHeight: VIEW,
        clientWidth: 380,
        style: { overflowAnchor: "" },
        getBoundingClientRect: () => drawn(0, VIEW),
        getElementsByClassName: (name: string) =>
            name === ASKED_BAR ? rows.flatMap(({ bar }) => bar ?? []) : [],
    });
    Object.defineProperty(element, "scrollHeight", { get: tall });
    Object.defineProperty(element, "scrollTop", {
        get: () => at,
        set: (to: number) => {
            at = Math.min(Math.max(to, 0), end());
        },
    });
    return element as unknown as HTMLDivElement;
}

function Conversation() {
    control = useScrollSpot(scroller, { sessionId: 3, place: PLACE, held });
    return null;
}
const draw = () => drawnAgain(createElement(Conversation));

/** The browser lays the rows out anew: within bounds, and tells of it before it paints. */
function layOut() {
    at = Math.min(at, end());
    resized();
    draw();
}
function writes(pixels = LINE) {
    rows.push({ number: rows.length + 1, height: pixels, bar: null });
    layOut();
}
/** A bar comes up in the row numbered `number`, over what is in it, `high` pixels high. */
function asks(number: number, high = BAR): Row {
    const row = rows.find((one) => one.number === number) as Row;
    row.bar = { getBoundingClientRect: () => drawn(topOf(row) - at, high) } as unknown as Element;
    row.height += high;
    layOut();
    return row;
}
function answered(row: Row, high = BAR) {
    row.bar = null;
    row.height -= high;
    layOut();
}
/** The reader's finger moves the view by `pixels`, down where they are more than none. */
function pans(pixels: number) {
    scroller.current?.dispatchEvent(new Event("touchmove"));
    at = Math.min(Math.max(at + pixels, 0), end());
    control.onScroll();
    draw();
}

beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(0);
    frames = [];
    vi.stubGlobal("requestAnimationFrame", (frame: () => void) => frames.push(frame));
    vi.stubGlobal("cancelAnimationFrame", () => undefined);
    vi.stubGlobal("document", new EventTarget());
    vi.stubGlobal("window", new EventTarget());
    const observes = { observe: () => undefined, disconnect: () => undefined };
    vi.stubGlobal("MutationObserver", function rowsWatched() {
        return observes;
    });
    vi.stubGlobal("ResizeObserver", function sizeWatched(told: () => void) {
        resized = told;
        return observes;
    });
    rows = Array.from({ length: 20 }, (_, index) => ({
        number: index + 1,
        height: 100,
        bar: null,
    }));
    at = 0;
    held = false;
    store.scrolls = {};
    store.latestAsked = {};
    scroller.current = laidOut();
    draw();
    draw();
});
afterEach(() => {
    forgotten();
    vi.unstubAllGlobals();
    vi.useRealTimers();
});

describe("a conversation without a bar in it", () => {
    it("follows what is written, and stays where its reader went", () => {
        expect(at).toBe(1400);
        writes();
        expect(at).toBe(end());
        expect(control.atEnd).toBe(true);
        pans(-300);
        const there = at;
        writes();
        expect(at).toBe(there);
        expect(control.atEnd).toBe(false);
    });

    it("is held under what fills the screen, and follows again only if nothing came", () => {
        held = true;
        draw();
        draw();
        held = false;
        draw();
        writes();
        expect(at).toBe(end());
        held = true;
        draw();
        const there = at;
        writes();
        pans(-200);
        writes();
        held = false;
        draw();
        writes();
        expect(at).toBe(there);
    });
});

describe("a conversation in which a view asks something", () => {
    it("stands still while lines are written, so that a press counts once the bar stood its moment", () => {
        const { bar } = asks(20);
        let since = performance.now();
        const stop = whenMoved(bar as Element, () => {
            since = performance.now();
        });
        const drawnFrame = () => {
            for (const frame of frames.splice(0)) {
                frame();
            }
        };
        const meant: boolean[] = [];
        for (let time = 300; time <= 9_900; time += 300) {
            vi.advanceTimersByTime(300);
            writes();
            drawnFrame();
            meant.push(pressMeant(since, [], performance.now()));
        }
        stop();
        expect(SAFE_AFTER_MS).toBe(600);
        expect(meant).toEqual([false, ...Array.from({ length: 32 }, () => true)]);
        expect(at).toBe(PAUSES);
        // As if scrolled up: the way to the latest is there.
        expect(control.atEnd).toBe(false);
    });

    it("is moved by the bar as it comes, but never so far that its top is out of sight", () => {
        const row = asks(20);
        expect(at).toBe(end());
        expect(control.atEnd).toBe(true);
        answered(row);
        const high = asks(17, 500);
        expect(at).toBe(topOf(high));
        expect(control.atEnd).toBe(false);
        // One whose top is out of sight as it comes moves nothing.
        answered(high, 500);
        const there = at;
        asks(14);
        expect(at).toBe(there);
    });

    it("follows again once it is answered, with nothing written since or a lot", () => {
        answered(asks(20));
        expect(at).toBe(1400);
        expect(control.atEnd).toBe(true);
        const row = asks(20);
        writes(900);
        expect(at).toBe(PAUSES);
        answered(row);
        expect(at).toBe(end());
        writes();
        expect(at).toBe(end());
        expect(control.atEnd).toBe(true);
    });

    it.each([-60, 40])(
        "is its reader's once they moved it by %i, also when the bar is gone",
        (by) => {
            const row = asks(20);
            writes(400);
            pans(by);
            writes();
            expect(at).toBe(PAUSES + by);
            answered(row);
            writes();
            expect(at).toBe(PAUSES + by);
            expect(control.atEnd).toBe(false);
        },
    );

    it("takes in a move of its reader's that is told only after a line came", () => {
        const row = asks(20);
        writes(400);
        scroller.current?.dispatchEvent(new Event("touchmove"));
        at -= 60;
        writes();
        answered(row);
        expect(at).toBe(PAUSES - 60);
    });

    it("follows for good where its reader went to the end themselves", () => {
        asks(20);
        writes(100);
        pans(end() - at);
        writes(50);
        writes(50);
        expect(at).toBe(end());
    });

    it.each(["the button", "a message sent"])(
        "goes to the end by %s, and that bar holds it no more",
        (by) => {
            asks(20);
            writes(100);
            if (by === "the button") {
                control.toLatest();
            } else {
                store.latestAsked = { [PLACE]: 1 };
            }
            draw();
            expect(at).toBe(end());
            writes(50);
            writes(50);
            expect(at).toBe(end());
            // One that comes after it does.
            asks(rows.length);
            const there = at;
            writes(50);
            expect(at).toBe(there);
        },
    );

    it("shows no way to the latest where nothing is below", () => {
        rows.splice(2);
        layOut();
        asks(2);
        expect(control.atEnd).toBe(true);
        writes(400);
        expect(control.atEnd).toBe(false);
    });

    it("goes back to its row where the browser moved it up", () => {
        asks(20);
        writes(400);
        at -= 60;
        control.onScroll();
        expect(at).toBe(PAUSES);
        writes();
        expect(at).toBe(PAUSES);
    });

    it("keeps to its row as what is above it is measured", () => {
        const row = asks(20);
        (rows[2] as Row).height += 70;
        layOut();
        expect(at).toBe(PAUSES + 70);
        answered(row);
        expect(at).toBe(end());
    });
});

describe("a conversation that comes back from under what fills the screen", () => {
    it("pauses for the bar that is in sight then", () => {
        const row = asks(20);
        held = true;
        draw();
        held = false;
        draw();
        writes();
        const there = at;
        expect(there).toBe(end());
        writes();
        expect(at).toBe(there);
        answered(row);
        expect(at).toBe(end());
    });
});

describe("what holds nothing", () => {
    it("is a bar out of sight, from the first or since", () => {
        asks(3);
        expect(at).toBe(end());
        writes();
        expect(at).toBe(end());
        asks(rows.length - 1);
        const there = at;
        writes(300);
        expect(at).toBe(there);
        // A row over it grew, and took it out of sight below.
        (rows[rows.length - 4] as Row).height += 700;
        layOut();
        expect(at).toBe(end());
    });

    it("is a bar that came while its reader was elsewhere, once they are at the end", () => {
        pans(-100);
        asks(19);
        vi.advanceTimersByTime(1000);
        writes();
        // Where the browser moves a view at a row of its own, it stands, bar or none.
        at -= 30;
        control.onScroll();
        writes();
        expect(at).toBe(1270);
        pans(end() - at);
        writes(50);
        writes(50);
        expect(at).toBe(end());
    });

    it("is a bar that went with its row", () => {
        const row = asks(20);
        writes(200);
        rows.splice(rows.indexOf(row), 1);
        layOut();
        expect(at).toBe(end());
        writes();
        expect(at).toBe(end());
    });

    it("is one of two that is answered, but not the other", () => {
        const [first, second] = [asks(18), asks(20)];
        writes(300);
        const there = at;
        answered(first as Row);
        writes();
        expect(at).toBeLessThanOrEqual(there);
        expect(at).not.toBe(end());
        answered(second as Row);
        expect(at).toBe(end());
    });

    it("is a session that was left: it opens at its end again", () => {
        asks(20);
        writes(300);
        forgotten();
        expect(store.scrolls[PLACE]).toEqual(FOLLOWING);
        draw();
        expect(at).toBe(end());
    });

    it("is a bar under what fills the screen, until that is gone", () => {
        held = true;
        draw();
        const row = asks(20);
        held = false;
        draw();
        // Something came meanwhile, so it stays, as under anything that filled the screen.
        writes();
        expect(at).toBe(1400);
        answered(row);
        writes();
        expect(at).toBe(1400);
    });
});
