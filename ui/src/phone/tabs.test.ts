import { describe, expect, it } from "vitest";
import { TABS, tabShown } from "./tabs";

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

    it("has a name of its own for each tab", () => {
        expect(new Set(TABS.map((tab) => tab.id)).size).toBe(TABS.length);
    });
});
