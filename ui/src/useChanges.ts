import { useState } from "react";
import { api } from "./api";
import type { FileChange, FileDiff, LineAuthors, SkippedFile, Task, Turn } from "./api/types";
import { useStore } from "./store";
import { shownTurn } from "./turnChanges";
import { useEventsLagged } from "./useEventsLagged";
import { useKeptRead } from "./useKeptRead";

// What the Changes tab reads, apart from how it is drawn: the turns to choose from, the files that
// changed and a file's diff. All of it stays on screen while it is read again, and while the Mac
// cannot be reached (`useKeptRead.ts`).

/** Whose changes are read: the whole task's, or one turn's of a session. */
export type Source =
    | { kind: "task"; project: string; task: string }
    | { kind: "turn"; session: number; message: number };

/** What tells one source from another. */
export function sourceKey(source: Source): string {
    return source.kind === "task"
        ? `task:${source.project}/${source.task}`
        : `turn:${source.session}/${source.message}`;
}

/**
 * A number that goes up whenever the files of `task` may have changed, which has them read again:
 * as one of its agents finishes a tool call, a member's by its group task's agents too, as the
 * window may have missed that (each new link to the Mac says so), and as `readAgain` is called.
 */
export function useFilesVersion(task: Task): { version: number; readAgain(): void } {
    const edits = useStore(
        (state) =>
            (state.edits[task.id] ?? 0) +
            (task.group_task === null ? 0 : (state.edits[task.group_task] ?? 0)),
    );
    const [asked, setAsked] = useState(0);
    const readAgain = () => setAsked((count) => count + 1);
    useEventsLagged(readAgain);
    return { version: edits + asked, readAgain };
}

/** A reference that stays the same while there are none. */
const NO_TURNS: Turn[] = [];

/**
 * The turns of session `sessionId` whose checkpoints are kept, `null` while they are first read;
 * none for no session, or where they could not be read: the tab still shows the whole task then.
 * While `held` they stay as they are.
 */
export function useTurns(sessionId: number | null, version: number, held = false): Turn[] | null {
    const key = sessionId === null ? null : `${sessionId}`;
    const read = useKeptRead(
        key,
        version,
        () => (sessionId === null ? Promise.resolve(NO_TURNS) : api.sessionTurns(sessionId)),
        held,
    );
    return key === null || typeof read === "string" ? NO_TURNS : read;
}

/** The turn of a session whose changes are shown in place of the whole task's. */
export interface TurnShown {
    session: number;
    turn: Turn;
}

/**
 * Whose changes are shown: one turn's, or with `null` the whole task's; `"reading"` while a turn is
 * chosen and the turns are not read yet. It is not known then whose changes to read, and the whole
 * task's would be read and shown for nothing.
 */
export type Shown = TurnShown | "reading" | null;

/** The turn shown of session `sessionId`, as the store keeps it, while it is one of `turns`. */
export function useTurnShown(sessionId: number | null, turns: Turn[] | null): Shown {
    const message = useStore((state) =>
        sessionId === null ? undefined : state.turnShown[sessionId],
    );
    if (sessionId === null || message === undefined) {
        return null;
    }
    if (turns === null) {
        return "reading";
    }
    const turn = shownTurn(message, turns);
    return turn && { session: sessionId, turn };
}

/** Where the changes shown are read; `null` while that is not known yet. */
export function sourceOf(project: string, task: string, shown: Shown): Source | null {
    if (shown === "reading") {
        return null;
    }
    return shown
        ? { kind: "turn", session: shown.session, message: shown.turn.message }
        : { kind: "task", project, task };
}

/** The files changed, with what a turn left out and whether its end is known. */
export interface ChangesRead {
    files: FileChange[];
    skipped: SkippedFile[];
    ended: boolean;
}

/**
 * The files `source` changed: `null` while first reading, or while there is no source yet, and a
 * message if that failed. What was read of another source is not shown in its place: under a turn's
 * heading the whole task's files would look like that turn's. While `held` they stay as they are.
 */
export function useChanges(
    source: Source | null,
    version: number,
    held = false,
): ChangesRead | string | null {
    return useKeptRead(
        source && sourceKey(source),
        version,
        () => (source === null ? Promise.resolve(NOTHING_CHANGED) : readChanges(source)),
        held,
    );
}

const NOTHING_CHANGED: ChangesRead = { files: [], skipped: [], ended: true };

async function readChanges(source: Source): Promise<ChangesRead> {
    if (source.kind === "task") {
        const files = await api.taskChanges(source.project, source.task);
        return { files, skipped: [], ended: true };
    }
    return api.sessionTurnChanges(source.session, source.message);
}

/** Who wrote a diff's added lines, as read: what the core said, or why it could not say. */
export type AuthorsRead = LineAuthors | { failed: string };

/** A file's diff, and who wrote its added lines: left out until read, and while not asked for. */
export interface DiffRead {
    /** The version of the files it was read at (`useFilesVersion`): held, it stays behind. */
    version: number;
    diff: FileDiff;
    authors?: AuthorsRead;
}

/** What a file's diff is read by, beside whose it is. */
interface DiffReading {
    version: number;
    /** Whether who wrote its added lines is read as well: of the whole task's diff alone. */
    authors: boolean;
    /** Whether it stays as it is for now, such as while a comment is written on a line of it. */
    held: boolean;
}

/**
 * `path`'s diff as `source` changed it, and who wrote its added lines when asked for: `null` while
 * first reading, a message in place of either that failed. The diff first read is shown at once, its
 * gutter held while who wrote it is read. Read again for a new version, the two are taken together,
 * so marks never stand beside the lines of another version.
 */
export function useDiff(
    source: Source,
    path: string,
    { version, authors, held }: DiffReading,
): DiffRead | string | null {
    return useKeptRead<DiffRead>(
        `${sourceKey(source)}:${path}`,
        `${version}:${authors}`,
        async (early) => {
            const [reading, by] = [readDiff(source, path), readAuthors(source, path, authors)];
            const diff = await reading;
            if (by === null) {
                return { version, diff };
            }
            early({ version, diff });
            return { version, diff, authors: await by };
        },
        held,
    );
}

function readDiff(source: Source, path: string): Promise<FileDiff> {
    return source.kind === "task"
        ? api.taskDiff(source.project, source.task, path)
        : api.sessionTurnDiff(source.session, source.message, path);
}

/** Who wrote the added lines, `null` where that is not asked for. Never rejects. */
function readAuthors(source: Source, path: string, asked: boolean): Promise<AuthorsRead> | null {
    if (!asked || source.kind !== "task") {
        return null;
    }
    return api
        .taskLineAuthors(source.project, source.task, path)
        .catch((error: unknown) => ({ failed: String(error) }));
}
