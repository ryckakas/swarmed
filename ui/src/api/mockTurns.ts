import type { Api } from "./client";
import { turnOpen, turnVersion, VERSION_DIFFS } from "./mockVersions";
import type {
    AuthorRun,
    AuthorTurn,
    FileChange,
    FileDiff,
    FileVersion,
    LineAuthors,
    SkippedFile,
    Turn,
    VersionSide,
} from "./types";

// The sample sessions' turns, to see the Changes tab's turn picker in a browser. The first
// session of `fix-login-redirect` has three turns: two ended, one with the second session at
// work beside it, and the latest still under way. The second session's only turn is under
// way. The session of `invoice-export` left out a CSV too large to keep. The first session's
// turn 1 changed the logo, whose versions are read as the task's are (`mockVersions.ts`), and its
// turn 0 added `.env.local`, which git ignores since: a comment on its lines goes without them.
// Who wrote the lines of `fix-login-redirect`'s sample diff (`SAMPLE_DIFF` in `mock.ts`) is
// read after `AUTHORS_READ_IN`: two lines by the first session's first turn, three by the
// second session, one while both were at work, one outside any turn, and the rest earlier.
// The rest of the mock can keep turns of its own (`MoreTurns`): the `group` sample's session's
// (`mockGroups.ts`), whose files are named by their paths in the group task's folder.

const MINUTE = 60_000;
const NOW = Date.now();

/** A sample turn, with what it changed. */
export interface SampleTurn extends Turn {
    files: FileChange[];
    skipped: SkippedFile[];
    /** The diffs of some of its files, by path; any other's is built from its counts. */
    diffs?: Record<string, string>;
    /** The text of some of its files before its message and when it ended, by path. */
    texts?: Record<string, Record<VersionSide, string>>;
    /** Those of its files that git ignores by now, by path. */
    ignored?: string[];
}

/** Turns the rest of the mock keeps beside the sample's own, and who wrote what in them. */
export interface MoreTurns {
    /** The turns of session `id`, if the rest of the mock keeps them. */
    turns(id: number): SampleTurn[] | null;
    /** Who wrote the lines task `name` of `project` adds to `path`, if the rest says. */
    authors(project: string, name: string, path: string): LineAuthors | null;
}

const NO_MORE: MoreTurns = { turns: () => null, authors: () => null };

/** The turns of session `id`: those the rest of the mock keeps, else the sample's own. */
function turnsOf(id: number, more: MoreTurns): SampleTurn[] {
    return more.turns(id) ?? SAMPLE_TURNS[id] ?? [];
}

/** A file of settings one keeps to oneself, which was added to `.gitignore` only later. */
const LOCAL_SETTINGS = [
    "diff --git a/.env.local b/.env.local",
    "new file mode 100644",
    "--- /dev/null",
    "+++ b/.env.local",
    "@@ -0,0 +1,2 @@",
    "+# Only for the sample: nothing here is real.",
    "+SESSION_NAME=made-up-for-the-sample",
    "",
].join("\n");

