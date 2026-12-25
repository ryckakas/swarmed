import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Project } from "../api/types";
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

    it("says nothing with nothing unsent, as the page then loads, or with no newer UI", () => {
        expect(drawn(true, {})).toBe("");
        expect(drawn(false, { 4: "the plan" })).toBe("");
    });
});
