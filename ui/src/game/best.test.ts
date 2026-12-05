import { afterEach, describe, expect, it, vi } from "vitest";
import { loadBest, saveBest } from "./best";

const KEY = "swarmed.game.best";

/** A storage of `kept`, as `localStorage` is. */
function storage(kept: Map<string, string>) {
    return {
        getItem: (key: string) => kept.get(key) ?? null,
        setItem: (key: string, value: string) => {
            kept.set(key, value);
        },
    };
}

describe("the best score", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("reads 0 for nothing kept or nothing a score", () => {
        const kept = new Map<string, string>();
        vi.stubGlobal("localStorage", storage(kept));
        expect(loadBest()).toBe(0);
        for (const value of ["", "lots", "-40", "NaN", "Infinity"]) {
            kept.set(KEY, value);
            expect(loadBest(), value).toBe(0);
        }
        kept.set(KEY, "1234.7");
        expect(loadBest()).toBe(1234);
    });

    it("never lowers a best another window kept since", () => {
        const kept = new Map([[KEY, "500"]]);
        vi.stubGlobal("localStorage", storage(kept));
        saveBest(300);
        expect(kept.get(KEY)).toBe("500");
        saveBest(820.5);
        expect(kept.get(KEY)).toBe("820");
        expect(loadBest()).toBe(820);
    });

    it("plays on without storage, or with storage that refuses", () => {
        const refusing = {
            getItem: () => {
                throw new Error("denied");
            },
            setItem: () => {
                throw new Error("full");
            },
        };
        vi.stubGlobal("localStorage", refusing);
        expect(loadBest()).toBe(0);
        expect(() => saveBest(100)).not.toThrow();
        vi.stubGlobal("localStorage", undefined);
        expect(loadBest()).toBe(0);
        expect(() => saveBest(100)).not.toThrow();
    });
});