const SAMPLE_TURNS: Record<number, SampleTurn[]> = {
    1: [
        {
            message: 0,
            words: "Fix the redirect loop after login",
            at_ms: NOW - 42 * MINUTE,
            ended: true,
            beside: [],
            files: [
                { path: ".env.local", kind: "added", added: 2, removed: 0 },
                { path: "src/auth/login.ts", kind: "modified", added: 9, removed: 2 },
                { path: "src/auth/safe-next.ts", kind: "added", added: 6, removed: 0 },
            ],
            skipped: [],
            diffs: { ".env.local": LOCAL_SETTINGS },
            ignored: [".env.local"],
        },
        {
            message: 1,
            words: "Keep the next page when it is safe, and swap the logo",
            at_ms: NOW - 25 * MINUTE,
            ended: true,
            beside: ["Write a regression test for the loop"],
            files: [
                { path: "public/logo.png", kind: "modified", added: null, removed: null },
                { path: "src/auth/login.ts", kind: "modified", added: 3, removed: 1 },
                { path: "test/auth/login.test.ts", kind: "added", added: 24, removed: 0 },
            ],
            skipped: [],
        },
        {
            message: 2,
            words: "Remove the old redirect test",
            at_ms: NOW - 3 * MINUTE,
            ended: false,
            beside: ["Write a regression test for the loop"],
            files: [
                {
                    path: "test/auth/old-redirect.test.ts",
                    kind: "deleted",
                    added: 0,
                    removed: 41,
                },
            ],
            skipped: [],
        },
    ],
    2: [
        {
            message: 0,
            words: "Write a regression test for the loop",
            at_ms: NOW - 27 * MINUTE,
            ended: false,
            beside: ["Fix the redirect loop after login"],
            files: [{ path: "test/auth/login.test.ts", kind: "added", added: 24, removed: 0 }],
            skipped: [],
        },
    ],
    3: [
        {
            message: 0,
            words: "Why does the CSV export drop the VAT column?",
            at_ms: NOW - 3 * 60 * MINUTE,
            ended: true,
            beside: [],
            files: [{ path: "src/export/csv.ts", kind: "modified", added: 4, removed: 1 }],
            skipped: [{ path: "exports/all-invoices-2025.csv", bytes: 48_300_000 }],
        },
    ],
};

/** How long who wrote a file's lines takes to read, so that the gutter is seen holding its room. */
const AUTHORS_READ_IN = 900;

/** The sample sessions' titles, as the tree has them (`mock.ts`). */
const SESSION_TITLES: Record<number, string> = {
    1: "Fix the redirect loop after login",
    2: "Write a regression test for the loop",
};

/** A turn of a sample session, as a file's authors name it. */
function authorTurn(session: number, place: number, message: number): AuthorTurn {
    return {
        session,
        place,
        title: SESSION_TITLES[session] ?? "",
        message,
        words: SAMPLE_TURNS[session]?.find((turn) => turn.message === message)?.words ?? "",
    };
}

/**
 * Who wrote the lines `SAMPLE_DIFF` adds, by their numbers in the file now: 14 and 15, 19 to 26.
 * The second session's turn and the first's second ran at once, so a line of theirs names both.
 */
const SAMPLE_RUNS: AuthorRun[] = [
    { from: 14, to: 15, by: { kind: "turns", turns: [{ session: 1, message: 0 }] } },
    { from: 19, to: 21, by: { kind: "turns", turns: [{ session: 2, message: 0 }] } },
    {
        from: 22,
        to: 22,
        by: {
            kind: "turns",
            turns: [
                { session: 1, message: 1 },
                { session: 2, message: 0 },
            ],
        },
    },
    { from: 23, to: 23, by: { kind: "outside" } },
    { from: 24, to: 26, by: { kind: "earlier" } },
];

/**
 * Who wrote the lines a sample task's diff adds to `path`: those of `SAMPLE_DIFF` in
 * `fix-login-redirect`, after `AUTHORS_READ_IN`. Anything else is said to be older than the
 * checkpoints kept, which leaves it unmarked.
 */
async function sampleLineAuthors(
    project: string,
    name: string,
    path: string,
    more: MoreTurns,
): Promise<LineAuthors> {
    await new Promise((resolve) => setTimeout(resolve, AUTHORS_READ_IN));
    const kept = more.authors(project, name, path);
    if (kept) {
        return kept;
    }
    if (name !== "fix-login-redirect" || VERSION_DIFFS.has(path)) {
        return { turns: [], runs: [] };
    }
    return {
        turns: [authorTurn(1, 0, 0), authorTurn(2, 1, 0), authorTurn(1, 0, 1)],
        runs: SAMPLE_RUNS,
    };
}

/** The diff the sample shows for a file of a turn: built from its counts, as git would. */
function sampleDiff(file: FileChange): string {
    const header = `diff --git a/${file.path} b/${file.path}\n`;
    if (file.added === null || file.removed === null) {
        return `${header}Binary files a/${file.path} and b/${file.path} differ\n`;
    }
    const removed = Array.from({ length: file.removed }, (_, at) => `-old line ${at + 1}`);
    const added = Array.from({ length: file.added }, (_, at) => `+new line ${at + 1}`);
    const from = file.kind === "added" ? "0,0" : `1,${file.removed}`;
    const to = file.kind === "deleted" ? "0,0" : `1,${file.added}`;
    return `${header}--- a/${file.path}\n+++ b/${file.path}\n@@ -${from} +${to} @@\n${[...removed, ...added].join("\n")}\n`;
}

