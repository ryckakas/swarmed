import { type DiffLine, placeOf } from "../diff";
import { commentKey, diffComment, madeOn, type ReviewComment } from "../review";
import type { FileShown } from "../store";

// The line of a changed file that a comment is written on, on the phone screens (`FilePage.tsx`). It
// is known by its place and by what it reads, never by its row: the diff may be read anew, or be
// another one, and the words belong to the line they were made on. What is the same line, and what a
// comment on it says of it, is `review.ts`'s to decide, as in the window. Pure, so it can be tested.

/** A line as it is picked: where it is, and what it reads. */
export type Picked = NonNullable<FileShown["at"]>;

/** `line` as it is picked; `null` for what is no line of code. */
export function pickedFrom(line: DiffLine | undefined): Picked | null {
    const place = line === undefined ? null : placeOf(line);
    return line === undefined || place === null ? null : { ...place, code: line.text };
}

/** What the line picked in the file at `path` is known by: two lines never share it. */
export function pickedKey(path: string, picked: Picked): string {
    return `${commentKey({ path, ...picked })}:${picked.code}`;
}

/** The comment of `comments` that was made on the line picked. */
export function commentOn(
    comments: ReviewComment[],
    path: string,
    picked: Picked,
): ReviewComment | undefined {
    const key = commentKey({ path, ...picked });
    return comments.find((one) => commentKey(one) === key && madeOn(one, picked.code));
}

/** A file's diff, line by line, and which row each place of the file at `path` is in. */
export interface Rows {
    path: string;
    lines: readonly DiffLine[];
    byPlace: ReadonlyMap<string, number>;
}

/** The rows of a diff of the file at `path`. */
export function rowsOf(path: string, lines: readonly DiffLine[]): Rows {
    const places = lines.map(placeOf);
    const byPlace = places.flatMap((place, row): [string, number][] =>
        place === null ? [] : [[commentKey({ path, ...place }), row]],
    );
    return { path, lines, byPlace: new Map(byPlace) };
}

/** Which row is the line picked, or one that was commented on; `null` where none is it now. */
export function rowOf({ path, lines, byPlace }: Rows, picked: Picked): number | null {
    const made: ReviewComment = { path, ...picked, text: "" };
    const row = byPlace.get(commentKey(made));
    const line = row === undefined ? undefined : lines[row];
    return row !== undefined && line !== undefined && madeOn(made, line.text) ? row : null;
}

/** The line of code next to `row`, up with -1 and down with 1, past all that is none. */
function nextTo(lines: readonly DiffLine[], row: number, step: -1 | 1): Picked | null {
    for (let at = row + step; at >= 0 && at < lines.length; at += step) {
        const line = pickedFrom(lines[at]);
        if (line !== null) {
            return line;
        }
    }
    return null;
}

/** Whether two lines read the same and are of one kind, whatever their numbers. */
function readsAs(one: DiffLine | undefined, other: DiffLine | undefined): boolean {
    return one !== undefined && one.kind === other?.kind && one.text === other.text;
}

/**
 * Which row of `after` has what row `row` of `before` had, once a diff is shown anew, so that the
 * reader stays at it. An agent mostly writes in one stretch of a file: what comes before that is
 * where it was, and what comes after has moved with the end. Within it, it is the nearest row that
 * reads the same, or else the one at the same height.
 */
export function rowKept(before: readonly DiffLine[], row: number, after: readonly DiffLine[]) {
    const grown = after.length - before.length;
    const same = (at: number, by: number) => readsAs(before[at], after[at + by]);
    if (before.slice(0, row + 1).every((_, at) => same(at, 0))) {
        return row;
    }
    if (before.slice(row).every((_, at) => same(row + at, grown))) {
        return row + grown;
    }
    const alike = after.flatMap((line, at) => (readsAs(before[row], line) ? [at] : []));
    const nearest = alike.sort((one, other) => Math.abs(one - row) - Math.abs(other - row))[0];
    return nearest ?? Math.max(0, Math.min(row, after.length - 1));
}

/** The lines of code before and after one, for a finger that missed it by a line. */
export interface Neighbours {
    before: Picked | null;
    after: Picked | null;
}

/** Those of `row`: none where the line picked is not in the diff (`rowOf`). */
export function neighbours(lines: readonly DiffLine[], row: number | null): Neighbours {
    if (row === null) {
        return { before: null, after: null };
    }
    return { before: nextTo(lines, row, -1), after: nextTo(lines, row, 1) };
}

/** What the line picked is called: its number, and what became of it, as far as that is known. */
export function lineSaid(picked: Picked, line: DiffLine | undefined): string {
    const became = line?.kind ?? (picked.side === "old" ? "removed" : null);
    const number = `Line ${picked.line}`;
    return became === "added" || became === "removed" ? `${number}, ${became}` : number;
}

/** Where a comment is written: the line picked, and what is known of it by now. */
export interface WrittenOn {
    path: string;
    picked: Picked;
    /** The line in the diff shown; `undefined` where that does not have it, or is not read yet. */
    line: DiffLine | undefined;
    /** What was said on it before. */
    was: ReviewComment | undefined;
    /** Whether git ignores the file; `null` while that is not known. */
    ignored: boolean | null;
}

/**
 * The comment that says `said` on the line picked. Where the line is not in the diff shown, the
 * comment keeps the line it was made on, and whether that is ever sent. With nothing known of the
 * file, a new one goes without its line, which may be a secret.
 */
export function commentSaid(on: WrittenOn, said: string): ReviewComment {
    const { path, picked, line, was, ignored } = on;
    const made = line && diffComment(path, line, said, ignored ?? true);
    if (made) {
        return made;
    }
    const kept: ReviewComment = { ...(was ?? { path, ...picked }), text: said };
    const secret = was?.unquoted || (ignored ?? was === undefined);
    return secret ? { ...kept, unquoted: true } : kept;
}

/** How a box stands over what it holds: how far it is scrolled down, and how much of it shows. */
interface View {
    top: number;
    height: number;
}

/**
 * How far down a box is to be scrolled so that the row at `row` shows whole, with as much again
 * beside it where there is room: no further than that takes, and not at all if it does already.
 */
export function shownWhole(view: View, row: View): number {
    const beside = Math.max(0, Math.min(row.height, (view.height - row.height) / 2));
    const highest = row.top - beside;
    const lowest = row.top + row.height + beside - view.height;
    return Math.max(0, Math.min(Math.max(view.top, lowest), highest));
}
