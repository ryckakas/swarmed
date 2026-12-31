import { describe, expect, it } from "vitest";
import { awakeAs, awakeOf } from "./awake";

describe("when this Mac is kept awake", () => {
    it("is one choice, kept as two settings of which one is on at most", () => {
        for (const awake of ["off", "working", "running"] as const) {
            const kept = awakeAs(awake);
            expect(awakeOf(kept)).toBe(awake);
            expect(Object.values(kept).filter((on) => on)).toHaveLength(awake === "off" ? 0 : 1);
        }
    });

    it("is as long as Swarmed runs where the file has both on, as the core has it", () => {
        expect(awakeOf({ keep_awake: true, keep_awake_while_working: true })).toBe("running");
    });
});
