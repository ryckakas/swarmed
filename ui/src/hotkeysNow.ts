import type { HotkeyId } from "./hotkeys";
import type { PinTarget } from "./ordering";
import { splitToggled } from "./panes";

// Whether a shortcut would do something if it were pressed now: what the window's own guards in
// `useHotkeys.ts` ask, read into `HotkeysNow` (`hotkeysRead`, from the readers there), and
// answered here, so that a shortcut runs only when this holds and the palette offers it only
// then. The two can never disagree. Pure, so it can be tested.

/** Text sizes the shortcuts step through, in percent; the same range the settings allow. */
export const TEXT_RANGE = { min: 80, max: 150 };

/** The text size the reset shortcut goes back to, in percent. */
export const TEXT_NORMAL = 100;

/** The sidebar row the row shortcuts act on (`rowInHand` in `actions.ts`), and what it allows. */
export interface RowInHand {
    /** Whether it is a session's row: only a session is snoozed. */
    session: boolean;
    /**
     * What is pinned with it, or unpinned: a repository, a task or a session. `null` where nothing
     * is: for a cloud task's row, and one that is not in the tree.
     */
    pins: PinTarget["kind"] | null;
    /** Whether it can be highlighted: a task's or a session's. */
    highlightable: boolean;
}

/** What the shortcuts' guards ask of the window, at one moment. */
export interface HotkeysNow {
    /** The session open in the focused pane, found in the tree with its task; `null` with none. */
    open: number | null;
    /** Whether that session's agent takes plan mode (`takesPlan`). */
    takesPlan: boolean;
    /**
     * Whether that session holds a conversation to ask about on the side: an interactive
     * helper's terminal is the user's eyes only, and every side question about it is refused.
     */
    conversation: boolean;
    /** Whether a pick of an element on a task's page is under way, which the pick key stops. */
    picking: boolean;
    /** The sessions on screen, one per pane, in order. */
    panes: number[];
    /**
     * The session ⌘[ would open: the one before the focused one in the sidebar, passing over
     * those on screen elsewhere; `null` for none, or for the focused one itself.
     */
    previous: number | null;
    /** The session ⌘] would open, as `previous` says for the one after. */
    next: number | null;
    /** The session ⌘\ would put beside the focused one: the next not on screen; `null` for none. */
    offScreen: number | null;
    /** Whether a session needs the user or holds an unread reply, a snoozed one left out. */
    waiting: boolean;
    /** The row the row shortcuts act on: the focused sidebar row, else the open session's. */
    row: RowInHand | null;
    /** The repository whose issues ⌘⇧I lists; `null` for none. */
    issuesOf: string | null;
    /** The repository whose pull requests ⌘⇧U shows; `null` for none. */
    pullsOf: string | null;
    /**
     * The repository whose Claude Code memories ⌘⇧K shows: the open session's, while its agent
     * is Claude Code and it is in a repository; `null` otherwise.
     */
    memoriesOf: string | null;
    /** Whether the open session has a request ⌘↩ would allow. */
    toAllow: boolean;
    /** Whether the open session has a request ⌘⌫ would deny. */
    toDeny: boolean;
    /** The pull request guide on screen: the step it is at and how many it has; `null` for none. */
    guide: { at: number; count: number } | null;
    /** The text size, in percent. */
    textScale: number;
    /**
     * Whether holding the key to talk would listen: voice input on this Mac and turned on, and
     * a message box on screen to put the words in (`promptBox`).
     */
    dictates: boolean;
    /**
     * Whether the Mac serves `command` to this window: always in Swarmed's own, and in a browser
     * elsewhere only what it lists (`RemoteLink.offers`).
     */
    serves: (command: string) => boolean;
}

/** How each field of `HotkeysNow` is read from the window. */
export type HotkeysReads = { [K in keyof HotkeysNow]: () => HotkeysNow[K] };

/** `read`'s answer, read the first time it is asked for and kept from then on. */
export function readOnce<T>(read: () => T): () => T {
    let kept: { value: T } | undefined;
    return () => {
        kept ??= { value: read() };
        return kept.value;
    };
}

/**
 * `HotkeysNow` read as it is asked for: each field by its own function the first time it is
 * read, and kept. A shortcut pressed then reads only what its guard asks, such as the open
 * session's requests only for ⌘↩ and ⌘⌫, and its action acts on what the guard saw. Spread
 * (`{ ...read }`), every field is read at once: a snapshot of the moment.
 */
