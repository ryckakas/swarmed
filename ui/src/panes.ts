// Split view's logic: which sessions the centre shows side by side, in which order, which of
// them has the focus, and how they are arranged. Pure, so it can be tested; the store keeps the
// panes (`panes`, in memory only) and the focused one (`selectedSessionId`).

/** The most sessions the centre shows at once: two by two. */
export const MOST_PANES = 4;

/**
 * How the panes are arranged, the user's choice for any number of them: every pane in one row
 * of columns, every pane in one column of rows, or two columns, where a lone third pane spans
 * the bottom.
 */
export type Arrangement = "columns" | "rows" | "grid";

/** How the centre lays its panes out: one session alone, or an arrangement of several. */
export type PaneLayout = "one" | Arrangement;

const ARRANGEMENTS: readonly Arrangement[] = ["columns", "rows", "grid"];

/** The arrangement kept on this machine, or side by side if what is kept is not one. */
export function arrangementOf(stored: unknown): Arrangement {
    return ARRANGEMENTS.find((arrangement) => arrangement === stored) ?? "columns";
}

/** `panes` with `id` in place of the pane at `at`. */
function replaced(panes: number[], at: number, id: number): number[] {
    return panes.map((pane, place) => (place === at ? id : pane));
}

/** `panes` with `id` after the pane at `at`. */
function insertedAfter(panes: number[], at: number, id: number): number[] {
    return [...panes.slice(0, at + 1), id, ...panes.slice(at + 1)];
}

/**
 * The panes once session `id` is opened plainly (a click, a shortcut, a notice): a session
 * already in a pane stays where it is, and gets the focus; any other takes the focused pane's
 * place, or is the one pane when none has the focus.
 */
export function opened(panes: number[], focused: number | null, id: number): number[] {
    if (panes.includes(id)) {
        return panes;
    }
    const at = focused === null ? -1 : panes.indexOf(focused);
    return at === -1 ? [id] : replaced(panes, at, id);
}

/**
 * The panes once session `id` is opened beside the focused one (⌥-click): after it, or in its
 * place when there is no room for another. With no pane it opens plainly, and one already on
 * screen stays where it is.
 */
export function besideFocused(panes: number[], focused: number | null, id: number): number[] {
    const at = focused === null ? -1 : panes.indexOf(focused);
    if (panes.includes(id) || at === -1 || panes.length >= MOST_PANES) {
        return opened(panes, focused, id);
    }
    return insertedAfter(panes, at, id);
}

/**
 * The panes once an agent asked to show session `id` beside its own, `caller`: after the
 * caller's pane, only if that is on screen and there is room. Nothing is replaced for it, and
 * the focus stays where it is: what appears by itself never takes the keyboard.
 */
export function besideCaller(panes: number[], caller: number, id: number): number[] {
    const at = panes.indexOf(caller);
    if (panes.includes(id) || at === -1 || panes.length >= MOST_PANES) {
        return panes;
    }
    return insertedAfter(panes, at, id);
}

/** The panes and the focused one, as the store holds them. */
export interface Panes {
    panes: number[];
    focused: number | null;
}

/**
 * The panes where one session shows at a time, as on the phone screens: the focused one alone.
 * Any other would count as on screen, and so as read (`readIfSeen` in `store.ts`), while nobody
 * can see it.
 */
export function focusedAlone({ panes, focused }: Panes): Panes {
    const alone = panes.find((id) => id === focused) ?? panes[0];
    return alone === undefined ? { panes, focused: null } : { panes: [alone], focused: alone };
}

/** What a page loaded again opens with: the panes, and the phone screens' tab, if they had one. */
export interface OnScreen extends Panes {
    tab: string | null;
}

/** What says what is on screen, for the page to open again once loaded: ids alone. */
export function panesWritten({ panes, focused, tab }: OnScreen): string {
    return JSON.stringify({ panes, focused, tab });
}

/** Whether `value` can be a session's id. */
function isId(value: unknown): value is number {
    return Number.isSafeInteger(value) && Number(value) > 0;
}

/**
 * What `panesWritten` wrote; nothing on screen for anything else that was kept there. Whether the
 * sessions are still there is the tree's to say, and whether there is such a tab the phone
 * screens': an older Swarmed wrote none, and one may name a tab that is gone.
 */
