import { type ComponentType, createElement, Suspense } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { prerender } from "react-dom/static";
import { describe, expect, it } from "vitest";
import { useStore } from "../store";
import { lazyPart, type MissingPart } from "./lazyPart";
import { ReloadOffer } from "./ReloadOffer";

/** The terminal's own stand-in, in its room. */
const Missing = (part: MissingPart) =>
    createElement(
        "div",
        { className: "terminal-box" },
        createElement(ReloadOffer, { said: "The terminal could not be loaded.", ...part }),
    );

type Named = ComponentType<{ name: string }>;

/** What `Part` is once its load is over, well or not; rejects with an error nothing caught. */
async function drawnPart(Part: Named): Promise<string> {
    const part = createElement(Part, { name: "shell" });
    const { prelude } = await prerender(part, { onError: () => undefined });
    return new Response(prelude).text();
}

const drawn = (load: () => Promise<Named>) => drawnPart(lazyPart(load, Missing));

const gone = () => Promise.reject(new Error("404"));

describe("lazyPart", () => {
    it("draws the part once it is loaded", async () => {
        const load = async (): Promise<Named> => (props) => createElement("p", null, props.name);
        expect(await drawn(load)).toBe("<p>shell</p>");
    });

    it("says in the part's room that it could not be loaded, and offers both ways on", async () => {
        const html = await drawn(gone);
        expect(html).toMatch(/^<div class="terminal-box">/);
        expect(html).toContain("The terminal could not be loaded.");
        expect(html).toMatch(/<button[^>]*data-trying="false"[^>]*><span>Try again<\/span>/);
        expect(html).toMatch(/<button[^>]*>Reload<\/button>/);
        expect(html).not.toContain("loses");
    });

    it("is the part, for all who show it, once a later try loaded it", async () => {
        const loads = [
            gone,
            gone,
            async (): Promise<Named> =>
                ({ name }) =>
                    name,
        ];
        const given: MissingPart[] = [];
        const Part = lazyPart<{ name: string }>(
            () => (loads.shift() ?? gone)(),
            (part) => {
                given.push(part);
                return part.trying ? "trying" : "missing";
            },
        );
        const tryAgain = () => given.at(-1)?.onTry();
        expect(await drawnPart(Part)).toBe("missing");
        // Its room is not empty while it is tried.
        tryAgain();
        expect(await drawnPart(Part)).toBe("trying");
        expect(await drawnPart(Part)).toBe("missing");
        await tryAgain();
        expect(await drawnPart(Part)).toBe("shell");
        expect(loads).toEqual([]);
    });

    it("says what Reload loses while something is unsent", async () => {
        const initial = useStore.getInitialState();
        const before = initial.compactKeeps;
        // A store drawn on the server is its initial state.
        initial.compactKeeps = { 4: "the plan" };
        try {
            const html = await drawn(gone);
            expect(html).toContain("Reloading now loses what you typed and have not sent.");
        } finally {
            initial.compactKeeps = before;
        }
    });

    it("leaves an error in a loaded part an error", async () => {
        const load = async () => () => {
            throw new Error("broken");
        };
        await expect(drawn(load)).rejects.toThrow("broken");
    });

    it("holds the fallback's room until it is loaded", () => {
        const Part = lazyPart<object>(() => new Promise(() => undefined), Missing);
        const fallback = createElement("div", { className: "terminal-box" });
        const html = renderToStaticMarkup(
            createElement(Suspense, { fallback }, createElement(Part)),
        );
        expect(html).toContain('<div class="terminal-box"></div>');
    });
});
