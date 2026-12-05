import { describe, expect, it } from "vitest";
import { layoutChoices, styleSample, withCurrent } from "./appearanceChoices";
import { wordsFor } from "./wording";

describe("styleSample", () => {
    it("shows each style's own labels, and what sets apart one with the plain words", () => {
        expect(styleSample("colony")).toBe("New brood · Found a colony · 2 sealed");
        expect(styleSample("swarm")).toBe(
            "New task · Add repository · 2 done, with eggs and larvae",
        );
        expect(styleSample("plain")).toBe("New task · Add repository · 2 done");
    });
});

describe("layoutChoices", () => {
    it("says what the classic layout is for in the style's words", () => {
        expect(layoutChoices(wordsFor("colony"))[0]?.[2]).toBe(
            "Dense, with small text: the most spawns in view.",
        );
        expect(layoutChoices(wordsFor("plain")).map(([layout]) => layout)).toEqual([
            "classic",
            "senior",
            "custom",
        ]);
    });
});

describe("withCurrent", () => {
    const sizes: [string, string][] = [
        ["100", "Normal"],
        ["110", "Large"],
    ];

    it("keeps the options as they are when the current value is one of them", () => {
        expect(withCurrent(sizes, "110")).toBe(sizes);
    });

    it("adds a hand-edited value as a choice of its own, said as edited by hand", () => {
        expect(withCurrent(sizes, "112")).toEqual([...sizes, ["112", "112%, by hand"]]);
    });
});
