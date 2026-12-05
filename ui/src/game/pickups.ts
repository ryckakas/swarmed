/**
 * Power-ups: when they drop and what they give.
 *
 * A kill drops one about one time in sixteen, and every cleared wave drops one where its last
 * enemy fell, so a run never goes long without help. Heal gives two pips, up to five; Weapon
 * raises the tier, and scores instead once it is at the top; Shield blocks every hit for 6 s.
 */

import { type Rng, random } from "./rng";
import { HERO, PICKUP } from "./tuning";
import type { Hero, PickupKind } from "./types";
import { TOP_TIER } from "./weapons";

/** Whether a kill drops a power-up. */
export function drops(rng: Rng): boolean {
    return random(rng) < PICKUP.dropChance;
}

/** Which power-up drops. */
export function dropKind(rng: Rng): PickupKind {
    const draw = random(rng);
    if (draw < PICKUP.healWeight) {
        return "heal";
    }
    return draw < PICKUP.healWeight + PICKUP.weaponWeight ? "weapon" : "shield";
}

/** Gives the hero what `kind` gives; returns the points it scores. */
export function applyPickup(hero: Hero, kind: PickupKind): number {
    switch (kind) {
        case "heal":
            hero.pips = Math.min(HERO.pips, hero.pips + PICKUP.heal);
            return 0;
        case "weapon":
            if (hero.tier >= TOP_TIER) {
                return PICKUP.maxedPoints;
            }
            hero.tier += 1;
            return 0;
        case "shield":
            hero.shield = PICKUP.shield;
            return 0;
        default:
            return 0;
    }
}
