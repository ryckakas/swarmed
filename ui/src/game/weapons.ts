/**
 * The hero's weapon tiers and the volley each fires.
 *
 * Tiers go from 1 to 4: a single bolt, twin bolts, a 3-way spread and a faster 5-way spread
 * (`TIERS` in `tuning.ts`). A weapon power-up raises the tier by one. What a hit that costs a pip
 * costs is an upgrade as well as the health (`hurt` in `combat.ts`).
 *
 * Rapid fire's stacks quicken every tier's volley alike, each by `RAPID.perStack` of its pace
 * (`cooldownOf`). They are the first upgrade a hit costs: one stack a hit, and only once none is
 * left does a hit lower the tier by one, never below the first.
 */

import { BOLT, HERO, RAPID, TIERS, type Tier } from "./tuning";
import type { Hero, Shot } from "./types";

/** The highest tier. */
export const TOP_TIER = TIERS.length;

/** Tier `tier`'s volley and pace, from 1; out of range reads as the nearest tier. */
export function tierOf(tier: number): Tier {
    const index = Math.max(0, Math.min(TIERS.length - 1, tier - 1));
    return TIERS[index] ?? { cooldown: 1, speed: 0, shots: [] };
}

/** The time between the hero's volleys: its tier's, shortened by its stacks of rapid fire. */
export function cooldownOf(hero: Hero): number {
    const stacks = Math.max(0, Math.min(RAPID.most, hero.rapid));
    return tierOf(hero.tier).cooldown / (1 + RAPID.perStack * stacks);
}

/** The bolts of one volley from the hero's muzzle. */
export function volley(hero: Hero): Shot[] {
    const tier = tierOf(hero.tier);
    const x = hero.x + HERO.muzzleX;
    const y = hero.y + HERO.muzzleY;
    return tier.shots.map((shot) => ({
        x,
        y: y + shot.dy - BOLT.height / 2,
        vx: Math.cos(shot.angle) * tier.speed,
        vy: Math.sin(shot.angle) * tier.speed,
    }));
}
