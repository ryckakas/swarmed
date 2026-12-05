// Turns a unified diff into lines the changes view can draw. Pure, so it can be tested.

export type DiffLine =
    /** The start of a stretch of changes; `text` is what git prints after the line numbers. */
    | { kind: "hunk"; text: string }
    | { kind: "context"; text: string; oldLine: number; newLine: number }
    | { kind: "added"; text: string; newLine: number }
    | { kind: "removed"; text: string; oldLine: number }
    /** Something git says instead of showing lines, such as "Binary files differ". */
    | { kind: "note"; text: string };

const HUNK = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@ ?(.*)$/;
/** The lines before the first hunk that only repeat the file's name and mode. */
const HEADER =
    /^(diff --git |index |--- |\+\+\+ |new file|deleted file|old mode|new mode|similarity )/;

/** The lines of one file's unified diff, numbered as in the old and the new file. */
export function parseDiff(text: string): DiffLine[] {
    const lines: DiffLine[] = [];
    let oldLine = 0;
    let newLine = 0;
    let inHunk = false;
    for (const raw of text.split("\n")) {
        const hunk = HUNK.exec(raw);
        if (hunk) {
            oldLine = Number(hunk[1]);
            newLine = Number(hunk[2]);
            inHunk = true;
            lines.push({ kind: "hunk", text: hunk[3] ?? "" });
        } else if (!inHunk) {
            pushNote(lines, raw);
        } else if (raw.startsWith("+")) {
            lines.push({ kind: "added", text: raw.slice(1), newLine: newLine++ });
        } else if (raw.startsWith("-")) {
            lines.push({ kind: "removed", text: raw.slice(1), oldLine: oldLine++ });
        } else if (raw.startsWith(" ")) {
            lines.push({
                kind: "context",
                text: raw.slice(1),
                oldLine: oldLine++,
                newLine: newLine++,
            });
        } else {
            // "\ No newline at end of file", and the empty string after the last newline.
            pushNote(lines, raw.replace(/^\\ /, ""));
        }
    }
    return lines;
}

function pushNote(lines: DiffLine[], text: string) {
    if (text !== "" && !HEADER.test(text)) {
        lines.push({ kind: "note", text });
    }
}

/** A path split into its folder, shown quietly, and the file's own name. */
export function splitPath(path: string): { folder: string; name: string } {
    const cut = path.lastIndexOf("/") + 1;
    return { folder: path.slice(0, cut), name: path.slice(cut) };
}

/**
 * Where a line of a diff is, for a comment on it: its number in the new file, or in the old one
 * for a line that was removed. Nothing for lines that are not code.
 */
export function placeOf(line: DiffLine): { line: number; side: "new" | "old" } | null {
    if (line.kind === "removed") {
        return { line: line.oldLine, side: "old" };
    }
    return line.kind === "added" || line.kind === "context"
        ? { line: line.newLine, side: "new" }
        : null;
}

/**
 * Every place a line of a diff stands at: a line that did not change stands in both the old
 * file and the new one, so a thread on either side of it is at it. Nothing for lines that are
 * not code.
 */
export function placesOf(line: DiffLine): { line: number; side: "new" | "old" }[] {
    const place = placeOf(line);
    if (place === null) {
        return [];
    }
    return line.kind === "context" ? [place, { line: line.oldLine, side: "old" }] : [place];
}

/** One file's part of a diff of many, as `gh pr diff` prints them one after the other. */
export interface FileInDiff {
    /** Where the file is now, or where it was for one that was deleted. */
    path: string;
    /** Where it was before: another path for one that was renamed, `null` for a new one. */
    oldPath: string | null;
    /** Its own diff, from its `diff --git` line on, fit for `parseDiff`. */
    text: string;
    /** Whether git shows no lines for it, as for an image. */
    binary: boolean;
}

/**
 * The files of a diff of many, each with its own part of it, in the order they come: new,
 * deleted, renamed and binary files too. What comes before the first `diff --git` line is not
 * a file's, and is left out.
 */
export function splitDiff(text: string): FileInDiff[] {
    const files: FileInDiff[] = [];
    let lines: string[] | null = null;
    for (const raw of text.split("\n")) {
        // Every line of a hunk starts with a sign or a space: this starts a file.
        if (raw.startsWith("diff --git ")) {
            if (lines) {
                files.push(fileOf(lines));
            }
            lines = [raw];
        } else if (lines) {
            lines.push(raw);
        }
    }
    if (lines) {
        files.push(fileOf(lines));
    }
    return files;
}

/** What the lines before a file's first hunk say of it. `null` stands for `/dev/null`. */
interface FileHeader {
    from: string | null | undefined;
    to: string | null | undefined;
    added: boolean;
    deleted: boolean;
    binary: boolean;
}

const DEV_NULL = "/dev/null";