export function hotkeysRead(reads: HotkeysReads): HotkeysNow {
    const open = readOnce(reads.open);
    const takesPlan = readOnce(reads.takesPlan);
    const conversation = readOnce(reads.conversation);
    const picking = readOnce(reads.picking);
    const panes = readOnce(reads.panes);
    const previous = readOnce(reads.previous);
    const next = readOnce(reads.next);
    const offScreen = readOnce(reads.offScreen);
    const waiting = readOnce(reads.waiting);
    const row = readOnce(reads.row);
    const issuesOf = readOnce(reads.issuesOf);
    const pullsOf = readOnce(reads.pullsOf);
    const memoriesOf = readOnce(reads.memoriesOf);
    const toAllow = readOnce(reads.toAllow);
    const toDeny = readOnce(reads.toDeny);
    const guide = readOnce(reads.guide);
    const textScale = readOnce(reads.textScale);
    const dictates = readOnce(reads.dictates);
    const serves = readOnce(reads.serves);
    return {
        get open() {
            return open();
        },
        get takesPlan() {
            return takesPlan();
        },
        get conversation() {
            return conversation();
        },
        get picking() {
            return picking();
        },
        get panes() {
            return panes();
        },
        get previous() {
            return previous();
        },
        get next() {
            return next();
        },
        get offScreen() {
            return offScreen();
        },
        get waiting() {
            return waiting();
        },
        get row() {
            return row();
        },
        get issuesOf() {
            return issuesOf();
        },
        get pullsOf() {
            return pullsOf();
        },
        get memoriesOf() {
            return memoriesOf();
        },
        get toAllow() {
            return toAllow();
        },
        get toDeny() {
            return toDeny();
        },
        get guide() {
            return guide();
        },
        get textScale() {
            return textScale();
        },
        get dictates() {
            return dictates();
        },
        get serves() {
            return serves();
        },
    };
}

const sessionOpen = (now: HotkeysNow) => now.open !== null;
const severalPanes = (now: HotkeysNow) => now.panes.length > 1;
const rowThere = (now: HotkeysNow) => now.row !== null;

/** What each shortcut with a guard needs to do something; those without one always do. */
const GUARDS: Partial<Record<HotkeyId, (now: HotkeysNow) => boolean>> = {
    "new-session": sessionOpen,
    "close-session": sessionOpen,
    "rename-session": sessionOpen,
    "previous-session": (now) => now.previous !== null,
    "next-session": (now) => now.next !== null,
    // Several panes go back to one; one gets another beside it, if there is one to put there.
    split: (now) => splitToggled(now.panes, now.open, now.offScreen) !== now.panes,
    "arrange-panes": severalPanes,
    "previous-pane": severalPanes,
    "next-pane": severalPanes,
    "next-waiting": (now) => now.waiting,
    "move-up": rowThere,
    "move-down": rowThere,
    pin: (now) => now.row !== null && now.row.pins !== null,
    highlight: (now) => now.row?.highlightable === true,
    snooze: (now) => now.row?.session === true,
    "toggle-terminal": sessionOpen,
    "side-chat": (now) => now.open !== null && now.conversation,
    "toggle-plan": (now) => now.open !== null && now.takesPlan,
    allow: (now) => now.toAllow,
    deny: (now) => now.toDeny,
    "open-editor": sessionOpen,
    "open-browser": sessionOpen,
    // A pick under way is stopped, with or without a session open.
    "pick-element": (now) => now.picking || now.open !== null,
    "open-note": sessionOpen,
    issues: (now) => now.issuesOf !== null,
    pulls: (now) => now.pullsOf !== null,
    memories: (now) => now.memoriesOf !== null,
    // A guide stops at its ends.
    "guide-next": (now) => now.guide !== null && now.guide.at < now.guide.count - 1,
    "guide-back": (now) => now.guide !== null && now.guide.at > 0,
    "text-larger": (now) => now.textScale < TEXT_RANGE.max,
    "text-smaller": (now) => now.textScale > TEXT_RANGE.min,
    "text-reset": (now) => now.textScale !== TEXT_NORMAL,
    dictate: (now) => now.dictates,
};

/**
 * The command each shortcut that changes something on the Mac asks it for. A window elsewhere
 * that is not served it leaves the shortcut to the Mac: it does nothing there, and the palette
 * does not offer it. Those that only change what this window shows need nothing. What one needs
 * can depend on the row in hand, whose kinds the Mac need not serve alike.
 */
const NEEDS: Partial<Record<HotkeyId, string | ((now: HotkeysNow) => string | null)>> = {
    "add-repository": "project_add",
    "close-session": "session_close",
    "rename-session": "session_rename",
    "move-up": "session_move",
    "move-down": "session_move",
    // As the pin on the row itself asks (`PinButton`).
    pin: ({ row }) => (row?.pins ? `${row.pins}_pin` : null),
    highlight: "session_highlight",
    snooze: "session_snooze",
    "side-chat": "session_side_question",
    "open-editor": "task_open_editor",
    "open-browser": "task_open_url",
    "pick-element": "browser_pick",
    "open-note": "note",
    issues: "project_issues",
    pulls: "project_review_list",
    memories: "memories",
};

/**
 * Whether pressing shortcut `id` now would do something, as `now` has the window. A shortcut
 * whose action has no guard always does, if this window is served what it needs (`NEEDS`);
 * `session-1` to `session-9`, `send-now` and `send-later` say so too, which the palette does
 * not offer.
 */
export function doesSomethingNow(id: HotkeyId, now: HotkeysNow): boolean {
    const asked = NEEDS[id] ?? null;
    const needs = typeof asked === "function" ? asked(now) : asked;
    return (GUARDS[id]?.(now) ?? true) && (needs === null || now.serves(needs));
}
