import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Project } from "../api/types";
import { useKept } from "../keptNotes";
import { type Draft, NO_DRAFT } from "../sending";
import { useStore } from "../store";
import { UpdatedNotice } from "./UpdatedNotice";

/** A repository with session 4 in it, called `title`. */
const titled = (title: string) =>
    [{ name: "shop", tasks: [{ id: 9, sessions: [{ id: 4, title }] }] }] as unknown as Project[];

/** The notice with the store as given: drawn on the server, a store is its initial state. */
function drawn(
    uiNewer: boolean,
    compactKeeps: Record<number, string>,
    projects: Project[] = [],
): string {
    const initial = useStore.getInitialState();
    const before = {
        uiNewer: initial.uiNewer,
        compactKeeps: initial.compactKeeps,
        projects: initial.projects,
    };
    Object.assign(initial, { uiNewer, compactKeeps, projects });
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

    it("says where, and only that something is where nothing has a title", () => {
        expect(drawn(true, { 4: "the plan" }, titled("Fix <the> login"))).toContain(
            "once what you typed in “Fix &lt;the&gt; login” is sent or cleared.",
        );
        expect(drawn(true, { 4: "the plan" }, titled(""))).toContain(
            "once what you typed is sent or cleared.",
        );
    });

    it("says what Reload loses where the phone app keeps text: the photos, or nothing", () => {
        const [initial, kept] = [useStore.getInitialState(), useKept.getInitialState()];
        const before = { drafts: initial.drafts, selectedSessionId: initial.selectedSessionId };
        const image = { key: "k" } as unknown as Draft["images"][number];
        const words = { ...NO_DRAFT, text: "half" };
        kept.keeps = true;
        try {
            initial.drafts = { 4: words };
            expect(drawn(true, {})).toBe("");
            initial.selectedSessionId = 4;
            expect(drawn(true, {})).toContain("sent or cleared. Reloading now keeps it.");
            initial.drafts = { 4: { ...words, images: [image] } };
            expect(drawn(true, {})).toContain("sent or cleared. Reloading now loses the photos.");
            expect(drawn(true, { 4: "the plan" })).toContain("Reloading now loses it.");
        } finally {
            Object.assign(initial, before);
            kept.keeps = false;
        }
    });

    it("says nothing with nothing unsent, as the page then loads, or with no newer UI", () => {
        expect(drawn(true, {})).toBe("");
        expect(drawn(false, { 4: "the plan" })).toBe("");
    });
});