/** What each line of a file's header says, by how it starts. */
const HEADER_LINES: [string, (header: FileHeader, rest: string) => void][] = [
    [
        "--- ",
        (header, rest) => {
            header.from = sidePath(rest, "a/");
        },
    ],
    [
        "+++ ",
        (header, rest) => {
            header.to = sidePath(rest, "b/");
        },
    ],
    ["rename from ", from],
    ["rename to ", to],
    ["copy from ", from],
    ["copy to ", to],
    [
        "new file mode",
        (header) => {
            header.added = true;
        },
    ],
    [
        "deleted file mode",
        (header) => {
            header.deleted = true;
        },
    ],
    ["Binary files ", binary],
    ["GIT binary patch", binary],
];

function from(header: FileHeader, rest: string) {
    header.from = unquoted(rest);
}

function to(header: FileHeader, rest: string) {
    header.to = unquoted(rest);
}

function binary(header: FileHeader) {
    header.binary = true;
}

function readHeader(lines: string[]): FileHeader {
    const header: FileHeader = {
        from: undefined,
        to: undefined,
        added: false,
        deleted: false,
        binary: false,
    };
    for (const line of lines) {
        if (line.startsWith("@@")) {
            break;
        }
        const known = HEADER_LINES.find(([start]) => line.startsWith(start));
        known?.[1](header, line.slice(known[0].length));
    }
    return header;
}

function fileOf(lines: string[]): FileInDiff {
    const header = readHeader(lines);
    const named = namesOf(lines[0] ?? "");
    const added = header.added || header.from === null;
    const deleted = header.deleted || header.to === null;
    const oldPath = added ? null : (header.from ?? named.from);
    const path = deleted ? (oldPath ?? named.from) : (header.to ?? named.to);
    // The empty string after the last newline is no line of the file's.
    while (lines.length > 1 && lines.at(-1) === "") {
        lines.pop();
    }
    return { path, oldPath, text: lines.join("\n"), binary: header.binary };
}

/** The paths a `---` or `+++` line names, without git's `a/` or `b/`; `null` for none. */
function sidePath(rest: string, prefix: string): string | null {
    // A name with a space in it is followed by a tab.
    const path = unquoted(rest.replace(/\t.*$/, ""));
    if (path === DEV_NULL) {
        return null;
    }
    return path.startsWith(prefix) ? path.slice(prefix.length) : path;
}

/**
 * The paths of a `diff --git a/old b/new` line. A name with a space in it is not quoted there,
 * so where both are the same, as they are unless the file was renamed, the line is cut in half.
 */
function namesOf(line: string): { from: string; to: string } {
    const rest = line.slice("diff --git ".length);
    const quoted = /^("(?:[^"\\]|\\.)*"|\S+) ("(?:[^"\\]|\\.)*"|\S+)$/.exec(rest);
    if (rest.startsWith('"') && quoted) {
        return {
            from: strip(unquoted(quoted[1] ?? ""), "a/"),
            to: strip(unquoted(quoted[2] ?? ""), "b/"),
        };
    }
    const half = (rest.length - 5) / 2;
    if (Number.isInteger(half) && rest.slice(2, 2 + half) === rest.slice(5 + half)) {
        const same = rest.slice(2, 2 + half);
        return { from: same, to: same };
    }
    const cut = rest.indexOf(" b/");
    return cut < 0
        ? { from: rest, to: rest }
        : { from: strip(rest.slice(0, cut), "a/"), to: rest.slice(cut + 3) };
}

function strip(path: string, prefix: string): string {
    return path.startsWith(prefix) ? path.slice(prefix.length) : path;
}

const ESCAPES: Record<string, string> = { n: "\n", t: "\t", '"': '"', "\\": "\\" };

/**
 * A path as git writes it, in double quotes with C escapes when it holds anything unusual: its
 * bytes in octal, so that `"Z\303\274rich"` reads `Zürich`. Anything else is as it was.
 */
export function unquoted(path: string): string {
    if (!(path.length >= 2 && path.startsWith('"') && path.endsWith('"'))) {
        return path;
    }
    const bytes: number[] = [];
    const encoder = new TextEncoder();
    // By code point, so that a character outside the first plane, such as 🙂, stays whole.
    const inner = [...path.slice(1, -1)];
    for (let at = 0; at < inner.length; at++) {
        const here = inner[at] ?? "";
        const digits = inner.slice(at + 1, at + 4).join("");
        if (here === "\\" && /^[0-7]{3}$/.test(digits)) {
            bytes.push(Number.parseInt(digits, 8));
            at += 3;
        } else if (here === "\\" && at + 1 < inner.length) {
            const said = inner[at + 1] ?? "";
            bytes.push(...encoder.encode(ESCAPES[said] ?? said));
            at += 1;
        } else {
            bytes.push(...encoder.encode(here));
        }
    }
    return new TextDecoder().decode(new Uint8Array(bytes));
}
