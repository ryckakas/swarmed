import { useState } from "react";
import type { FileDiff } from "../api/types";
import { type DiffRead, type Source, useDiff } from "../useChanges";

// Which version of a file's diff is on the phone's screen. After each tool call of its agent an
// open diff is read again. Drawn at once, as the window does, its lines would move under a finger
// on its way to one of them. So what is shown stays until the reader takes what was read since,
// which is offered, unless it reads the same.

/** What becomes of what was read: shown at once, offered to the reader, or nothing for now. */
export type Newest = "take" | "offer" | "leave";

/** What becomes of `read` while `shown` is on the screen. One that failed changes nothing there. */
export function newest(shown: DiffRead | null, read: DiffRead | string | null): Newest {
    if (read === null || typeof read === "string" || read === shown) {
        return "leave";
    }
    return shown === null || readsSame(shown.diff, read.diff) ? "take" : "offer";
}

function readsSame(one: FileDiff, other: FileDiff): boolean {
    return (
        one.text === other.text &&
        one.truncated === other.truncated &&
        one.ignored === other.ignored
    );
}

/** A file's diff as it is shown, and what was read of it since. */
export interface ShownDiff {
    /** `null` while it is first read, and a message if that failed. */
    shown: DiffRead | string | null;
    /**
     * Whether git ignores the file, as far as anything read of it says: a comment goes without its
     * line then, also while what says so is only offered. `null` while nothing was read.
     */
    ignored: boolean | null;
    /** Shows what was read since, in place of what is shown; `null` while that is all there is. */
    onTake: (() => void) | null;
}

/**
 * `path`'s diff as `source` changed it, read again with each `version` of the files. Not while a
 * line of it is `picked`, but for a file opened with one picked already, from the list of comments:
 * that is read once first, as nothing is while a read is held (`useKeptRead`).
 */
export function useShownDiff(
    source: Source,
    path: string,
    version: number,
    picked: boolean,
): ShownDiff {
    const [shown, setShown] = useState<DiffRead | null>(null);
    const held = picked && shown !== null;
    const read = useDiff(source, path, { version, authors: false, held });
    const latest = typeof read === "object" ? read : null;
    const then = newest(shown, read);
    if (then === "take") {
        setShown(latest);
    }
    const known = [shown, latest].filter((one) => one !== null);
    return {
        shown: shown ?? read,
        ignored: known.length === 0 ? null : known.some((one) => one.diff.ignored),
        onTake: then === "offer" ? () => setShown(latest) : null,
    };
}