export function panesRead(written: string | null): OnScreen {
    let said: { panes?: unknown; focused?: unknown; tab?: unknown } | null;
    try {
        said = JSON.parse(written ?? "null");
    } catch {
        said = null;
    }
    const ids = Array.isArray(said?.panes) ? said.panes.filter(isId) : [];
    const panes = [...new Set(ids)].slice(0, MOST_PANES);
    const focused = panes.find((id) => id === said?.focused) ?? panes[0] ?? null;
    return { panes, focused, tab: typeof said?.tab === "string" ? said.tab : null };
}

/**
 * The panes once sessions `going` leave the centre. A focused one that goes passes the focus to
 * a neighbour: the pane before it, or else the one after; with none left, to none. The same
 * list when none of them was on screen.
 */
export function withoutSessions(panes: number[], focused: number | null, going: number[]): Panes {
    const kept = panes.filter((id) => !going.includes(id));
    const focusGoes = focused !== null && going.includes(focused);
    const left = kept.length === panes.length ? panes : kept;
    return { panes: left, focused: focusGoes ? neighbour(panes, focused, left) : focused };
}

/** The pane `kept` has nearest before `focused` in `panes`, or else nearest after it. */
function neighbour(panes: number[], focused: number, kept: number[]): number | null {
    const cut = Math.max(panes.indexOf(focused), 0);
    const stays = (id: number) => kept.includes(id);
    return panes.slice(0, cut).filter(stays).at(-1) ?? panes.slice(cut).find(stays) ?? null;
}

/**
 * The panes once split view is turned over (⌘\\): several become the focused one alone, and one
 * gets `next` beside it. With `next` `null`, or already on screen, nothing changes.
 */
export function splitToggled(
    panes: number[],
    focused: number | null,
    next: number | null,
): number[] {
    if (panes.length > 1) {
        return focused !== null && panes.includes(focused) ? [focused] : panes;
    }
    if (panes.length === 0 || next === null || panes.includes(next)) {
        return panes;
    }
    return [...panes, next];
}

/**
 * The pane to focus `by` panes on from the focused one, going round from the last to the first
 * and back. The focus stays where it is when it is in no pane.
 */
export function paneStepped(panes: number[], focused: number | null, by: number): number | null {
    const at = focused === null ? -1 : panes.indexOf(focused);
    if (at === -1) {
        return focused;
    }
    const count = panes.length;
    return panes[(((at + by) % count) + count) % count] ?? focused;
}

/**
 * How `count` panes are laid out in `arrangement`: one alone is one, and two in a grid sit side
 * by side, as its top row would.
 */
export function paneLayout(count: number, arrangement: Arrangement): PaneLayout {
    if (count <= 1) {
        return "one";
    }
    return arrangement === "grid" && count === 2 ? "columns" : arrangement;
}

/** How a session's status line shows: not at all, folded to its toggle, or open. */
export type StatusShown = "hidden" | "folded" | "open";

/**
 * How the status line under each message box shows with `paneCount` panes on screen. Split, the
 * lines are hidden to save room unless the user chose to show them there (`statusInSplit`); with
 * one pane, it is open or folded, as `statusOpen` says.
 */
export function statusShown(
    paneCount: number,
    statusOpen: boolean,
    statusInSplit: boolean,
): StatusShown {
    if (paneCount > 1) {
        return statusInSplit ? "open" : "hidden";
    }
    return statusOpen ? "open" : "folded";
}

/**
 * The arrangement after `arrangement` (⌘⇧\\): side by side, stacked, then grid. The grid is left
 * out while there are fewer than three panes, where it looks the same as side by side.
 */
export function nextArrangement(arrangement: Arrangement, count: number): Arrangement {
    const few = count < 3;
    const order = few ? ARRANGEMENTS.filter((each) => each !== "grid") : ARRANGEMENTS;
    // A grid of fewer looks side by side, and goes on as that would.
    const from = few && arrangement === "grid" ? "columns" : arrangement;
    return order[(order.indexOf(from) + 1) % order.length] ?? "columns";
}
