import { describe, expect, it } from "vitest";
import { seeded } from "./rng";
import { HUD, SCREEN, WAVE } from "./tuning";
import { levelPlan, spawnQueue, waveCounts, waveGroups, waveSize } from "./waves";

describe("waves", () => {
    it("grow wave on wave and level on level", () => {
        const levels = [1, 2, 3, 4, 7];
        const sizes = levels.map((level) =>
            Array.from({ length: WAVE.perLevel }, (_, index) => waveSize(level, index + 1)),
        );
        for (const waves of sizes) {
            expect(waves).toEqual([...waves].sort((a, b) => a - b));
            expect(new Set(waves).size).toBe(waves.length);
        }
        const firsts = levels.map((level) => waveSize(level, 1));
        expect(firsts).toEqual([...firsts].sort((a, b) => a - b));
        expect(waveSize(1, 1)).toBe(9);
        expect(waveSize(2, 3)).toBe(19);
    });

    it("end each level with the boss, after its waves", () => {
        for (const level of [1, 2, 3, 6]) {
            const plan = levelPlan(level);
            expect(plan).toHaveLength(WAVE.perLevel + 1);
            expect(plan.at(-1)).toEqual({ kind: "boss", level });
            expect(plan.slice(0, -1).every((entry) => entry.kind === "wave")).toBe(true);
        }
    });

    it("bring carapaces only from level 2, and keep every count to the wave's size", () => {
        for (let wave = 1; wave <= WAVE.perLevel; wave += 1) {
            expect(waveCounts(1, wave).carapace).toBe(0);
        }
        expect(waveCounts(2, 1).carapace).toBeGreaterThan(0);
        for (const level of [1, 2, 5]) {
            for (let wave = 1; wave <= WAVE.perLevel; wave += 1) {
                const counts = waveCounts(level, wave);
                expect(counts.skitter + counts.spitter + counts.carapace).toBe(
                    waveSize(level, wave),
                );
                expect(counts.skitter).toBeGreaterThan(0);
            }
        }
    });

    it("move to tougher kinds level on level", () => {
        const tough = (level: number) => {
            const counts = waveCounts(level, 2);
            return (counts.spitter + counts.carapace) / waveSize(level, 2);
        };
        expect(tough(2)).toBeGreaterThan(tough(1));
        expect(tough(4)).toBeGreaterThan(tough(2));
    });

    it("enter in groups of one kind, the kinds taking turns", () => {
        const groups = waveGroups({ skitter: 12, spitter: 4, carapace: 2 });
        expect(groups.map((group) => group.kind)).toEqual([
            "skitter",
            "spitter",
            "carapace",
            "skitter",
            "skitter",
        ]);
        expect(groups.every((group) => group.size <= WAVE.groupSize)).toBe(true);
    });

    it("send every one of a wave from off the right edge, inside the play area", () => {
        const counts = waveCounts(3, 4);
        const queue = spawnQueue(counts, seeded(7));
        expect(queue).toHaveLength(waveSize(3, 4));
        for (const spawn of queue) {
            expect(spawn.x).toBeGreaterThanOrEqual(SCREEN.width);
            expect(spawn.y).toBeGreaterThanOrEqual(HUD.height);
            expect(spawn.y).toBeLessThan(SCREEN.height);
            expect(spawn.at).toBeGreaterThan(0);
        }
    });
});
