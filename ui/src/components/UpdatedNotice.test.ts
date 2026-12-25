import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { useStore } from "../store";
import { UpdatedNotice } from "./UpdatedNotice";

/** The notice with the store as given: drawn on the server, a store is its initial state. */
function drawn(uiNewer: boolean, compactKeeps: Record<number, string>): string {
    const initial = useStore.getInitialState();
    const before = { uiNewer: initial.uiNewer, compactKeeps: initial.compactKeeps };
    Object.assign(initial, { uiNewer, compactKeeps });
    try {
        return renderToStaticMarkup(createElement(UpdatedNotice));
    } finally {
        Object.assign(initial, before);
    }
}

describe("UpdatedNotice", () => {
    it("says that the page waits, and offers Reload, while something is unsent", () => {
        const html = drawn(true, { 4: "the plan" });
        expect(html).toContain("Swarmed was updated.");
        expect(html).toContain("Reloading now loses it.");
        expect(html).toMatch(/<button[^>]*>Reload<\/button>/);
    });

    it("says nothing with nothing unsent, as the page then loads, or with no newer UI", () => {
        expect(drawn(true, {})).toBe("");
        expect(drawn(false, { 4: "the plan" })).toBe("");
    });
});
