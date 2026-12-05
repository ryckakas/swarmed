import { describe, expect, it } from "vitest";

// The UI's sources as text, keyed by their path from this folder: `./world.ts` inside the game,
// `../components/NewTask.tsx` outside it.
const sources = import.meta.glob<string>("../**/*.{ts,tsx}", {
    query: "?raw",
    import: "default",
    eager: true,
});

/** How a file takes another: a plain import or export, an erased `import type`, or `import()`. */
type How = "static" | "type" | "dynamic";

interface Taken {
    specifier: string;
    how: How;
}

/** A statement that imports or re-exports, its `type` word, and what it names. */
const STATEMENT = /^\s*(?:import|export)\s+(type\s+)?(?:[^"';]*?\s+from\s+)?["']([^"']+)["']/gm;

/** A dynamic import of a written-out path. */
const DYNAMIC = /\bimport\s*\(\s*["'`]([^"'`]+)["'`]\s*\)/g;

/** Every file `text` takes, and how. */
function takes(text: string): Taken[] {
    const statements = Array.from(text.matchAll(STATEMENT), (match) => ({
        specifier: match[2] ?? "",
        how: (match[1] ? "type" : "static") as How,
    }));
    const dynamic = Array.from(text.matchAll(DYNAMIC), (match) => ({
        specifier: match[1] ?? "",
        how: "dynamic" as How,
    }));
    return [...statements, ...dynamic];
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

/** Where `specifier`, taken by the file at `key`, points under `ui/src`; null for a package. */
function target(key: string, specifier: string): string[] | null {
    if (!specifier.startsWith(".")) {
        return null;
    }
    const file = join(HERE, key) ?? [];
    return join(file.slice(0, -1), specifier);
}

const inGame = (path: readonly string[] | null) => path?.[0] === HERE[0];
const isIndex = (path: readonly string[]) =>
    inGame(path) && (path.length === 1 || /^index(\.ts)?$/.test(path[1] ?? ""));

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

/** What files outside the game take of it, other than its index lazily or as types. */
function breaches(files: Readonly<Record<string, string>>): string[] {
    return Object.entries(files)
        .filter(([key]) => !inGame(join(HERE, key)))
        .flatMap(([key, text]) =>
            takes(text)
                .filter(({ specifier }) => inGame(target(key, specifier)))
                .filter(({ specifier, how }) => {
                    const path = target(key, specifier) ?? [];
                    return !isIndex(path) || how === "static";
                })
                .map(({ specifier, how }) => `${key} takes ${specifier} (${how})`),
        );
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

    it("catches a game file taking a package or a file of the app", () => {
        expect(
            leaks({
                "./world.ts": 'import { create } from "zustand";\nimport { x } from "./rng";',
                "./draw.ts": 'import { useStore } from "../store";',
                "./sneaky.ts": 'export { a } from "./inner/../../appearance";',
                "./glob.ts": 'const all = import.meta.glob("../*.ts");',
                "./fine.test.ts": 'import { it } from "vitest";\nimport { step } from "./world";',
            }),
        ).toEqual([
            "./world.ts takes zustand",
            "./draw.ts takes ../store",
            "./sneaky.ts takes ./inner/../../appearance",
            "./glob.ts globs",
        ]);
    });

    it("catches the app taking a game file other than lazily through the index", () => {
        expect(
            breaches({
                "../components/A.tsx": 'import { theGame } from "../game";',
                "../components/B.tsx": 'import { step } from "../game/world";',
                "../components/C.tsx": 'const w = await import("../game/world");',
                "../D.ts": 'import type { World } from "./game/types";',
                "../components/Fine.tsx":
                    'import type { Game } from "../game";\nconst g = import("../game");',
                "../Fine.ts": 'import type { Game } from "./game/index";\nimport "./gameLauncher";',
            }),
        ).toEqual([
            "../components/A.tsx takes ../game (static)",
            "../components/B.tsx takes ../game/world (static)",
            "../components/C.tsx takes ../game/world (dynamic)",
            "../D.ts takes ./game/types (type)",
        ]);
    });
});
