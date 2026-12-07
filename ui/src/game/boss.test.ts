import { describe, expect, it } from "vitest";
import { angerOf, attacksOf, chargeSpeedOf, fan, moveBoss, newBoss } from "./boss";
import { BOSS, HERO, LOOP } from "./tuning";
import type { Boss, BossMode, Deeds } from "./types";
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

/** What a boss went through in `seconds` of steps: her modes, how far left she got, her deeds. */
function watch(
    boss: Boss,
    level: number,
    seconds: number,
    wall = 0,
): { modes: Set<BossMode>; furthest: number; deeds: Deeds } {
    const modes = new Set<BossMode>();
    const deeds: Deeds = { globs: [], brood: [] };
    let furthest = boss.x;
    for (let index = 0; index < seconds / LOOP.step; index += 1) {
        const step = moveBoss(boss, level, hero, LOOP.step, wall);
        deeds.globs.push(...step.globs);
        deeds.brood.push(...step.brood);
        modes.add(boss.mode);
        furthest = Math.min(furthest, boss.x);
    }
    return { modes, furthest, deeds };
}

/** A settled boss of `level` about to begin her charge's windup. */
function aboutToCharge(level: number): Boss {
    const boss = settled(level);
    boss.attack = attacksOf(level).indexOf("charge");
    boss.timer = 0;
    return boss;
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

    it("charges from level 2, and never before", () => {
        expect(attacksOf(1)).not.toContain("charge");
        expect(attacksOf(2)).toContain("charge");
        expect(attacksOf(3)).toContain("charge");
        expect(watch(settled(1), 1, 30).modes.has("charge")).toBe(false);
        const { modes, deeds } = watch(settled(2), 2, 30);
        expect([...modes].sort()).toEqual(["back", "charge", "idle", "windup"]);
        expect(deeds.globs.length).toBeGreaterThan(0);
        expect(deeds.brood.length).toBeGreaterThan(0);
        expect(deeds.brood.length % BOSS.brood).toBe(0);
    });

    it("winds up, lining up on the hero, charges across the whole screen and comes back", () => {
        const boss = aboutToCharge(2);
        watch(boss, 2, LOOP.step);
        expect(boss.mode).toBe("windup");
        const before = boss.x;
        watch(boss, 2, BOSS.windup / 2);
        expect(boss.x).toBeGreaterThan(before);
        watch(boss, 2, BOSS.windup / 2 + LOOP.step);
        expect(boss.mode).toBe("charge");
        expect(boss.y + BOSS.height / 2).toBeCloseTo(hero.y + HERO.height / 2, 0);
        const { modes, furthest } = watch(boss, 2, 10);
        expect(furthest).toBe(BOSS.chargeTo);
        expect(modes.has("back")).toBe(true);
        expect(boss.mode).toBe("idle");
        expect(boss.x).toBe(BOSS.restX);
    });

    it("charges faster level on level, up to a cap", () => {
        const speeds = [2, 3, 4, 6, 20].map(chargeSpeedOf);
        expect(speeds).toEqual([...speeds].sort((a, b) => a - b));
        expect(speeds[1]).toBeGreaterThan(speeds[0] ?? 0);
        expect(speeds.at(-1)).toBe(BOSS.chargeSpeed * BOSS.chargeMost);
    });

    it("stops her charge at the press", () => {
        const { furthest } = watch(aboutToCharge(3), 3, 10, 100);
        expect(furthest).toBe(100);
    });

    it("drifts in from the right edge, then settles", () => {
        const boss = newBoss(1);
        expect(boss.mode).toBe("enter");
        watch(boss, 1, 5);
        expect(boss.mode).not.toBe("enter");
        expect(boss.x).toBeLessThanOrEqual(BOSS.restX);
    });
});
