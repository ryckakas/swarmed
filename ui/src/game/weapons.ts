/**
 * The hero's weapon tiers and the volley each fires.
 *
 * Tiers go from 1 to 4: a single bolt, twin bolts, a 3-way spread and a faster 5-way spread
 * (`TIERS` in `tuning.ts`). A weapon power-up raises the tier by one, and a hit that costs a pip
 * lowers it by one (`hurt` in `combat.ts`), never below the first: what a hit costs is the upgrades
 * as well as the health.
 */

import { BOLT, HERO, TIERS, type Tier } from "./tuning";
import type { Hero, Shot } from "./types";

/** The highest tier. */
export const TOP_TIER = TIERS.length;

/** Tier `tier`'s volley and pace, from 1; out of range reads as the nearest tier. */
export function tierOf(tier: number): Tier {
    const index = Math.max(0, Math.min(TIERS.length - 1, tier - 1));
    return TIERS[index] ?? { cooldown: 1, speed: 0, shots: [] };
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
