// What the Changes tab shows of a changed file beside its diff: an image compared as it was and
// as it is (side by side, by swipe or by onion skin), or a page or a README previewed as it is.
// The core reads each version (`taskChangeVersion`, `sessionTurnVersion`); this says which way
// a file is looked at, told by its name, and where the swipe's divider and the onion skin's
// opacity put the new image. Pure, so it can be tested.

import type { FileChange, FileVersion, VersionSide } from "./api/types";
import { formatBytes } from "./usage";

/** How a changed file is best looked at besides its diff, told by its name. */
export type ShownAs = "image" | "html" | "markdown" | "viewer" | "diff";

// A map, not an object: a file named `x.constructor` is no image.
const BY_EXTENSION = new Map<string, ShownAs>([
    ["png", "image"],
    ["jpg", "image"],
    ["jpeg", "image"],
    ["gif", "image"],
    ["webp", "image"],
    ["svg", "image"],
    ["html", "html"],
    ["htm", "html"],
    ["md", "markdown"],
    ["markdown", "markdown"],
    // Not drawn by the window, but by the system's viewer, as the core opens them.
    ["pdf", "viewer"],
    ["tif", "viewer"],
    ["tiff", "viewer"],
    ["heic", "viewer"],
    ["heif", "viewer"],
    ["bmp", "viewer"],
    ["avif", "viewer"],
]);

/**
 * How the file at `path` is looked at, by its extension in any case: an image the window draws
 * is compared, a page or Markdown previewed, a PDF or an image it does not draw (TIFF, HEIC,
 * BMP, AVIF) opened in the system's viewer beside its diff, and anything else is its diff
 * alone. A name that is only an extension, such as `.md`, has none.
 */
export function shownAs(path: string): ShownAs {
    const name = path.slice(path.lastIndexOf("/") + 1);
    const dot = name.lastIndexOf(".");
    if (dot <= 0) {
        return "diff";
    }
    return BY_EXTENSION.get(name.slice(dot + 1).toLowerCase()) ?? "diff";
}

/** One way of looking at a changed file in its row. */
export type CompareMode = "side" | "swipe" | "onion" | "image" | "preview" | "diff";

/** What each way is called on its button. */
export const MODE_NAMES: Record<CompareMode, string> = {
    side: "Side by side",
    swipe: "Swipe",
    onion: "Onion skin",
    image: "Image",
    preview: "Preview",
    diff: "Diff",
};

/**
 * The ways a changed file can be looked at, the one shown first first: a changed image three
 * ways and its diff; an added or deleted one alone, and its diff; a page or Markdown file that
 * is still there its diff, then its preview. None for the rest: only their diff, with nothing
 * to choose.
 */
export function modesFor(shown: ShownAs, kind: FileChange["kind"]): CompareMode[] {
    if (shown === "image") {
        return kind === "modified" ? ["side", "swipe", "onion", "diff"] : ["image", "diff"];
    }
    if ((shown === "html" || shown === "markdown") && kind !== "deleted") {
        return ["diff", "preview"];
    }
    return [];
}

/**
 * The way shown of those offered: the one chosen while it is offered, else the first. A file
 * read again from elsewhere (a turn, then the whole task) may offer others; with none offered
 * it is the diff.
 */
export function modeShown(modes: readonly CompareMode[], chosen: CompareMode | null): CompareMode {
    if (chosen !== null && modes.includes(chosen)) {
        return chosen;
    }
    return modes[0] ?? "diff";
}

/** The side of a deleted file that is still there to open: its old one; else its new one. */
export function sideThere(kind: FileChange["kind"]): VersionSide {
    return kind === "deleted" ? "old" : "new";
}

/**
 * Whether a version not drawn here is offered to the system's viewer: text or anything else
 * the core says it opens (`opens`: a file's contents with an image's or a PDF's name). An
 * image is drawn, and an SVG read as text, a link or a folder is never opened.
 */
export function opensInViewer(version: FileVersion): boolean {
    return (version.kind === "text" || version.kind === "other") && version.opens;
}

/** Keeps a slider's value, a percentage, between 0 and 100. */
function percent(value: number): number {
    return Number.isFinite(value) ? Math.min(100, Math.max(0, value)) : 50;
}

/**
 * The new image's `clip-path` with the swipe's divider at `value` percent of the way across:
 * the old image shows on the divider's left, the new on its right, as they stand side by side.
 */
export function swipeClip(value: number): string {
    return `inset(0 0 0 ${percent(value)}%)`;
}

/** The new image's opacity with the onion skin's slider at `value` percent, from old to new. */
export function onionOpacity(value: number): number {
    return percent(value) / 100;
}

/** A width and a height, in pixels. */
export interface Size {
    width: number;
    height: number;
}

/**
 * The most a small image is drawn enlarged, so a 16-pixel icon can be seen without filling the
 * stage with blur. Enlarged, it is drawn pixelated: its pixels as they are.
 */
export const MOST_ENLARGED = 4;

/** How the two versions are drawn: each at `scale`, in a box as large as the larger of each. */
export interface Fit {
    scale: number;
    /** The box both are drawn in, from its top left corner: their widest and tallest, scaled. */
    width: number;
    height: number;
    /** Whether they are drawn larger than they are, and so pixelated. */
    enlarged: boolean;
}

function known(size: Size | null): size is Size {
    return size !== null && size.width > 0 && size.height > 0;
}

/**
 * One scale for both versions, so that they are drawn as large as each other is: the largest
 * at which the widest and the tallest fit in `room`, and at most `MOST_ENLARGED`. Both are
 * drawn from the top left corner, so a version larger or smaller than the other shows as such.
 * A version not read, absent, or with no size of its own (an SVG may have none) is left out;
 * `null` if neither has one.
 */
export function fitted(old: Size | null, next: Size | null, room: Size): Fit | null {
    const sizes = [old, next].filter(known);
    if (sizes.length === 0) {
        return null;
    }
    const width = Math.max(...sizes.map((size) => size.width));
    const height = Math.max(...sizes.map((size) => size.height));
    const scale = Math.max(0, Math.min(room.width / width, room.height / height, MOST_ENLARGED));
    return { scale, width: width * scale, height: height * scale, enlarged: scale > 1 };
}

/** What is said under a version: its size in pixels, when known, and in bytes. */
export function versionSaid(version: FileVersion, size: Size | null): string {
    if (version.kind === "absent") {
        return "none";
    }
    const bytes = formatBytes(version.bytes);
    if (version.kind === "other") {
        return `${version.what}, ${bytes}`;
    }
    if (version.kind === "text") {
        return `text, ${bytes}`;
    }
    return known(size) ? `${size.width} × ${size.height} px, ${bytes}` : bytes;
}

/**
 * How the versions of one changed file are read and opened, wherever its changes were read
 * from: the whole task, or one turn of a session.
 */
export interface Versions {
    /** Stands for where they are read from and the file: another key is another file. */
    key: string;
    /** Goes up when the files may have changed: the same key is read again. */
    version: number;
    read(side: VersionSide): Promise<FileVersion>;
    /** Opens that version in the system's viewer, reporting a refusal. */
    open(side: VersionSide): void;
}
