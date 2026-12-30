// A choice among many, found by typing part of its name: what the autocomplete decides, apart
// from whoever uses it, and pure so it can be tested. The component is
// `components/Autocomplete.tsx`; it knows nothing of what its choices are, branches or anything
// else, and the caller hands it each one's value and label.
//
// What is typed only finds: a choice is made by pressing Enter on it or clicking it, never by
// typing, moving through the list or closing it, so a search never changes what was chosen.
//
// Choices may come in groups, each under its heading, and a group may start folded: one row
// that stands for it, which opens it in its place. Typing searches every group, folded or not.

import { stepActive } from "./slash";

/** One of an autocomplete's choices: the value its caller is given, and what it shows. */
export interface Choice {
    value: string;
    label: string;
    /** Offered whatever is typed, where the caller put it: a way out, such as "none" or "new". */
    always?: boolean;
    /** The group it is in: its heading stands above the first of the group shown. */
    group?: string;
    /** More about it, laid over the list while it is the one the pointer or arrows are on. */
    hint?: string;
    /**
     * Only on the row that stands for a folded group (`shownChoices`): the group it opens.
     * Never a choice: taking it opens the group.
     */
    opens?: string;
}

/** What is typed, as it is compared: without the spaces around it, in any case. */
function wanted(query: string): string {
    return query.trim().toLocaleLowerCase();
}

/**
 * The choices to show for `query`: those whose label holds it anywhere, in any case, so that
 * `vat` finds `feature/vat-export`, and those always offered. Every choice for an empty one.
 */
export function matchingChoices(choices: Choice[], query: string): Choice[] {
    const sought = wanted(query);
    if (sought === "") {
        return choices;
    }
    return choices.filter(
        (choice) => choice.always || choice.label.toLocaleLowerCase().includes(sought),
    );
}

/** What the row that stands for a folded group holds as its value: no choice's value. */
function foldValue(group: string): string {
    return `\u0000${group}`;
}

/**
 * Which of `folding`, the groups that start folded, do: all but the one that holds `value`,
 * so that the list opens on the choice, shown.
 */
export function startsFolded(choices: Choice[], folding: string[], value: string): Set<string> {
    const holding = choices.find((choice) => choice.value === value)?.group;
    return new Set(folding.filter((group) => group !== holding));
}

/**
 * The rows the open list shows for `query`: what matches it (`matchingChoices`), searching
 * every group; with nothing typed, every choice, but each group in `folded` as one row that
 * opens it, in the place of its first choice, saying how many it holds.
 */
export function shownChoices(
    choices: Choice[],
    query: string,
    folded: ReadonlySet<string>,
): Choice[] {
    if (wanted(query) !== "" || folded.size === 0) {
        return matchingChoices(choices, query);
    }
    const counts = new Map<string, number>();
    for (const { group } of choices) {
        if (group !== undefined) {
            counts.set(group, (counts.get(group) ?? 0) + 1);
        }
    }
    const placed = new Set<string>();
    return choices.flatMap((choice): Choice[] => {
        const { group } = choice;
        if (group === undefined || !folded.has(group)) {
            return [choice];
        }
        if (placed.has(group)) {
            return [];
        }
        placed.add(group);
        const label = `${group} (${counts.get(group) ?? 0})`;
        return [{ value: foldValue(group), label, group, opens: group }];
    });
}

/** A run of the rows shown that are in one group, from the row `from` on. */
export interface ChoiceRun {
    /** The heading drawn above it; `null` for rows in no group, or one folded into its row. */
    heading: string | null;
    from: number;
    choices: Choice[];
}

/**
 * `shown` (`shownChoices`) cut where the group changes, each run under its group's heading.
 * A folded group's row names its group itself, and has none.
 */
