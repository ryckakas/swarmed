import { describe, expect, it } from "vitest";
import { cutShort } from "./useCutShort";

describe("whether folded text leaves some of it out", () => {
    it("does when it is drawn taller than the lines it is given", () => {
        expect(cutShort(120, 54)).toBe(true);
    });

    it("does not when it fits them", () => {
        expect(cutShort(36, 54)).toBe(false);
        expect(cutShort(54, 54)).toBe(false);
    });

    it("lets a pixel of rounding pass", () => {
        expect(cutShort(55, 54)).toBe(false);
        expect(cutShort(56, 54)).toBe(true);
    });
});
