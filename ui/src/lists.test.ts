import { describe, expect, it } from "vitest";
import { markerDigits } from "./lists";

describe("markerDigits", () => {
    it("counts the characters of the widest number a list shows", () => {
        expect(markerDigits(1, 9)).toBe(1);
        expect(markerDigits(1, 10)).toBe(2);
        expect(markerDigits(19, 4)).toBe(2);
        expect(markerDigits(95, 10)).toBe(3);
        expect(markerDigits(1, 1000)).toBe(4);
    });

    it("keeps room for a wide start and for an empty list", () => {
        expect(markerDigits(100, 1)).toBe(3);
        expect(markerDigits(-3, 2)).toBe(2);
        expect(markerDigits(1, 0)).toBe(1);
    });
});
