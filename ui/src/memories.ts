// What Claude Code keeps in its auto-memory for a repository, in the window: which repository
// the keyboard opens it for, which memory is shown, and how a memory and the list are told.
// Pure, so it can be tested; the Memories view and the shortcut only call these. Read only: a
// memory is changed in the user's editor, never in the window.

import type { Memories, Memory, Project } from "./api/types";
import { CLAUDE } from "./claude";
import { findSession, findSessionHome } from "./tree";

/** The file Claude Code loads into every session of the repository, listed first. */
export const MEMORY_INDEX = "MEMORY.md";

/**
 * The repository whose memories session `sessionId` offers: its own, while its agent is Claude
 * Code, the one agent whose memories are read. A chat or a group has no repository, and so none. The
 * keyboard asks it of the session on screen.
 */
export function memoriesRepository(projects: Project[], sessionId: number | null): string | null {
    const session = findSession(projects, sessionId);
    if (session === undefined || session.agent !== CLAUDE) {
        return null;
    }
    const home = findSessionHome(projects, session);
    return home && !(home.project.chats || home.project.group) ? home.project.name : null;
}

/**
 * A memory's text after its frontmatter, which the list already shows as its name and
 * description; all of it where there is none. Frontmatter is what stands between a first line
 * of `---` and the next such line, as the core reads it.
 */
export function withoutFrontMatter(text: string): string {
    const lines = text.split("\n");
    if (lines[0]?.trim() !== "---") {
        return text;
    }
    const end = lines.findIndex((line, at) => at > 0 && line.trim() === "---");
    if (end < 0) {
        return text;
    }
    // The blank lines after it, but not the indent of the first line that says something.
    return lines
        .slice(end + 1)
        .join("\n")
        .replace(/^(?:[ \t]*\r?\n)+/, "");
}

/**
 * The memory shown: the one picked, while the list still has it, else the first, which is the
 * index; `null` while there is none to show.
 */
export function memoryShown(list: Memories | null, picked: string | null): string | null {
    const files = list?.memories.map((memory) => memory.file) ?? [];
    return files.find((file) => file === picked) ?? files[0] ?? null;
}

/**
 * What a link in a memory points to. One with a scheme, such as `https:` or `mailto:`, is the
 * web's, and opens as any link does (`web`). One without is the folder's own, as the index links
 * each memory by its file's name (`tests.md`, `./tests.md`): a memory listed is shown
 * (`memory`); a name the folder does not hold, as for a memory deleted or renamed since, is said
 * to be missing (`missing`); and a link within the memory itself (`#why`) goes nowhere
 * (`within`). None of the folder's own is ever handed to the browser, which opens only the
 * web's.
 */
export type MemoryLink =
    | { kind: "web" }
    | { kind: "memory"; file: string }
    | { kind: "missing"; name: string }
    | { kind: "within" };

/** What link `href` of a memory points to, as `list` has the folder (`MemoryLink`). */
export function memoryLink(href: string | null, list: Memories | null): MemoryLink {
    if (href === null || /^(?:[a-z][a-z\d+.-]*:|\/\/)/i.test(href)) {
        return { kind: "web" };
    }
    const path = href.replace(/^\.\//, "").replace(/#.*$/, "");
    if (path === "") {
        return { kind: "within" };
    }
    const name = decoded(path);
    const listed = list?.memories.some((memory) => memory.file === name) === true;
    return listed ? { kind: "memory", file: name } : { kind: "missing", name };
}

/** `path` with its `%20`s and the like read, or as it is where they cannot be. */
function decoded(path: string): string {
    try {
        return decodeURIComponent(path);
    } catch {
        return path;
    }
}

/** What the view says when a link names a memory the folder does not hold. */
export function memoryMissing(name: string): string {
    return `There is no memory named ${name} in the folder.`;
}

/**
 * How many memories Claude Code saved, beside the heading: "4 memories", "1 memory". The index
 * is a list of them, not one, so it is not counted.
 */
export function memoryCount(list: Pick<Memories, "memories">): string {
    const count = list.memories.filter((memory) => memory.file !== MEMORY_INDEX).length;
    return count === 1 ? "1 memory" : `${count} memories`;
}

/**
 * What a memory's row says under its name: its description, or its file's name (`file`) where
 * it gives none, so that every row is as tall as the others.
 */
export function memoryLine(memory: Memory): { said: string; file: boolean } {
    const described = memory.description.trim() !== "";
    return described
        ? { said: memory.description, file: false }
        : { said: memory.file, file: true };
}

/** What the view says where Claude Code saved nothing for the repository. */
export const NO_MEMORIES = "Claude Code has saved no memories for this repository yet.";

/** What the view says under the folder, when the core worked out where it is. */
export const FOLDER_GUESSED =
    "Worked out from where Claude Code usually keeps it; run /memory once in a session of this repository for Swarmed to read the exact folder.";

/**
 * What the view's head says while the list is read: the first time, beside the skeleton rows,
 * and again, beside what the list held, which stays as it was, never dimmed.
 */
export function memoriesReading(list: Memories | null, reading: boolean): string | null {
    if (!reading) {
        return null;
    }
    return list === null ? "Reading the folder…" : "Reading the folder again…";
}
