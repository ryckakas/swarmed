import type { Api } from "./client";
import { decoded } from "./mockImages";
import type { FileChange, FileVersion, VersionSide } from "./types";

// The sample's changed files that are looked at beside their diff (`versions.ts`), as the core
// reads them (`versions.rs`): `public/logo.png` changed, from a striped circle 40 pixels wide to
// a blue tile with a tick 56 wide, so the comparisons show a change of look and of size;
// `public/icons/check.svg` added; `public/index.html` and `README.md` changed, to preview;
// `docs/scan.tiff` changed, which only the system's viewer shows; and `public/favicon.png`
// deleted, a link to the logo, which no viewer is handed. The whole task changed them, and the
// first session's turn 1 changed the logo too.

/** How long the sample takes to read a version, so the room it holds meanwhile shows. */
export const VERSION_READS_IN = 450;

/** The logo as it was: a honey circle with two stripes, 40 by 32 pixels, on nothing. */
const OLD_LOGO =
    "iVBORw0KGgoAAAANSUhEUgAAACgAAAAgCAYAAABgrToAAAAAnUlEQVR42mNgGAUDDCqCRP7jw4PWYQPmUGRLHx/owoptdERQMN0cSshhuBwIE6epI2GGI1tIqgNp5khkx1HqQKo7Et1x1HAgVR2J7jhqORDmSKqHHrUdSJEjYTmWVg6kKBSRixRaO5AsR446cNSBow4cdSCNHTjoC+ohUdUN+sbCkGhuDfoG65Bo8g+JTtOQ6HYOiY77kBn6GAVQAACbE+AMfD5CKQAAAABJRU5ErkJggg==";

/** The logo as it is: a blue tile with a white tick, 56 by 40 pixels, its corners clear. */
const NEW_LOGO =
    "iVBORw0KGgoAAAANSUhEUgAAADgAAAAoCAYAAACrUDmFAAAAyUlEQVR42u3aQQ6AMAgEwD7NZ/lY/6JXE01LCgsLLYn3nYOCpa0J6jivm/Fps8UKMgFnxYmQ2XFdZBXcL7Ia7oPcwA0kBjIHfNc0MgNOg2xZcGWAvUoPtMZRARE4GiAKRwFE4sKBaJwaqAnkgVMBNcFGRQuUhPPEQYCjkJ4403dQEtYbZ/IVlYaOwJm1iVH4KJxpH5wpl59er8YdgYNMMkw42KjGgoPOogw4+LAdjUtxsrbPRTdwBWD59dkSC9AlVthLXEKodo3kAf1oh1RbbkA5AAAAAElFTkSuQmCC";

const CHECK_SVG = [
    '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">',
    '  <circle cx="12" cy="12" r="10" fill="#2c7443"/>',
    '  <path d="m7 12.5 3.5 3.5 6.5-8" fill="none" stroke="#fff" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/>',
    "</svg>",
];

// The text files, each written once as its whole diff, a line a string: ` ` kept, `-` removed,
// `+` added. Each side's text, the diff and its counts are read from that, so they agree.

/** The page as it is links to a stylesheet beside it, which its preview cannot load. */
const INDEX_LINES = [
    " <!doctype html>",
    ' <html lang="en">',
    " <head>",
    '   <meta charset="utf-8">',
    "   <title>Storefront</title>",
    '+  <link rel="stylesheet" href="styles.css">',
    "   <style>",
    "     body { font-family: system-ui, sans-serif; margin: 2rem; }",
    "-    h1 { color: #444; }",
    "+    h1 { color: #2f5fb3; }",
    "+    .notice { padding: 0.75rem 1rem; border-radius: 8px; background: #e8f0fe; color: #1c2029; }",
    "   </style>",
    " </head>",
    " <body>",
    "   <h1>Storefront</h1>",
    '+  <p class="notice">You were signed out. Sign in again to go back where you were.</p>',
    "   <p>Sign in to see your orders.</p>",
    '-  <a href="/login">Sign in</a>',
    '+  <a href="/login?next=%2Forders">Sign in</a>',
    " </body>",
    " </html>",
];

/** The README as it is has an image, drawn as a link in its preview, never loaded. */
const README_LINES = [
    " # Storefront",
    " ",
    "+![Storefront logo](public/logo.png)",
    "+",
    " The shop's web front end.",
    " ",
    " ## Running it",
    " ",
    "-    npm install",
    "-    npm run dev",
    "+```sh",
    "+npm install",
    "+npm run dev",
    "+```",
    "+",
    "+## Signing in",
    "+",
    "+- After signing in you land on the page you asked for, never back on the login page.",
    "+- An address that leads off the site goes to the dashboard instead.",
];

