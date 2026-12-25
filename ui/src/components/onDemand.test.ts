import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { LINK_UP, type LinkStanding } from "../api/client";
import { useStore } from "../store";
import { OnDemand } from "./onDemand";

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

const DOWN: LinkStanding = { up: false, kind: "offline", since: 0, trying: false };

/** Code whose every load is ended by the test, in its order. */
function code() {
    const loads: { done(code: string): void; fail(error: Error): void }[] = [];
    const load = () =>
        new Promise<string>((done, fail) => {
            loads.push({ done, fail });
        });
    const piece = new OnDemand(load);
    return {
        piece,
        loads,
        /** Ends the load under way, and waits for what comes of it. */
        end: async (how: "loaded" | "failed") => {
            const under = loads.at(-1);
            if (how === "loaded") {
                under?.done("code");
            } else {
                under?.fail(new Error("404"));
            }
            await settled();
        },
    };
}

/** Lets all that waits for nothing but its turn have it. */
const settled = () => new Promise((done) => setTimeout(done));

const stands = async (link: LinkStanding) => {
    useStore.setState({ link });
    await settled();
};

describe("code loaded on demand", () => {
    beforeEach(() => stands(LINK_UP));
    afterEach(() => stands(LINK_UP));

    it("is loaded once for all who ask, and stays", async () => {
        const { piece, loads, end } = code();
        void piece.tryNow();
        const asked = piece.tryNow();
        await settled();
        expect(piece.read()).toEqual({ code: null, missing: false, trying: true });
        await end("loaded");
        await asked;
        await piece.tryNow();
        expect(piece.read()).toEqual({ code: "code", missing: false, trying: false });
        expect(loads).toHaveLength(1);
    });

    it("stays missing while it is tried again, until it is loaded", async () => {
        const { piece, end } = code();
        const said: string[] = [];
        const stop = piece.follow(() => {
            const { missing, trying } = piece.read();
            said.push(`${missing ? "missing" : "held"}${trying ? ", trying" : ""}`);
        });
        for (const how of ["failed", "failed", "loaded"] as const) {
            void piece.tryNow();
            await settled();
            await end(how);
        }
        stop();
        expect(said).toEqual([
            "held, trying",
            "missing",
            "missing, trying",
            "missing",
            "missing, trying",
            "held",
        ]);
    });

    it("is tried once each time the link comes up, while someone shows that it is missing", async () => {
        const { piece, loads, end } = code();
        void piece.tryNow();
        await settled();
        await end("failed");
        const stops = [piece.follow(() => undefined), piece.follow(() => undefined)];
        await stands(DOWN);
        expect(loads).toHaveLength(1);
        await stands(LINK_UP);
        expect(loads).toHaveLength(2);
        await end("failed");
        expect(loads).toHaveLength(2);
        stops[0]?.();
        await stands(DOWN);
        await stands(LINK_UP);
        expect(loads).toHaveLength(3);
        await end("failed");
        stops[1]?.();
        await stands(DOWN);
        await stands(LINK_UP);
        expect(loads).toHaveLength(3);
    });

    it("is tried once more when the link came up during a try that then failed", async () => {
        const { piece, loads, end } = code();
        await stands(DOWN);
        const first = piece.tryNow();
        await settled();
        await stands(LINK_UP);
        expect(loads).toHaveLength(1);
        await end("failed");
        expect(loads).toHaveLength(2);
        await end("loaded");
        // Whoever waited for the first try has the code of the second.
        await first;
        expect(piece.read().code).toBe("code");
    });

    it("is not asked for again once it is there", async () => {
        const { piece, loads, end } = code();
        const stop = piece.follow(() => undefined);
        void piece.tryNow();
        await settled();
        await end("loaded");
        await stands(DOWN);
        await stands(LINK_UP);
        stop();
        expect(loads).toHaveLength(1);
    });
});
