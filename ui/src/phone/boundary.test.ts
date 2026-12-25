import { describe, expect, it } from "vitest";

// The UI's sources as text, keyed by their path from this folder. Vite leaves the file globbing
// out of what it globs, so this file's own fixtures are not read as breaches.
const sources = import.meta.glob<string>("../**/*.{ts,tsx}", {
    query: "?raw",
    import: "default",
    eager: true,
});

type Sources = Readonly<Record<string, string>>;

/** The one file that may name this folder, to load it once it is shown. */
const LOADER = "../components/Screens.tsx";

/** A written-out path relative to its file, with the `import(` before it if it has one. */
const RELATIVE = /(\bimport\s*\(\s*)?["'`](\.{1,2}(?:\/[^"'`\n]*)?)["'`]/g;

/**
 * What reaches a host by itself, past `Api` and `RemoteLink`, or makes up its own mind of whether
 * there is a network: how the link stands is `state.link`'s to say.
 */
const REACHES =
    /@tauri-apps|\bfetch\s*\(|\bonLine\b|\b(?:WebSocket|EventSource|XMLHttpRequest|sendBeacon)\b/;

/** Where `specifier`, written in the file at `key`, points, under `ui/src`. */
function target(key: string, specifier: string): string {
    return new URL(specifier, new URL(key, "file:///src/phone/")).pathname;
}

const inPhone = (key: string) => key.startsWith("./");
const isTest = (key: string) => /\.test\.tsx?$/.test(key);

/**
 * What files outside this folder name of it, in whichever way: an import, an erased
 * `import type`, a `new URL(…)` or a glob; but for the loader's `import()`. A test, which no
 * window loads, may. A glob over all folders is the game's boundary's to catch.
 */
function breaches(files: Sources): string[] {
    return Object.entries(files)
        .filter(([key]) => !(inPhone(key) || isTest(key)))
        .flatMap(([key, text]) =>
            Array.from(text.matchAll(RELATIVE), ([, lazily, specifier = ""]) => ({
                lazily: lazily !== undefined,
                specifier,
            }))
                .filter(({ specifier }) => /^\/src\/phone(\/|$)/.test(target(key, specifier)))
                .filter(({ lazily }) => !(lazily && key === LOADER))
                .map(({ specifier }) => `${key} names ${specifier}`),
        );
}

/** The files of this folder that reach a host other than through `Api` and `RemoteLink`. */
function reaching(files: Sources): string[] {
    return Object.entries(files)
        .filter(([key, text]) => inPhone(key) && !isTest(key) && REACHES.test(text))
        .map(([key]) => key);
}

describe("the phone screens' boundary", () => {
    it("reads the UI's sources, inside the folder and out", () => {
        const keys = Object.keys(sources);
        expect(keys.filter(inPhone).length).toBeGreaterThan(8);
        expect(keys.filter((key) => !inPhone(key)).length).toBeGreaterThan(100);
        expect(sources[LOADER]).toContain('import("../phone")');
    });

    it("lets a wide window load none of it: one file names it, and only by import()", () => {
        expect(breaches(sources)).toEqual([]);
    });

    it("reaches the Mac through Api and RemoteLink alone, as in an Android app it must", () => {
        expect(reaching(sources)).toEqual([]);
    });

    it("catches a file naming it, however it is spelt", () => {
        expect(
            breaches({
                "../components/A.tsx": 'import { PhoneScreens } from "../phone";',
                "../components/B.tsx": 'import type { Tab } from "../phone/tabs";',
                "../components/C.tsx": 'const later = import("../phone");',
                "../components/Screens.tsx":
                    'import { Top } from "../phone/Top";\nconst p = import(\n    "../phone",\n);',
                "../D.ts": 'const u = new URL("./phone/visible.ts", import.meta.url);',
                "../E.ts": 'const all = import.meta.glob("./phone/*.ts");',
                "../game/F.ts": 'export * from "./../phone";',
                "../Fine.ts": 'import { suitsPhoneScreens } from "./phoneScreens";',
                "../Fine.test.ts": 'vi.mock("./phone");',
                "./tabs.tsx": 'import { TaskList } from "./TaskList";',
            }),
        ).toEqual([
            "../components/A.tsx names ../phone",
            "../components/B.tsx names ../phone/tabs",
            "../components/C.tsx names ../phone",
            "../components/Screens.tsx names ../phone/Top",
            "../D.ts names ./phone/visible.ts",
            "../E.ts names ./phone/*.ts",
            "../game/F.ts names ./../phone",
        ]);
    });

    it("catches a phone screen that asks a host by itself", () => {
        expect(
            reaching({
                "./A.tsx": 'await fetch("/api/projects");',
                "./B.tsx": "const live = new WebSocket(address);",
                "./C.tsx": 'import { invoke } from "@tauri-apps/api/core";',
                "./D.tsx": "const away = !navigator.onLine;",
                "./Fine.tsx": "await refetched(api);",
                "../remote.ts": 'await fetch("/api");',
            }),
        ).toEqual(["./A.tsx", "./B.tsx", "./C.tsx", "./D.tsx"]);
    });
});
