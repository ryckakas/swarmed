import { describe, expect, it } from "vitest";

// The UI's sources as text, keyed by their path from this folder: `./world.ts` inside the game,
// `../components/NewTask.tsx` outside it. Vite leaves the file globbing out of what it globs, so
// this file's fixtures, written in the very spellings it must catch, are not read as its imports.
const sources = import.meta.glob<string>("../**/*.{ts,tsx}", {
    query: "?raw",
    import: "default",
    eager: true,
});

/**
 * How a file takes another: a plain import or export, an erased `import type`, an `import()`, or
 * a `new URL(…, import.meta.url)`, which bundles the file it names.
 */
type How = "static" | "type" | "dynamic" | "url";

interface Taken {
    specifier: string;
    how: How;
}

/**
 * A statement that imports or re-exports, its `type` word, and what it names: at a line's start,
 * or after a `;`, a `}` or the end of a comment on the same line.
 */
const STATEMENT =
    /(?:^|[;}/])\s*(?:import|export)\s+(type\s+)?(?:[^"';]*?\s+from\s+)?["']([^"']+)["']/gm;

// A dynamic import of a written-out path, after any comments, on one line or several. Each
// comment ends at the first star and slash after it opens, so a run of comments can be read only
// one way and takes linear time; a lazy any-character match inside the repeated group backtracked
// exponentially on runs of empty comments (CodeQL's js/redos).
const DYNAMIC = /\bimport\s*\(\s*(?:\/\*[^*]*\*+(?:[^/*][^*]*\*+)*\/\s*)*["'`]([^"'`]+)["'`]/g;

/** A file named for the bundle by its address relative to the module. */
const ADDRESS = /\bnew\s+URL\s*\(\s*["'`]([^"'`]+)["'`]\s*,\s*import\.meta\.url\s*\)/g;

/** An `import.meta.glob` call and its first argument: one pattern or a list of them. */
const GLOB = /import\.meta\.glob\s*(?:<[^>]*>\s*)?\(\s*(\[[^\]]*\]|["'`][^"'`]*["'`])/g;

/** A written-out string. */
const LITERAL = /["'`]([^"'`]*)["'`]/g;

/** Every file `text` takes, and how. */
function takes(text: string): Taken[] {
    const found = (pattern: RegExp, group: number, how: (match: RegExpExecArray) => How) =>
        Array.from(text.matchAll(pattern), (match) => ({
            specifier: match[group] ?? "",
            how: how(match),
        }));
    return [
        ...found(STATEMENT, 2, (match) => (match[1] ? "type" : "static")),
        ...found(DYNAMIC, 1, () => "dynamic"),
        ...found(ADDRESS, 1, () => "url"),
    ];
}

/** The patterns `text` globs for, leaving out the negated ones, which add nothing. */
function globPatterns(text: string): string[] {
    return Array.from(text.matchAll(GLOB), (match) =>
        Array.from((match[1] ?? "").matchAll(LITERAL), (literal) => literal[1] ?? ""),
    )
        .flat()
        .filter((pattern) => !pattern.startsWith("!"));
}

/** This folder, as a path under `ui/src`. */
const HERE = ["game"];

/** `relative` taken from the folder `base`, under `ui/src`; null when it leaves `ui/src`. */
function join(base: readonly string[], relative: string): string[] | null {
    const parts = [...base];
    for (const part of relative.split("/")) {
        if (part === ".." && parts.length === 0) {
            return null;
        }
        if (part === "..") {
            parts.pop();
        } else if (part !== "" && part !== ".") {
            parts.push(part);
        }
    }
    return parts;
}

/** The folder of the file at `key`, under `ui/src`. */
function folderOf(key: string): string[] {
    return (join(HERE, key) ?? []).slice(0, -1);
}

/** Where `specifier`, taken by the file at `key`, points under `ui/src`; null for a package. */
function target(key: string, specifier: string): string[] | null {
    return specifier.startsWith(".") ? join(folderOf(key), specifier) : null;
}

const inGame = (path: readonly string[] | null) => path?.[0] === HERE[0];
const isIndex = (path: readonly string[]) =>
    inGame(path) && (path.length === 1 || /^index(\.ts)?$/.test(path[1] ?? ""));

/** Whether one glob segment, such as `*` or `{a,b}x`, matches the name `name`. */
function segmentMatches(segment: string, name: string): boolean {
    const source = segment
        .replace(/[.+^$()|\\]/g, "\\$&")
        .replaceAll("*", ".*")
        .replaceAll("?", ".")
        .replace(/\{([^}]*)\}/g, (_, list: string) => `(?:${list.split(",").join("|")})`);
    return new RegExp(`^${source}$`).test(name);
}

/** Whether `pattern`, globbed by the file at `key`, can match a file in the game. */
function globReaches(key: string, pattern: string): boolean {
    if (!pattern.startsWith(".")) {
        return pattern.includes("**") || pattern.includes(HERE[0] ?? "");
    }
    const parts = pattern.split("/");
    const wild = parts.findIndex((part) => /[*?[{]/.test(part));
    const base = join(folderOf(key), (wild < 0 ? parts : parts.slice(0, wild)).join("/"));
    if (base === null || inGame(base)) {
        return true;
    }
    const next = wild < 0 ? undefined : parts[wild];
    return (
        base.length === 0 && next !== undefined && (next === "**" || segmentMatches(next, "game"))
    );
}

/** What the game's own files take from outside it. */
function leaks(files: Readonly<Record<string, string>>): string[] {
    return Object.entries(files)
        .filter(([key]) => inGame(join(HERE, key)))
        .flatMap(([key, text]) => {
            const test = key.endsWith(".test.ts");
            const taken = takes(text)
                .filter(({ specifier }) => !(test && specifier === "vitest"))
                .filter(({ specifier }) => !inGame(target(key, specifier)))
                .map(({ specifier }) => `${key} takes ${specifier}`);
            const globs = !test && /import\.meta\.glob/.test(text) ? [`${key} globs`] : [];
            return [...taken, ...globs];
        });
}

/**
 * What files outside the game take of it, other than its index lazily or as types. A test outside
 * may glob the game's sources, to read them as text as this one does; nothing else may.
 */
function breaches(files: Readonly<Record<string, string>>): string[] {
    return Object.entries(files)
        .filter(([key]) => !inGame(join(HERE, key)))
        .flatMap(([key, text]) => {
            const taken = takes(text)
                .filter(({ specifier }) => inGame(target(key, specifier)))
                .filter(({ specifier, how }) => {
                    const path = target(key, specifier) ?? [];
                    return !isIndex(path) || (how !== "type" && how !== "dynamic");
                })
                .map(({ specifier, how }) => `${key} takes ${specifier} (${how})`);
            const test = /\.test\.tsx?$/.test(key);
            const globs = test
                ? []
                : globPatterns(text)
                      .filter((pattern) => globReaches(key, pattern))
                      .map((pattern) => `${key} globs ${pattern}`);
            return [...taken, ...globs];
        });
}

describe("the game's boundary", () => {
    it("reads the UI's sources, inside the game and out", () => {
        const keys = Object.keys(sources);
        expect(keys.filter((key) => inGame(join(HERE, key))).length).toBeGreaterThan(10);
        expect(keys.filter((key) => !inGame(join(HERE, key))).length).toBeGreaterThan(100);
    });

    it("keeps every import of the game's files relative and inside the game", () => {
        expect(leaks(sources)).toEqual([]);
    });

    it("lets nothing outside take a game file but its index, by import() or import type", () => {
        expect(breaches(sources)).toEqual([]);
    });

    it("catches a game file taking a package or a file of the app, however it is spelt", () => {
        expect(
            leaks({
                "./world.ts": 'import { create } from "zustand";\nimport { x } from "./rng";',
                "./draw.ts": 'import { useStore } from "../store";',
                "./sneaky.ts": 'export { a } from "./inner/../../appearance";',
                "./glob.ts": 'const all = import.meta.glob("../*.ts");',
                "./commented.ts": '/* note */ import { useStore } from "../store";',
                "./inline.ts": 'const a = 1; import x from "../store";',
                "./ignored.ts": 'const m = import(/* @vite-ignore */ "../store");',
                "./options.ts": 'const m = import("../store", { with: {} });',
                "./long.ts": 'const m = import(\n    "../store",\n);',
                "./comments.ts": 'const m = import(/* a *//* b */ "../store");',
                "./address.ts": 'const w = new URL("../worker.ts", import.meta.url);',
                "./fine.test.ts": 'import { it } from "vitest";\nimport { step } from "./world";',
                "./fine.ts": 'const art = new URL("./art.png", import.meta.url);',
            }),
        ).toEqual([
            "./world.ts takes zustand",
            "./draw.ts takes ../store",
            "./sneaky.ts takes ./inner/../../appearance",
            "./glob.ts globs",
            "./commented.ts takes ../store",
            "./inline.ts takes ../store",
            "./ignored.ts takes ../store",
            "./options.ts takes ../store",
            "./long.ts takes ../store",
            "./comments.ts takes ../store",
            "./address.ts takes ../worker.ts",
        ]);
    });

    it("reads a long run of comments, and an unclosed one, in linear time", () => {
        const run = "/**/".repeat(20_000);
        expect(takes(`import(${run}"../store")`)).toEqual([
            { specifier: "../store", how: "dynamic" },
        ]);
        expect(takes(`import(${"/**//**/".repeat(10_000)}`)).toEqual([]);
        expect(takes(`import(/* ${"*".repeat(20_000)}`)).toEqual([]);
        expect(globPatterns(`import.meta.glob${" ".repeat(20_000)}`)).toEqual([]);
    });

    it("catches the app taking a game file other than lazily through the index", () => {
        expect(
            breaches({
                "../components/A.tsx": 'import { theGame } from "../game";',
                "../components/B.tsx": 'import { step } from "../game/world";',
                "../components/C.tsx": 'const w = await import("../game/world");',
                "../D.ts": 'import type { World } from "./game/types";',
                "../components/E.tsx": 'const m = import(/* @vite-ignore */ "../game/world");',
                "../components/F.tsx": 'const m = import("../game/world", { with: {} });',
                "../components/G.tsx": 'const m = import(\n    "../game/world",\n);',
                "../components/H.tsx": '/* lazy */ import { step } from "../game/world";',
                "../I.ts": 'const a = 1; import { theGame } from "./game";',
                "../J.ts": 'const u = new URL("./game/world.ts", import.meta.url);',
                "../K.ts": 'const all = import.meta.glob("./game/*.ts");',
                "../L.ts": 'const all = import.meta.glob(["./**/*.ts", "!./**/*.test.ts"]);',
                "../components/M.tsx": 'const all = import.meta.glob("../*/index.ts");',
                "../components/Fine.tsx":
                    'import type { Game } from "../game";\ntype M = typeof import("../game");\nconst g = import("../game");',
                "../Fine.ts": 'import type { Game } from "./game/index";\nimport "./gameLauncher";',
                "../Fine.test.ts": 'const all = import.meta.glob("./**/*.ts");',
                "../components/Near.tsx": 'const all = import.meta.glob("./*.tsx");',
            }),
        ).toEqual([
            "../components/A.tsx takes ../game (static)",
            "../components/B.tsx takes ../game/world (static)",
            "../components/C.tsx takes ../game/world (dynamic)",
            "../D.ts takes ./game/types (type)",
            "../components/E.tsx takes ../game/world (dynamic)",
            "../components/F.tsx takes ../game/world (dynamic)",
            "../components/G.tsx takes ../game/world (dynamic)",
            "../components/H.tsx takes ../game/world (static)",
            "../I.ts takes ./game (static)",
            "../J.ts takes ./game/world.ts (url)",
            "../K.ts globs ./game/*.ts",
            "../L.ts globs ./**/*.ts",
            "../components/M.tsx globs ../*/index.ts",
        ]);
    });
});
