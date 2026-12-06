// How the skeleton rows that hold a list's room while it is read (`Skeleton.tsx`) are drawn.
// Pure, so it can be tested.

/**
 * How wide row `at` of a skeleton list draws one of its parts: `base`, then one and two `step`s
 * more, in turn, in `unit`. Rows a little apart from each other read as rows of words.
 */
export function skeletonWidth(at: number, base: number, step: number, unit = "%"): string {
    return `${base + (at % 3) * step}${unit}`;
}
