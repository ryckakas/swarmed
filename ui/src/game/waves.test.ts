import { describe, expect, it } from "vitest";
import { groupOf, rankOf } from "./enemies";
import { seeded } from "./rng";
import { HUD, HUSK, MIST, MIX, RANK, SCREEN, WAVE } from "./tuning";
import type { EnemyKind } from "./types";
import {
    huskLine,
    husksFor,
    KINDS,
    levelPlan,
    mistLine,
    mistsFor,
    spawnQueue,
    type WaveEntry,
    waveCounts,
    waveGroups,
    waveSize,
} from "./waves";

/** Wave `wave` of `level`, as the plan has it. */
function entry(level: number, wave: number): WaveEntry {
    return { kind: "wave", level, wave, counts: waveCounts(level, wave) };
}

/** Counts of every kind, none but those given. */
function counts(some: Partial<Record<EnemyKind, number>>): Record<EnemyKind, number> {
    return { mite: 0, skitter: 0, spitter: 0, carapace: 0, stinger: 0, hatcher: 0, ...some };
}

const sum = (all: Record<EnemyKind, number>) => KINDS.reduce((total, kind) => total + all[kind], 0);

/** Calls `check` with the counts of every wave of each of `levels`. */
function everyWave(
    levels: readonly number[],
    check: (all: Record<EnemyKind, number>, level: number, wave: number) => void,
): void {
    for (const level of levels) {
        for (let wave = 1; wave <= WAVE.perLevel; wave += 1) {
            check(waveCounts(level, wave), level, wave);
        }
    }
}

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
        expect(waveSize(1, 1)).toBe(13);
        expect(waveSize(2, 3)).toBe(31);
        expect(waveSize(3, 1)).toBe(29);
    });

    it("ease in over the first levels, with no spitters in the first wave", () => {
        const formula = (level: number, wave: number) =>
            WAVE.base + WAVE.perWaveSize * wave + WAVE.perLevelSize * (level - 1);
        const eased = [1, 2, 3, 4, 7].map((level) => formula(level, 1) - waveSize(level, 1));
        expect(eased).toEqual([2 * WAVE.ease, WAVE.ease, 0, 0, 0]);
        expect(waveCounts(1, 1).spitter).toBe(0);
        expect(waveCounts(1, WAVE.perLevel).spitter).toBeGreaterThan(0);
    });

    it("are mostly the swarm's many, mites and skitters, from the first level on", () => {
        everyWave([1, 2, 3, 5, 9], (all) => {
            expect((all.mite + all.skitter) / sum(all)).toBeGreaterThan(0.6);
            expect(all.mite).toBeGreaterThan(0);
        });
        const first = waveCounts(1, 1);
        expect(first.mite).toBe(Math.floor((first.mite + first.skitter) * MIX.mites));
    });

    it("end each level with the boss, after its waves", () => {
        for (const level of [1, 2, 3, 6]) {
            const plan = levelPlan(level);
            expect(plan).toHaveLength(WAVE.perLevel + 1);
            expect(plan.at(-1)).toEqual({ kind: "boss", level });
            expect(plan.slice(0, -1).every((entry) => entry.kind === "wave")).toBe(true);
        }
    });

    it("bring each tough kind only from its level, and keep every count to the wave's size", () => {
        const from: [EnemyKind, number][] = [
            ["spitter", 1],
            ["carapace", 2],
            ["stinger", 3],
            ["hatcher", 4],
        ];
        for (const [kind, level] of from) {
            everyWave([level - 1], (all) => expect(all[kind], kind).toBe(0));
            expect(waveCounts(level, WAVE.perLevel)[kind], kind).toBeGreaterThan(0);
        }
        everyWave([1, 2, 5, 9], (all, level, wave) => {
            expect(sum(all)).toBe(waveSize(level, wave));
            expect(all.skitter).toBeGreaterThan(0);
        });
    });

    it("move to tougher kinds level on level", () => {
        const tough = (level: number) => {
            const all = waveCounts(level, 2);
            return (all.spitter + all.carapace + all.stinger + all.hatcher) / waveSize(level, 2);
        };
        expect(tough(2)).toBeGreaterThan(tough(1));
        expect(tough(4)).toBeGreaterThan(tough(2));
    });

    it("enter in groups of one kind, the kinds taking turns, mites in the biggest", () => {
        const groups = waveGroups(counts({ mite: 20, skitter: 12, spitter: 4, carapace: 2 }));
        expect(groups.map((group) => group.kind)).toEqual([
            "mite",
            "skitter",
            "spitter",
            "carapace",
            "mite",
            "skitter",
        ]);
        expect(groups.every((group) => group.size <= groupOf(group.kind))).toBe(true);
        expect(groupOf("mite")).toBeGreaterThan(groupOf("skitter"));
    });

    it("send every one of a wave from off the right edge, inside the play area", () => {
        const queue = spawnQueue(entry(3, 4), seeded(7));
        expect(queue).toHaveLength(waveSize(3, 4));
        for (const spawn of queue) {
            expect(spawn.x).toBeGreaterThanOrEqual(SCREEN.width);
            expect(spawn.y).toBeGreaterThanOrEqual(HUD.height);
            expect(spawn.y).toBeLessThan(SCREEN.height);
            expect(spawn.at).toBeGreaterThan(0);
        }
    });

    it("send their level's rank, and from the second wave some one rank up", () => {
        const ranks = (level: number, wave: number) =>
            new Set(spawnQueue(entry(level, wave), seeded(5)).map((spawn) => spawn.rank));
        expect([...ranks(1, 1)]).toEqual([0]);
        expect([...ranks(3, 1)]).toEqual([rankOf(3)]);
        expect([...ranks(3, 4)].sort()).toEqual([rankOf(3), rankOf(3) + 1]);
        expect([...ranks(12, 4)]).toEqual([RANK.top]);
    });
});