export function choiceRuns(shown: Choice[]): ChoiceRun[] {
    const runs: ChoiceRun[] = [];
    shown.forEach((choice, index) => {
        const last = runs.at(-1);
        if (last && last.choices[0]?.group === choice.group && !choice.opens) {
            last.choices.push(choice);
            return;
        }
        const heading = choice.group === undefined || choice.opens ? null : choice.group;
        runs.push({ heading, from: index, choices: [choice] });
    });
    return runs;
}

/** How many of `matches` were found by what is typed, leaving out those always offered. */
export function foundCount(matches: Choice[]): number {
    return matches.filter((choice) => !choice.always).length;
}

/** Whether what is typed found nothing: the list says so, and only what is always offered stays. */
export function nothingFound(matches: Choice[], query: string): boolean {
    return wanted(query) !== "" && foundCount(matches) === 0;
}

/**
 * What the chip shows for `value`: its choice's label, or the value itself where no choice has
 * it, as while the choices are still being read. A value is never shown as another's label.
 */
export function shownLabel(choices: Choice[], value: string): string {
    return choices.find((choice) => choice.value === value)?.label ?? value;
}

/**
 * Which of `matches` the arrows start on: with nothing typed, the one chosen, so the list
 * opens where the choice is; with something typed, the first it found, so that Enter takes it
 * rather than a choice offered whatever is typed. `-1`, none, where nothing typed and no
 * choice has the value, as in a list that only adds (or while the choice is still being read),
 * and where what is typed found nothing: Enter then takes nothing, however the choices arrive,
 * until an arrow, the pointer or typing picks one, so that it never asks or adds by itself.
 */
export function startingActive(matches: Choice[], query: string, value: string): number {
    if (wanted(query) === "") {
        return matches.findIndex((choice) => choice.value === value);
    }
    return matches.findIndex((choice) => !choice.always);
}

/** Where an arrow or the pointer moved to in the list: which choice, and its place then. */
export interface MovedTo {
    value: string | undefined;
    at: number;
}

/**
 * Where in `matches` the arrows are now, having been moved to `moved`: on that same choice,
 * wherever it stands by now, as choices can come and go while the list is open and Enter is to take
 * the one that was pointed at. Where it is gone, the one in its place.
 */
export function movedActive(matches: Choice[], { value, at }: MovedTo): number {
    const found = matches.findIndex((choice) => choice.value === value);
    return found < 0 ? Math.min(at, matches.length - 1) : found;
}

/** What a key pressed in the search box does: move the arrows, choose, or close the list. */
export type KeyAction =
    | { kind: "move"; active: number }
    | { kind: "choose"; choice: Choice }
    | { kind: "close" }
    /** Enter with nothing to choose: taken, so that it sends no form the box is in. */
    | { kind: "nothing" };

/**
 * What `key`, pressed in the search box over `matches` with the arrows on `active` (`-1` for
 * none), does, or `null` for a key left to the box, such as a letter or Tab, which leaves the
 * list as focus goes on, choosing nothing.
 */
export function keyAction(key: string, matches: Choice[], active: number): KeyAction | null {
    const chosen = matches[active];
    const count = matches.length;
    switch (key) {
        case "ArrowDown":
            return { kind: "move", active: active < 0 ? 0 : stepActive(active, 1, count) };
        case "ArrowUp":
            return { kind: "move", active: active < 0 ? count - 1 : stepActive(active, -1, count) };
        case "Enter":
            return chosen ? { kind: "choose", choice: chosen } : { kind: "nothing" };
        case "Escape":
            return { kind: "close" };
        default:
            return null;
    }
}

/** A label cut where what is typed is found in it, to mark that part. */
export interface LabelParts {
    before: string;
    found: string;
    after: string;
}

/**
 * `label` around the first place `query` is found in it, in any case; all `before` if not. The
 * place is found in the label lowered as a whole, as `matchingChoices` matches: in a label with
 * a letter whose lower case is longer, such as `İ`, the marked part is off by that much. Only
 * the marking: what matches, and what is chosen, are not affected.
 */