/** What a sample session has in place of files that went back, for any other session. */
const SOME_FILES: FileChange[] = [
    { path: "src/app.ts", kind: "modified", added: 5, removed: 2 },
    { path: "src/notes.md", kind: "deleted", added: 0, removed: 12 },
];

/**
 * What taking a sample session's files back to before its message `message` would change: what
 * its turns from that one on changed, each file once, as the earliest of them found it, the
 * other way round.
 */
export function sampleTurnFiles(
    id: number,
    message: number,
    more: MoreTurns = NO_MORE,
): FileChange[] {
    const turns = turnsOf(id, more).filter((turn) => turn.message >= message);
    // A turn sent in the browser has no sample of its own.
    if (turns.length === 0) {
        return SOME_FILES;
    }
    const back = (file: FileChange): FileChange => {
        const kind =
            file.kind === "added" ? "deleted" : file.kind === "deleted" ? "added" : file.kind;
        return { ...file, kind, added: file.removed, removed: file.added };
    };
    // The earliest turn's comes last, so it is the one kept.
    const byPath = new Map(
        turns
            .flatMap((turn) => turn.files)
            .toReversed()
            .map((file) => [file.path, back(file)]),
    );
    return [...byPath.values()].sort((a, b) => a.path.localeCompare(b.path));
}

function turnOf(id: number, message: number, more: MoreTurns): SampleTurn {
    const turn = turnsOf(id, more).find((one) => one.message === message);
    if (!turn) {
        throw new Error(`session ${id} keeps no checkpoints of the turn of its message ${message}`);
    }
    return turn;
}

/** One side of a file of a turn that keeps its text, as the core reads it; else `null`. */
function keptText(turn: SampleTurn, path: string, side: VersionSide): FileVersion | null {
    const sides = turn.texts?.[path];
    if (!sides) {
        return null;
    }
    const text = sides[side];
    const bytes = new TextEncoder().encode(text).length;
    return { kind: "text", text, truncated: false, bytes, opens: false };
}

/**
 * The sample sessions' turns, as the core lists and reads them, and who wrote what; with those
 * the rest of the mock keeps (`more`).
 */
export function turnsApi(
    more: MoreTurns = NO_MORE,
): Pick<
    Api,
    | "sessionTurns"
    | "sessionTurnChanges"
    | "sessionTurnDiff"
    | "sessionTurnVersion"
    | "sessionTurnOpen"
    | "taskLineAuthors"
> {
    return {
        taskLineAuthors: (project, name, path) => sampleLineAuthors(project, name, path, more),
        sessionTurns: async (id) =>
            turnsOf(id, more).map(
                ({
                    files: _files,
                    skipped: _skipped,
                    diffs: _diffs,
                    texts: _texts,
                    ignored: _ignored,
                    ...turn
                }) => turn,
            ),
        sessionTurnChanges: async (id, message) => {
            const turn = turnOf(id, message, more);
            return { files: turn.files, skipped: turn.skipped, ended: turn.ended };
        },
        sessionTurnDiff: async (id, message, path): Promise<FileDiff> => {
            const turn = turnOf(id, message, more);
            const file = turn.files.find((one) => one.path === path);
            const text = turn.diffs?.[path] ?? (file ? sampleDiff(file) : "");
            return { text, truncated: false, ignored: turn.ignored?.includes(path) ?? false };
        },
        sessionTurnVersion: async (id, message, path, side) => {
            const kept = keptText(turnOf(id, message, more), path, side);
            return kept ?? turnVersion(id, message, path, side);
        },
        sessionTurnOpen: async (id, message, path, side) => {
            turnOf(id, message, more);
            return turnOpen(id, message, path, side);
        },
    };
}
