/**
 * What hurts what, shared by the hero's weapons and the swarm's: a strike on one of the swarm or
 * on the boss, a kill and what it leaves, a hit on the hero, and the score, bursts and drops they
 * make. Every way of dealing damage (bolts, the beam, rockets) strikes through here, so a kill
 * scores, bursts and drops the same whatever made it.
 */

import { dropOf, enemyFrom, pointsFor, remainsOf, sizeOf } from "./enemies";
import { dropKind, drops } from "./pickups";
import { BURST, FLASH, HERO, HUD, PICKUP, SCREEN } from "./tuning";
import type { BurstKind, Enemy, Place, World } from "./types";

/** A box's size. */
export interface Size {
    readonly width: number;
    readonly height: number;
}

/** How long each kind of burst lasts. */
const BURST_LIFE: Readonly<Record<BurstKind, number>> = {
    swarm: BURST.life,
    acid: BURST.life,
    hero: BURST.life,
    boss: BURST.bossLife,
    blast: BURST.blastLife,
    spark: BURST.sparkLife,
};

/** Whether two boxes, each by its top left corner and size, overlap. */
export function overlaps(a: Place, aSize: Size, b: Place, bSize: Size): boolean {
    return (
        a.x < b.x + bSize.width &&
        b.x < a.x + aSize.width &&
        a.y < b.y + bSize.height &&
        b.y < a.y + aSize.height
    );
}

/** `value` kept between `low` and `high`. */
export function clamp(value: number, low: number, high: number): number {
    return Math.max(low, Math.min(high, value));
}

/** The middle of a box. */
export function middleOf(place: Place, size: Size): Place {
    return { x: place.x + size.width / 2, y: place.y + size.height / 2 };
}

/** Strikes `enemy` for `damage`: it flashes, and dies at no health left. */
export function strike(world: World, enemy: Enemy, damage: number): void {
    enemy.hp -= damage;
    enemy.flash = FLASH;
    if (enemy.hp <= 0 && world.enemies.includes(enemy)) {
        kill(world, enemy);
    }
}

function kill(world: World, enemy: Enemy): void {
    world.enemies = world.enemies.filter((one) => one !== enemy);
    const middle = middleOf(enemy, sizeOf(enemy.kind));
    score(world, pointsFor(enemy.kind, enemy.rank));
    burst(world, middle, enemy.kind === "spitter" ? "acid" : "swarm");
    world.lastKill = middle;
    world.enemies.push(...remainsOf(enemy).map((spawn) => enemyFrom(spawn, world.rng)));
    if (drops(world.rng, world.level, dropOf(enemy.kind))) {
        dropAt(world, middle);
    }
}

/** Strikes the boss for `damage`, while she has health left; the world sees to her end. */
export function strikeBoss(world: World, damage: number): void {
    const boss = world.boss;
    if (boss && boss.hp > 0) {
        boss.hp -= damage;
        boss.flash = FLASH;
    }
}

/**
 * Costs the hero a pip and a weapon tier, never below the first, unless shielded or still blinking
 * from the last hit.
 */
export function hurt(world: World): void {
    const hero = world.hero;
    if (hero.invulnerable > 0 || hero.shield > 0 || world.phase !== "playing") {
        return;
    }
    hero.pips -= 1;
    hero.tier = Math.max(1, hero.tier - 1);
    hero.invulnerable = HERO.invulnerable;
    burst(world, middleOf(hero, HERO), "hero");
    if (hero.pips <= 0) {
        world.phase = "over";
    }
}

/** Drops a power-up of the generator's pick, centred on `middle`, kept on screen. */
export function dropAt(world: World, middle: Place): void {
    world.pickups.push({
        kind: dropKind(world.rng),
        x: clamp(middle.x - PICKUP.width / 2, 0, SCREEN.width - PICKUP.width),
        y: clamp(middle.y - PICKUP.height / 2, HUD.height, SCREEN.height - PICKUP.height),
    });
}

/** Adds `points` to the score, and to the best once the score passes it. */
export function score(world: World, points: number): void {
    world.score += points;
    world.best = Math.max(world.best, world.score);
}

/** A burst of pixels of `kind` from `middle`. */
export function burst(world: World, middle: Place, kind: BurstKind): void {
    world.bursts.push({ x: middle.x, y: middle.y, kind, age: 0, life: BURST_LIFE[kind] });
}