export function labelParts(label: string, query: string): LabelParts {
    const sought = wanted(query);
    const at = sought === "" ? -1 : label.toLocaleLowerCase().indexOf(sought);
    if (at < 0) {
        return { before: label, found: "", after: "" };
    }
    const end = at + sought.length;
    return { before: label.slice(0, at), found: label.slice(at, end), after: label.slice(end) };
}

/**
 * Where a list scrolled to `view.scroll`, `view.height` tall, scrolls to show the entry `top`
 * down it and `height` tall: as little as it can, and not at all for one it shows already.
 */
export function scrollShowing(
    view: { scroll: number; height: number },
    top: number,
    height: number,
): number {
    if (top < view.scroll) {
        return top;
    }
    return Math.max(view.scroll, top + height - view.height);
}

/**
 * Where a hint is laid in its box: its top edge `at` pixels below the box's top, or its bottom
 * edge `at` pixels above the box's bottom.
 */
export type HintPlacement = { edge: "top" | "bottom"; at: number };

/**
 * Where the hint of the row `row` (a box on screen) is laid in the open list `box`, the list
 * itself showing what lies inside `seen`: under the row where it is in the upper half of the
 * box, else over it, so that it never covers the row it is about, nor reaches far past the box.
 * Laid over the other rows, it moves nothing. `null` while the row is scrolled out of sight.
 */
export function hintPlacement(
    row: Pick<Box, "top" | "bottom">,
    box: Pick<Box, "top" | "bottom">,
    seen: Pick<Box, "top" | "bottom">,
): HintPlacement | null {
    if (row.bottom <= seen.top || row.top >= seen.bottom) {
        return null;
    }
    const middle = (row.top + row.bottom) / 2;
    return middle < (box.top + box.bottom) / 2
        ? { edge: "top", at: row.bottom - box.top }
        : { edge: "bottom", at: box.bottom - row.top };
}

/** Where the open list goes, by the chip it opens from. */
export interface Placement {
    /** Above the chip, where there is more room there than below. */
    above: boolean;
    /** Lined up with the chip's right edge rather than its left, where the left would run off. */
    alignEnd: boolean;
    /** The height there is room for, in pixels, between the chip and the edge it keeps inside. */
    room: number;
}

/** What the list keeps clear of the window's edges, in pixels. */
const MARGIN = 12;

/** The height under which the list goes where there is more room, if that is above, in pixels. */
const ENOUGH = 240;

/** A box on screen, as `getBoundingClientRect` gives it. */
export interface Box {
    top: number;
    bottom: number;
    left: number;
    right: number;
}

/**
 * What the list must keep inside: the window `viewport` big, cut down to each of `clips`, the
 * boxes around the chip that scroll or clip what overflows them, such as a dialog's body, which
 * would otherwise scroll to show the list or hide it.
 */
export function boundsWithin(viewport: { width: number; height: number }, clips: Box[]): Box {
    const whole: Box = { top: 0, left: 0, right: viewport.width, bottom: viewport.height };
    return clips.reduce(
        (bounds, clip) => ({
            top: Math.max(bounds.top, clip.top),
            left: Math.max(bounds.left, clip.left),
            right: Math.min(bounds.right, clip.right),
            bottom: Math.min(bounds.bottom, clip.bottom),
        }),
        whole,
    );
}

/**
 * Where a list `width` wide opens from a chip at `chip`, kept inside `bounds` (`boundsWithin`):
 * below it if it fits there, as menus do, otherwise on the side with more room; and from the
 * chip's left edge unless that would run off the right of them. It lies over what is around
 * it, so nothing moves when it opens.
 */
export function placementFor(chip: Box, bounds: Box, width: number): Placement {
    const below = bounds.bottom - chip.bottom - MARGIN;
    const over = chip.top - bounds.top - MARGIN;
    const above = below < ENOUGH && over > below;
    const alignEnd =
        chip.left + width > bounds.right - MARGIN && chip.right - width >= bounds.left + MARGIN;
    return { above, alignEnd, room: Math.max(above ? over : below, 0) };
}
