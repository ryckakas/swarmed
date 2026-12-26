import { describe, expect, it, vi } from "vitest";
import { rowInHandNow } from "./actions";
import { createMockApi, sampleProjects } from "./api/mock";
import { HOTKEYS, type HotkeyId } from "./hotkeys";
import {
    doesSomethingNow,
    type HotkeysNow,
    type HotkeysReads,
    hotkeysRead,
    readOnce,
    TEXT_RANGE,
} from "./hotkeysNow";
import type { OrderTarget } from "./ordering";
import { useStore } from "./store";

/** A window with nothing on screen, nothing to step to and nothing in hand. */
const EMPTY: HotkeysNow = {
    open: null,
    takesPlan: false,
    conversation: false,
    picking: false,
    panes: [],
    previous: null,
    next: null,
    offScreen: null,
    waiting: false,
    row: null,
    issuesOf: null,
    pullsOf: null,
    memoriesOf: null,
    toAllow: false,
    toDeny: false,
    guide: null,
    textScale: 100,
    dictates: false,
    serves: () => true,
};

/** One session open alone, as after clicking it in the sidebar. */
const ONE_OPEN: HotkeysNow = { ...EMPTY, open: 3, panes: [3] };

const does = (id: HotkeyId, change: Partial<HotkeysNow> = {}, from = EMPTY) =>
    doesSomethingNow(id, { ...from, ...change });

