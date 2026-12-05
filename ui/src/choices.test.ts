import { describe, expect, it } from "vitest";
import { steppedChoice } from "./choices";

describe("steppedChoice", () => {
    const sizes = ["small", "normal", "large"];

    it("steps forward with right and down, and back with left and up", () => {
        expect(steppedChoice(sizes, "normal", "ArrowRight")).toBe("large");
        expect(steppedChoice(sizes, "normal", "ArrowDown")).toBe("large");
        expect(steppedChoice(sizes, "normal", "ArrowLeft")).toBe("small");
        expect(steppedChoice(sizes, "normal", "ArrowUp")).toBe("small");
    });

    it("wraps round at either end", () => {
        expect(steppedChoice(sizes, "large", "ArrowRight")).toBe("small");
        expect(steppedChoice(sizes, "small", "ArrowLeft")).toBe("large");
    });

    it("goes to the ends with Home and End", () => {
        expect(steppedChoice(sizes, "normal", "Home")).toBe("small");
        expect(steppedChoice(sizes, "normal", "End")).toBe("large");
    });

    it("starts at an end from a value not in the group", () => {
        expect(steppedChoice(sizes, "huge", "ArrowRight")).toBe("small");
        expect(steppedChoice(sizes, "huge", "ArrowLeft")).toBe("large");
    });

    it("leaves other keys and an empty group alone", () => {
        expect(steppedChoice(sizes, "normal", "Enter")).toBeNull();
        expect(steppedChoice(sizes, "normal", "a")).toBeNull();
        expect(steppedChoice([], "normal", "ArrowRight")).toBeNull();
    });
});
