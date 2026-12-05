import { describe, expect, it } from "vitest";
import { angerOf, attacksOf, type Deeds, fan, moveBoss, newBoss } from "./boss";
import { BOSS, LOOP } from "./tuning";
import type { Boss, BossMode } from "./types";
import { newWorld } from "./world";

const hero = newWorld(1, 0).hero;

/** A boss of `level` settled in place, with `share` of her health left. */
function settled(level: number, share = 1): Boss {
    const boss = newBoss(level);
    boss.x = BOSS.restX;
    boss.mode = "idle";
    boss.hp = boss.maxHp * share;
    return boss;
}

/** The modes a boss goes through in `seconds` of steps, and what she sent out. */
function watch(boss: Boss, level: number, seconds: number): { modes: Set<BossMode>; deeds: Deeds } {
    const modes = new Set<BossMode>();
    const deeds: Deeds = { globs: [], brood: [] };
    for (let index = 0; index < seconds / LOOP.step; index += 1) {
        const step = moveBoss(boss, level, hero, LOOP.step);
        deeds.globs.push(...step.globs);
        deeds.brood.push(...step.brood);
        modes.add(boss.mode);
    }
    return { modes, deeds };
}

describe("the Brood Mother", () => {
    it("grows angry below two thirds and one third of her health", () => {
        const anger = (share: number) => angerOf(settled(1, share));
        expect([1, 0.67, 0.66, 0.34, 0.33, 0.01].map(anger)).toEqual([0, 0, 1, 1, 2, 2]);
    });

    it("thickens her fans as she grows angry", () => {
        expect([1, 0.5, 0.2].map((share) => fan(settled(1, share), hero).length)).toEqual([
            5, 7, 9,
        ]);
    });

    it("charges from level 3, and never before", () => {
        expect(attacksOf(1)).not.toContain("charge");
        expect(attacksOf(2)).not.toContain("charge");
        expect(attacksOf(3)).toContain("charge");
        expect(watch(settled(2), 2, 30).modes.has("charge")).toBe(false);
        const { modes, deeds } = watch(settled(3), 3, 30);
        expect([...modes].sort()).toEqual(["back", "charge", "idle"]);
        expect(deeds.globs.length).toBeGreaterThan(0);
        expect(deeds.brood.length).toBeGreaterThan(0);
        expect(deeds.brood.length % BOSS.brood).toBe(0);
    });

    it("comes back to her place after a charge", () => {
        const boss = settled(3);
        boss.attack = attacksOf(3).indexOf("charge");
        boss.timer = 0;
        watch(boss, 3, LOOP.step);
        expect(boss.mode).toBe("charge");
        const { modes } = watch(boss, 3, 6);
        expect(modes.has("back")).toBe(true);
        expect(boss.mode).toBe("idle");
        expect(boss.x).toBe(BOSS.restX);
    });

    it("drifts in from the right edge, then settles", () => {
        const boss = newBoss(1);
        expect(boss.mode).toBe("enter");
        watch(boss, 1, 5);
        expect(boss.mode).not.toBe("enter");
        expect(boss.x).toBeLessThanOrEqual(BOSS.restX);
    });
});