/** A side of a file written as its diff: the lines kept and those of that side, as a file. */
function sideOf(lines: readonly string[], side: VersionSide): string {
    const own = side === "old" ? "-" : "+";
    const kept = lines.filter((line) => line.startsWith(" ") || line.startsWith(own));
    return kept.map((line) => `${line.slice(1)}\n`).join("");
}

function counted(lines: readonly string[], sign: string): number {
    return lines.filter((line) => line.startsWith(sign)).length;
}

/** A file's diff as git gives it, in one hunk over the whole file. */
function gitDiff(path: string, lines: readonly string[], added: boolean): string {
    const removed = counted(lines, "-");
    const kept = counted(lines, " ");
    const from = added ? "0,0" : `1,${kept + removed}`;
    const to = `1,${kept + counted(lines, "+")}`;
    return [
        `diff --git a/${path} b/${path}`,
        ...(added ? ["new file mode 100644", "--- /dev/null"] : [`--- a/${path}`]),
        `+++ b/${path}`,
        `@@ -${from} +${to} @@`,
        ...lines,
        "",
    ].join("\n");
}

/** A text file's change, counted from its diff. */
function changed(path: string, lines: readonly string[], kind: FileChange["kind"]): FileChange {
    return { path, kind, added: counted(lines, "+"), removed: counted(lines, "-") };
}

const CHECK_LINES = CHECK_SVG.map((line) => `+${line}`);

/** A binary file's diff, as git gives it. */
function binaryDiff(path: string): string {
    return `diff --git a/${path} b/${path}\nBinary files a/${path} and b/${path} differ\n`;
}

/** The favicon was a link to the logo, which the task deleted: git shows where it led. */
const FAVICON_DIFF = [
    "diff --git a/public/favicon.png b/public/favicon.png",
    "deleted file mode 120000",
    "--- a/public/favicon.png",
    "+++ /dev/null",
    "@@ -1 +0,0 @@",
    "-logo.png",
    "\\ No newline at end of file",
    "",
].join("\n");

/** The changed files with versions to show, as the task's changes list them. */
export const VERSIONED_CHANGES: FileChange[] = [
    changed("README.md", README_LINES, "modified"),
    { path: "docs/scan.tiff", kind: "modified", added: null, removed: null },
    { path: "public/favicon.png", kind: "deleted", added: 0, removed: 1 },
    changed("public/icons/check.svg", CHECK_LINES, "added"),
    changed("public/index.html", INDEX_LINES, "modified"),
    { path: "public/logo.png", kind: "modified", added: null, removed: null },
];

/** Their diffs, as git gives them. */
export const VERSION_DIFFS: ReadonlyMap<string, string> = new Map([
    ["README.md", gitDiff("README.md", README_LINES, false)],
    ["docs/scan.tiff", binaryDiff("docs/scan.tiff")],
    ["public/favicon.png", FAVICON_DIFF],
    ["public/icons/check.svg", gitDiff("public/icons/check.svg", CHECK_LINES, true)],
    ["public/index.html", gitDiff("public/index.html", INDEX_LINES, false)],
    ["public/logo.png", binaryDiff("public/logo.png")],
]);

/** What the names of the files the system's viewer is handed end with, as the core's `VIEWED`. */
const VIEWED = new Set([
    ...["png", "jpg", "jpeg", "gif", "webp", "pdf"],
    ...["tif", "tiff", "heic", "heif", "bmp", "avif"],
]);

/** What git lists that holds no file's contents, in the core's words. */
const NOT_FILES = new Set(["a link", "a submodule", "a folder", "a special file"]);

/** Whether the core hands a file named `path` to the system's viewer, by its extension. */
function viewedName(path: string): boolean {
    const name = path.slice(path.lastIndexOf("/") + 1);
    const dot = name.lastIndexOf(".");
    return dot > 0 && VIEWED.has(name.slice(dot + 1).toLowerCase());
}

const ABSENT: FileVersion = { kind: "absent" };

function png(data: string): FileVersion {
    return {
        kind: "image",
        address: `data:image/png;base64,${data}`,
        bytes: decoded(data).length,
    };
}

function svg(text: string): FileVersion {
    return {
        kind: "image",
        address: `data:image/svg+xml;base64,${btoa(text)}`,
        bytes: text.length,
    };
}

/** Text at `path`, which the core opens only with an image's or a PDF's name. */
function text(path: string, written: string): FileVersion {
    const bytes = new TextEncoder().encode(written).length;
    return { kind: "text", text: written, truncated: false, bytes, opens: viewedName(path) };
}

/** Anything else at `path`, said in words; opened only if it is a file's contents. */
function other(path: string, what: string, bytes: number): FileVersion {
    return { kind: "other", what, bytes, opens: viewedName(path) && !NOT_FILES.has(what) };
}

type Sides = Record<VersionSide, FileVersion>;