describe("doesSomethingNow", () => {
    it("leaves to the Mac, in a window elsewhere, what that window is not served", () => {
        const row = { session: true, pins: "session", highlightable: true } as const;
        const elsewhere = (command: string) => command === "session_send";
        expect(does("pin", { row })).toBe(true);
        expect(does("pin", { row, serves: elsewhere })).toBe(false);
        expect(does("close-session", { serves: elsewhere }, ONE_OPEN)).toBe(false);
        expect(does("add-repository", { serves: elsewhere })).toBe(false);
        // What only changes the window, or what it is served, it does all the same.
        expect(does("new-task", { serves: elsewhere })).toBe(true);
        expect(does("toggle-panel", { serves: elsewhere })).toBe(true);
    });

    it("pins in a paired window only the rows whose pin it is served: a session's", () => {
        useStore.setState({ projects: sampleProjects() });
        const { remote } = createMockApi("?remote");
        const serves = (command: string) => remote?.offers(command) === true;
        /** The pin shortcut with the keyboard on the row of `target` in the sidebar. */
        const pinning = (target: OrderTarget, change: Partial<HotkeysNow> = {}) => {
            const row = { getAttribute: () => JSON.stringify(target) };
            const closest = (asked: string) => (asked.includes("[data-order]") ? row : null);
            vi.stubGlobal("document", { activeElement: { closest } });
            return does("pin", { row: rowInHandNow(), ...change });
        };
        const repository = { kind: "project", project: "storefront" } as const;
        const task = { kind: "task", project: "storefront", task: "invoice-export" } as const;
        const session = { kind: "session", id: 3 } as const;
        expect([repository, task, session].map((row) => pinning(row))).toEqual([true, true, true]);
        const paired = [repository, task, session].map((row) => pinning(row, { serves }));
        expect(paired).toEqual([false, false, true]);
        vi.unstubAllGlobals();
    });

    it("always holds for shortcuts whose action has no guard", () => {
        const unguarded: HotkeyId[] = [
            "new-task",
            "add-repository",
            "inbox",
            "search",
            "palette",
            "focus-message",
            "quote",
            "toggle-panel",
            "toggle-status",
            "settings",
            "shortcuts",
        ];
        for (const id of unguarded) {
            expect(does(id), id).toBe(true);
        }
    });

    it("asks for an open session for what acts on it", () => {
        const onTheOpen: HotkeyId[] = [
            "new-session",
            "close-session",
            "rename-session",
            "toggle-terminal",
            "open-editor",
            "open-browser",
            "open-note",
        ];
        for (const id of onTheOpen) {
            expect(does(id), id).toBe(false);
            expect(does(id, {}, ONE_OPEN), id).toBe(true);
        }
    });

    it("asks on the side only about an open session with a conversation, no helper's terminal", () => {
        expect(does("side-chat", { conversation: true })).toBe(false);
        expect(does("side-chat", {}, ONE_OPEN)).toBe(false);
        expect(does("side-chat", { conversation: true }, ONE_OPEN)).toBe(true);
    });

    it("switches plan mode only for an open session whose agent takes it", () => {
        expect(does("toggle-plan", { takesPlan: true })).toBe(false);
        expect(does("toggle-plan", {}, ONE_OPEN)).toBe(false);
        expect(does("toggle-plan", { takesPlan: true }, ONE_OPEN)).toBe(true);
    });

    it("picks an element with a session open, and stops a pick under way without one", () => {
        expect(does("pick-element")).toBe(false);
        expect(does("pick-element", {}, ONE_OPEN)).toBe(true);
        expect(does("pick-element", { picking: true })).toBe(true);
    });

    it("steps through the sidebar only to another session", () => {
        expect(does("previous-session")).toBe(false);
        expect(does("next-session")).toBe(false);
        expect(does("previous-session", { previous: 4 })).toBe(true);
        expect(does("next-session", { next: 5 })).toBe(true);
        expect(does("next-session", { previous: 4 })).toBe(false);
    });

    it("puts a session beside one alone only if there is one off screen", () => {
        expect(does("split")).toBe(false);
        expect(does("split", {}, ONE_OPEN)).toBe(false);
        expect(does("split", { offScreen: 7 }, ONE_OPEN)).toBe(true);
    });

    it("takes several panes back to the focused one alone", () => {
        expect(does("split", { open: 3, panes: [3, 7] })).toBe(true);
        expect(does("split", { open: 3, panes: [3, 7], offScreen: 9 })).toBe(true);
    });

    it("arranges and steps between panes only with several on screen", () => {
        for (const id of ["arrange-panes", "previous-pane", "next-pane"] as const) {
            expect(does(id, {}, ONE_OPEN), id).toBe(false);
            expect(does(id, { open: 3, panes: [3, 7] }), id).toBe(true);
        }
    });

    it("goes to the next waiting session only while one waits", () => {
        expect(does("next-waiting")).toBe(false);
        expect(does("next-waiting", { waiting: true })).toBe(true);
    });

    it("moves, pins, highlights and snoozes only the row in hand that allows it", () => {
        const repository = { session: false, pins: "project", highlightable: false } as const;
        const cloud = { session: false, pins: null, highlightable: false };
        const session = { session: true, pins: "session", highlightable: true } as const;
        for (const id of ["move-up", "move-down", "pin", "highlight", "snooze"] as const) {
            expect(does(id), id).toBe(false);
        }
        expect(does("move-up", { row: cloud })).toBe(true);
        expect(does("move-down", { row: cloud })).toBe(true);
        expect(does("pin", { row: cloud })).toBe(false);
        expect(does("pin", { row: repository })).toBe(true);
        expect(does("highlight", { row: repository })).toBe(false);
        expect(does("highlight", { row: session })).toBe(true);
        expect(does("snooze", { row: repository })).toBe(false);
        expect(does("snooze", { row: session })).toBe(true);
    });

    it("answers only a request there is to answer", () => {
        expect(does("allow")).toBe(false);
        expect(does("deny")).toBe(false);
        // A question can be skipped by a key, never allowed.
        expect(does("allow", { toDeny: true })).toBe(false);
        expect(does("deny", { toDeny: true })).toBe(true);
        expect(does("allow", { toAllow: true, toDeny: true })).toBe(true);
    });

    it("lists issues and pull requests only of a repository there is", () => {
        expect(does("issues")).toBe(false);
        expect(does("pulls")).toBe(false);
        expect(does("issues", { issuesOf: "storefront" })).toBe(true);
        expect(does("pulls", { pullsOf: "storefront" })).toBe(true);
    });

    it("shows memories only of a repository whose Claude Code session is open", () => {
        expect(does("memories", {}, ONE_OPEN)).toBe(false);
        expect(does("memories", { memoriesOf: "storefront" }, ONE_OPEN)).toBe(true);
    });

    it("steps through a guide shown, stopping at its ends", () => {
        expect(does("guide-next")).toBe(false);
        expect(does("guide-back")).toBe(false);
        expect(does("guide-next", { guide: { at: 0, count: 3 } })).toBe(true);
        expect(does("guide-back", { guide: { at: 0, count: 3 } })).toBe(false);
        expect(does("guide-next", { guide: { at: 2, count: 3 } })).toBe(false);
        expect(does("guide-back", { guide: { at: 2, count: 3 } })).toBe(true);
        expect(does("guide-next", { guide: { at: 0, count: 1 } })).toBe(false);
    });

    it("changes the text size only within the range the settings allow", () => {
        expect(does("text-larger")).toBe(true);
        expect(does("text-smaller")).toBe(true);
        expect(does("text-reset")).toBe(false);
        expect(does("text-larger", { textScale: TEXT_RANGE.max })).toBe(false);
        expect(does("text-smaller", { textScale: TEXT_RANGE.max })).toBe(true);
        expect(does("text-reset", { textScale: TEXT_RANGE.max })).toBe(true);
        expect(does("text-smaller", { textScale: TEXT_RANGE.min })).toBe(false);
        expect(does("text-larger", { textScale: TEXT_RANGE.min })).toBe(true);
    });

    it("holds to talk only with voice input on and a message box on screen", () => {
        expect(does("dictate")).toBe(false);
        expect(does("dictate", { dictates: true })).toBe(true);
    });

    it("answers for every shortcut there is, and does each with everything at hand", () => {
        const everything: HotkeysNow = {
            open: 3,
            takesPlan: true,
            conversation: true,
            picking: false,
            panes: [3, 7],
            previous: 2,
            next: 4,
            offScreen: 9,
            waiting: true,
            row: { session: true, pins: "session", highlightable: true },
            issuesOf: "storefront",
            pullsOf: "storefront",
            memoriesOf: "storefront",
            toAllow: true,
            toDeny: true,
            guide: { at: 1, count: 3 },
            textScale: 110,
            dictates: true,
            serves: () => true,
        };
        for (const { id } of HOTKEYS) {
            expect(doesSomethingNow(id, everything), id).toBe(true);
        }
    });
});

