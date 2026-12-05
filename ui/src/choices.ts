// How a group of choices drawn side by side, each a button, follows the keyboard: the arrows
// step through them and Home and End go to the ends, as in any group of radio buttons. Pure, so
// it can be tested; `Segmented.tsx` draws the group.

/** What each key does in a group of choices: a step, or a jump to one end. */
const MOVES: Record<string, number | "first" | "last"> = {
    ArrowRight: 1,
    ArrowDown: 1,
    ArrowLeft: -1,
    ArrowUp: -1,
    Home: "first",
    End: "last",
};

/**
 * The value a key press moves a group of choices to: the next or the one before, wrapping
 * round, or the first or the last; `null` for a key that is not one of these, or a group with
 * nothing to choose. From a value not in the group, a step goes to the first or the last.
 */
export function steppedChoice(values: string[], current: string, key: string): string | null {
    const move = MOVES[key];
    if (move === undefined || values.length === 0) {
        return null;
    }
    if (move === "first") {
        return values[0] ?? null;
    }
    if (move === "last") {
        return values.at(-1) ?? null;
    }
    const at = values.indexOf(current);
    if (at === -1) {
        return (move > 0 ? values[0] : values.at(-1)) ?? null;
    }
    return values[(at + move + values.length) % values.length] ?? null;
}