function texts(path: string, lines: readonly string[]): Sides {
    return { old: text(path, sideOf(lines, "old")), new: text(path, sideOf(lines, "new")) };
}

const LOGO: Sides = { old: png(OLD_LOGO), new: png(NEW_LOGO) };

const SCAN = "docs/scan.tiff";
const FAVICON = "public/favicon.png";

/** Each versioned file of the task, as it was and as it is. */
const TASK_VERSIONS: ReadonlyMap<string, Sides> = new Map([
    ["README.md", texts("README.md", README_LINES)],
    [SCAN, { old: other(SCAN, "a TIFF image", 48_212), new: other(SCAN, "a TIFF image", 51_906) }],
    // A link is said to be one on either side, in the worktree too: never followed or opened.
    [FAVICON, { old: other(FAVICON, "a link", "logo.png".length), new: ABSENT }],
    ["public/icons/check.svg", { old: ABSENT, new: svg(sideOf(CHECK_LINES, "new")) }],
    ["public/index.html", texts("public/index.html", INDEX_LINES)],
    ["public/logo.png", LOGO],
]);

/**
 * A versioned file of the task as it is in the worktree now, read in the Files tab
 * (`mockFiles.ts`); nothing for one the task deleted or never changed.
 */
export function worktreeVersion(path: string): FileVersion | undefined {
    const now = TASK_VERSIONS.get(path)?.new;
    return now?.kind === "absent" ? undefined : now;
}

/** The versioned files of each sample turn, by session and message. */
const TURN_VERSIONS: ReadonlyMap<string, ReadonlyMap<string, Sides>> = new Map([
    ["1/1", new Map([["public/logo.png", LOGO]])],
]);

/** Whether `path` names a file in the worktree, by its wording, as the core's `stays_inside`. */
function staysInside(path: string): boolean {
    return path.split("/").every((part) => part !== "" && part !== "." && part !== "..");
}

/** Refuses a path out of the worktree in the core's words. */
function checked(path: string): string {
    if (!staysInside(path)) {
        throw new Error(`\`${path}\` is not a path inside the worktree`);
    }
    return path;
}

/** The core's refusal to open `path`, and why. */
function notOpened(path: string, reason: string): Error {
    return new Error(`could not open ${path}: ${reason}`);
}

const reading = () => new Promise((done) => setTimeout(done, VERSION_READS_IN));

/** One side of a file in `files`: one there is no sample of is in neither version, as git says. */
async function versionIn(
    files: ReadonlyMap<string, Sides> | undefined,
    path: string,
    side: VersionSide,
): Promise<FileVersion> {
    checked(path);
    await reading();
    return files?.get(path)?.[side] ?? ABSENT;
}

/** A file one sample turn changed, as it was before its message or when it ended. */
export function turnVersion(
    id: number,
    message: number,
    path: string,
    side: VersionSide,
): Promise<FileVersion> {
    return versionIn(TURN_VERSIONS.get(`${id}/${message}`), path, side);
}

/** Why the core opens no file not there: in the worktree, or in a commit or checkpoint. */
const NOT_IN_WORKTREE = "there is no such file";
const NOT_IN_VERSION = "there is no such file in that version";

/**
 * Opens one side of a file in `files` as the core does, short of the viewer a browser has not
 * got: refused out of the worktree, without an image's or a PDF's name, where the file is not
 * there (`missing` says why), or where it holds no file's contents, as a link does.
 */
async function openIn(
    files: ReadonlyMap<string, Sides> | undefined,
    path: string,
    side: VersionSide,
    missing = NOT_IN_VERSION,
): Promise<void> {
    checked(path);
    if (!viewedName(path)) {
        throw notOpened(path, "only an image or a PDF is opened in the system's viewer");
    }
    const version = files?.get(path)?.[side] ?? ABSENT;
    if (version.kind === "absent") {
        throw notOpened(path, missing);
    }
    if (version.kind === "other" && NOT_FILES.has(version.what)) {
        throw notOpened(path, `it is ${version.what}, not a file`);
    }
}

/** Opens a file one sample turn changed, as it was before its message or when it ended. */
export function turnOpen(
    id: number,
    message: number,
    path: string,
    side: VersionSide,
): Promise<void> {
    return openIn(TURN_VERSIONS.get(`${id}/${message}`), path, side);
}

/** The task's versions, read and opened as the core reads and opens them. */
export function taskVersionsApi(): Pick<Api, "taskChangeVersion" | "taskChangeOpen"> {
    return {
        taskChangeVersion: (_project, _name, path, side) => versionIn(TASK_VERSIONS, path, side),
        taskChangeOpen: (_project, _name, path, side) =>
            openIn(TASK_VERSIONS, path, side, side === "new" ? NOT_IN_WORKTREE : NOT_IN_VERSION),
    };
}
