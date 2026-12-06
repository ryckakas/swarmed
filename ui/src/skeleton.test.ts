import { describe, expect, it } from "vitest";
import { skeletonWidth } from "./skeleton";

describe("skeletonWidth", () => {
    it("draws rows a step apart, in turn, so that a list of them reads as rows of words", () => {
        const widths = [0, 1, 2, 3].map((at) => skeletonWidth(at, 50, 8));
        expect(widths).toEqual(["50%", "58%", "66%", "50%"]);
    });

    it("draws in the unit asked for", () => {
        expect(skeletonWidth(1, 4, 1, "ch")).toBe("5ch");
    });
});
