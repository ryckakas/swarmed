import { describe, expect, it } from "vitest";

// The UI's sources as text. Vite leaves the file globbing out of what it globs, so this file's
// fixtures, written in the very spellings it must catch, are not read as sources.
const sources = import.meta.glob<string>("../**/*.{ts,tsx}", {
    query: "?raw",
    import: "default",
    eager: true,
});

/** The one file that uses React's `lazy`, and gives a part that cannot be loaded its stand-in. */
const LAZY_PART = "./lazyPart.ts";

/** What a file takes from React by name, as a value or as a type. */
const FROM_REACT = /\b(?:import|export)\b([^"';]*)\bfrom\s*["']react["']/g;

/** Whether `text` takes React's `lazy`, by its name or from the whole of React. */
function takesLazy(text: string): boolean {
    const named = Array.from(text.matchAll(FROM_REACT), (match) => match[1] ?? "");
    return named.some((names) => /\blazy\b/.test(names)) || /\.\s*lazy\b/.test(text);
}

/** The files among `files` that load a part on demand by themselves. */
function strays(files: Readonly<Record<string, string>>): string[] {
    return Object.keys(files).filter((key) => key !== LAZY_PART && takesLazy(files[key] ?? ""));
}

describe("a part loaded on demand", () => {
    it("goes through lazyPart in every file of the UI, which alone uses React's lazy", () => {
        expect(Object.keys(sources).length).toBeGreaterThan(100);
        expect(takesLazy(sources[LAZY_PART] ?? "")).toBe(true);
        expect(strays(sources)).toEqual([]);
    });

    it("is caught however the file takes lazy", () => {
        expect(
            strays({
                "./A.tsx": 'import { lazy } from "react";',
                "./B.tsx": "import {\n    type FC,\n    lazy as onDemand,\n} from 'react';",
                "./C.tsx": 'import React, { lazy, useState } from "react";',
                "./D.tsx": 'import * as React from "react";\nconst P = React.lazy(load);',
                "../e.ts": 'export { lazy } from "react";',
                "../f.ts": 'const { default: P } = (await import("react")).lazy(load);',
                "./lazyPart.ts": 'import { lazy } from "react";',
                "./Fine.tsx":
                    'import { type LazyExoticComponent, Suspense } from "react";\n// A lazy part.',
                "../fine.ts": 'import { lazy } from "./other";\nimport { useState } from "react";',
            }),
        ).toEqual(["./A.tsx", "./B.tsx", "./C.tsx", "./D.tsx", "../e.ts", "../f.ts"]);
    });
});
