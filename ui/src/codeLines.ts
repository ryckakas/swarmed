// A worktree's file as the task panel shows it (`FileView.tsx`): its lines, numbered, its code
// coloured by the highlighter Markdown's code blocks use (`rehype-highlight`, the `.hljs-*`
// colours of `app.css`), and the comments on them. Pure, so it can be tested; reading the file is
// the component's part.

import { common, createLowlight } from "lowlight";
import { madeOn, type ReviewComment } from "./review";

/** The highlighter, with the common languages, as `rehype-highlight` has them by default. */
const lowlight = createLowlight(common);

/**
 * How long a text is coloured up to, in characters. Past it, a file is shown plain: colouring it
 * would hold the window for longer than reading it is worth.
 */
export const MAX_COLOURED = 200_000;

/** A run of one line's text, inside the highlighter's spans: their classes, outermost first. */
export interface CodePart {
    text: string;
    classes: readonly string[];
}

/** One line of a file, without its line break, as its coloured runs. */
export interface CodeLine {
    /** The line itself, so a comment is placed only where its line still reads as it did. */
    text: string;
    parts: CodePart[];
}

/** Files known by their whole name, having no extension to tell their language by. */
const BY_NAME = new Map([
    ["Makefile", "makefile"],
    ["GNUmakefile", "makefile"],
    ["Gemfile", "ruby"],
    ["Rakefile", "ruby"],
]);

/**
 * The highlighter's language for the file at `path`: by its whole name, else by its extension
 * in any case when the highlighter knows it (its aliases cover `tsx`, `mjs`, `toml`, `svg` and
 * the like). `null` for anything else, which is shown plain: a language is never guessed, as
 * Markdown's code blocks guess none. A name that is only an extension, such as `.env`, has none.
 */
export function languageOf(path: string): string | null {
    const name = path.slice(path.lastIndexOf("/") + 1);
    const named = BY_NAME.get(name);
    if (named !== undefined) {
        return named;
    }
    const dot = name.lastIndexOf(".");
    if (dot <= 0 || dot === name.length - 1) {
        return null;
    }
    const extension = name.slice(dot + 1).toLowerCase();
    return lowlight.registered(extension) ? extension : null;
}

type Node = ReturnType<typeof lowlight.highlight>["children"][number];

/**
 * The lines of `text`, coloured as `language`. The whole text is coloured at once, then its
 * runs are split at the line breaks, so a comment or a string over several lines keeps its
 * colour on each. A final line break adds no line, and a `\r` before one is dropped. Plain with
 * no language, one the highlighter lacks, or text longer than `MAX_COLOURED`.
 */
export function codeLines(text: string, language: string | null): CodeLine[] {
    if (text === "") {
        return [];
    }
    const unix = text.replaceAll("\r\n", "\n");
    const coloured =
        language !== null && unix.length <= MAX_COLOURED && lowlight.registered(language);
    const nodes: readonly Node[] = coloured
        ? lowlight.highlight(language, unix).children
        : [{ type: "text", value: unix }];
    const lines: CodePart[][] = [[]];
    walk(nodes, [], lines);
    if (unix.endsWith("\n")) {
        lines.pop();
    }
    return lines.map((parts) => ({ text: parts.map((part) => part.text).join(""), parts }));
}

/** Puts the text under `nodes` onto `lines`, inside the spans `classes` names. */
function walk(nodes: readonly Node[], classes: readonly string[], lines: CodePart[][]) {
    for (const node of nodes) {
        if (node.type === "text") {
            addText(node.value, classes, lines);
        } else if (node.type === "element") {
            walk(node.children, [...classes, classOf(node.properties.className)], lines);
        }
    }
}

/** Adds `value` to the last line, starting a new line at each of its line breaks. */
function addText(value: string, classes: readonly string[], lines: CodePart[][]) {
    value.split("\n").forEach((piece, at) => {
        if (at > 0) {
            lines.push([]);
        }
        if (piece !== "") {
            lines.at(-1)?.push({ text: piece, classes });
        }
    });
}

/** A span's classes as one attribute's value. */
function classOf(className: unknown): string {
    if (Array.isArray(className)) {
        return className.join(" ");
    }
    return typeof className === "string" ? className : "";
}

/**
 * This file's comments on its lines as they are now (`side: "new"`), by line number: each only
 * where its line still reads as it did when it was made (`madeOn`), as a diff places them.
 */
export function commentsByLine(
    comments: readonly ReviewComment[],
    path: string,
    lines: readonly CodeLine[],
): Map<number, ReviewComment> {
    const placed = new Map<number, ReviewComment>();
    for (const comment of comments) {
        const line = lines[comment.line - 1];
        if (comment.path === path && comment.side === "new" && line && madeOn(comment, line.text)) {
            placed.set(comment.line, comment);
        }
    }
    return placed;
}

/**
 * The comment `said` on line `number` of the file at `path` as it is now, whose lines are
 * `lines`. It holds the line's text, to place it and for the agent to find it after the numbers
 * moved; for a file git ignores, such as `.env`, that text is kept only to place it and never
 * sent (`unquoted`).
 */
export function lineComment(
    path: string,
    number: number,
    lines: readonly CodeLine[],
    said: string,
    ignored: boolean,
): ReviewComment {
    const code = lines[number - 1]?.text ?? "";
    const made: ReviewComment = { path, line: number, side: "new", code, text: said };
    return ignored ? { ...made, unquoted: true } : made;
}