describe("mists", () => {
    it("come from level 4, inside the play area, one behind another", () => {
        expect([1, 2, 3].map((level) => mistsFor(level, WAVE.perLevel))).toEqual([0, 0, 0]);
        expect(mistsFor(MIST.from, 1)).toBe(1);
        expect(mistsFor(40, 4)).toBe(MIST.most);
        const line = mistLine(6, 4, seeded(4));
        expect(line).toHaveLength(mistsFor(6, 4));
        for (const [index, mist] of line.entries()) {
            expect(mist.x).toBe(SCREEN.width + MIST.lead + index * MIST.gap);
            expect(mist.y).toBeGreaterThanOrEqual(HUD.height);
            expect(mist.y + MIST[mist.size].height).toBeLessThanOrEqual(SCREEN.height);
        }
    });
});

describe("husks", () => {
    it("come from level 3, more level on level, one behind another", () => {
        expect([1, 2].map((level) => husksFor(level, WAVE.perLevel))).toEqual([0, 0]);
        const third = [1, 2, 3, 4].map((wave) => husksFor(HUSK.from, wave));
        expect(third[0]).toBe(1);
        expect(third).toEqual([...third].sort((a, b) => a - b));
        expect(husksFor(HUSK.from + 1, 1)).toBeGreaterThan(husksFor(HUSK.from, 1));
        expect(husksFor(40, 4)).toBe(HUSK.most);
        const line = huskLine(5, 4, seeded(9));
        expect(line).toHaveLength(husksFor(5, 4));
        for (const [index, husk] of line.entries()) {
            expect(husk.x).toBe(SCREEN.width + HUSK.lead + index * HUSK.gap);
            expect(husk.y).toBeGreaterThanOrEqual(HUD.height);
            expect(husk.y + HUSK[husk.size].height).toBeLessThanOrEqual(SCREEN.height);
        }
    });
});
