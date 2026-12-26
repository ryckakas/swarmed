import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { sampleProjects } from "../api/mock";
import type { Project } from "../api/types";
import { useStore } from "../store";
import { wordsFor } from "../wording";
import { TABS, TabBar, tabShown } from "./tabs";

describe("tabShown", () => {
    it("is the tab of that name", () => {
        for (const tab of TABS) {
            expect(tabShown(tab.id)).toBe(tab);
        }
    });

    it("is home for none chosen, and for one that is not there", () => {
        expect(tabShown(null)).toBe(TABS[0]);
        expect(tabShown("a tab that went")).toBe(TABS[0]);
    });

    it("opens on what waits for the user", () => {
        expect(tabShown(null).id).toBe("waiting");
    });

    it("has a name of its own for each tab", () => {
        expect(new Set(TABS.map((tab) => tab.id)).size).toBe(TABS.length);
    });
});

describe("TabBar", () => {
    // A store drawn on the server is its initial state.
    const initial = useStore.getInitialState();
    const before = { ...initial };
    const drawn = (projects: Project[]) => {
        initial.projects = projects;
        return renderToStaticMarkup(createElement(TabBar, { shown: tabShown(null) }));
    };
    beforeEach(() => {
        initial.snoozeNow = Date.now();
    });
    afterEach(() => {
        Object.assign(initial, before);
    });

    it("has the number of sessions that need the user on the tab that lists them, in words too", () => {
        const [waiting = "", ...others] = drawn(sampleProjects()).split("<button").slice(1);
        expect(waiting).toContain('class="phone-tab-number" aria-hidden="true">1<');
        expect(waiting).toContain(wordsFor("swarm").needYou(1));
        expect(others.join()).not.toContain("phone-tab-number");
    });

    it("stands in SafePresses, as it comes back where a button was while the keyboard was open", () => {
        expect(drawn([])).toMatch(/<nav[^>]*><div class="request-safe"><button/);
    });

    it("has none where nothing needs them", () => {
        expect(drawn([])).not.toContain("phone-tab-number");
    });

    it("says on New that something is being started, whatever tab shows", () => {
        expect(drawn([])).not.toContain("starting something");
        initial.creating = { storefront: "" };
        const tabs = drawn([]).split("<button").slice(1);
        expect(tabs.map((tab) => tab.includes("starting something"))).toEqual(
            TABS.map(({ id }) => id === "new"),
        );
    });
});