describe("hotkeysRead", () => {
    /** Readers of `values`, counting how often each field was read from the window. */
    const counted = (values: HotkeysNow) => {
        const reads: Partial<Record<keyof HotkeysNow, number>> = {};
        const reader =
            <K extends keyof HotkeysNow>(key: K) =>
            () => {
                reads[key] = (reads[key] ?? 0) + 1;
                return values[key];
            };
        const readers: HotkeysReads = {
            open: reader("open"),
            takesPlan: reader("takesPlan"),
            conversation: reader("conversation"),
            picking: reader("picking"),
            panes: reader("panes"),
            previous: reader("previous"),
            next: reader("next"),
            offScreen: reader("offScreen"),
            waiting: reader("waiting"),
            row: reader("row"),
            issuesOf: reader("issuesOf"),
            pullsOf: reader("pullsOf"),
            memoriesOf: reader("memoriesOf"),
            toAllow: reader("toAllow"),
            toDeny: reader("toDeny"),
            guide: reader("guide"),
            textScale: reader("textScale"),
            dictates: reader("dictates"),
            serves: reader("serves"),
        };
        return { now: hotkeysRead(readers), reads };
    };

    it("reads nothing for a shortcut without a guard", () => {
        const { now, reads } = counted(ONE_OPEN);
        expect(doesSomethingNow("new-task", now)).toBe(true);
        expect(reads).toEqual({});
    });

    it("reads only what a guard asks, and each part once", () => {
        const { now, reads } = counted({ ...EMPTY, toAllow: true });
        expect(doesSomethingNow("allow", now)).toBe(true);
        expect(doesSomethingNow("allow", now)).toBe(true);
        expect(now.toAllow).toBe(true);
        expect(reads).toEqual({ toAllow: 1 });
        expect(doesSomethingNow("split", now)).toBe(false);
        expect(reads).toEqual({ toAllow: 1, panes: 1, open: 1, offScreen: 1 });
    });

    it("reads every part at once when spread, as the palette takes it", () => {
        const { now, reads } = counted(ONE_OPEN);
        const taken = { ...now };
        expect(taken).toEqual(ONE_OPEN);
        expect(Object.values(reads)).toEqual(Object.keys(ONE_OPEN).map(() => 1));
        // What was read is kept: reading the fields again reads nothing more.
        expect(now.open).toBe(3);
        expect(reads.open).toBe(1);
    });
});

describe("readOnce", () => {
    it("reads the first time it is asked, and keeps what it read, null too", () => {
        let reads = 0;
        const read = readOnce(() => {
            reads += 1;
            return null;
        });
        expect(reads).toBe(0);
        expect(read()).toBeNull();
        expect(read()).toBeNull();
        expect(reads).toBe(1);
    });
});
