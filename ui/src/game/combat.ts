/**
 * What hurts what, shared by the hero's weapons and the swarm's: a strike on one of the swarm or
 * on the boss, a kill and what it leaves, a hit on the hero, and the score, bursts, drops and
 * sounds they make. Every way of dealing damage (every gun's bolts, pulses, arcs and disks, the
 * beam, rockets) strikes through here, so a kill scores, bursts, drops and sounds the same
 * whatever made it, and every way of being hurt (acid, contact, husks, the boss) goes through
 * `hurt`, so the shield and the barrier take each alike.
 *
 * Every one of the swarm enters through `enlist`, a wave's, a hatcher's brood, the boss's and what
 * a kill leaves alike, which gives each the run's next id (`Enemy.id`). A gun that seeks what it
 * strikes, as the arc caster does, and the disk launcher's disks (`disks.ts`), find it here too:
 * what may be struck (`targetsOf`), the nearest of it (`nearestTarget`) and the strike
 * (`strikeTarget`), every target with an id of its own, the boss's `BOSS_TARGET`, so a gun tells
 * what it struck from the rest by id alone, within one shot or from one step to the next.
 */

import { dropOf, enemyFrom, pointsFor, remainsOf, sizeOf } from "./enemies";
import { dropKind, drops, gunDrop } from "./pickups";
import { BARRIER, BOSS, BURST, FLASH, HERO, HUD, PICKUP, SCREEN } from "./tuning";
import type {
    BurstKind,
    Cue,
    Enemy,
    EnemyKind,
    Hero,
    PickupKind,
    Place,
    Spawn,
    World,
} from "./types";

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
    barrier: BURST.barrierLife,
    boss: BURST.bossLife,
    blast: BURST.blastLife,
    spark: BURST.sparkLife,
};

/** The sound of a kill of each kind: a pop for the small, a splat of acid, a crunch for the big. */
const KILL_CUES: Readonly<Record<EnemyKind, Cue>> = {
    mite: "pop",
    skitter: "pop",
    stinger: "pop",
    spitter: "splat",
    carapace: "crunch",
    hatcher: "crunch",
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

/** Whether a box is still where play is: on screen, below the HUD. */
export function inPlay(place: Place, size: Size): boolean {
    return (
        place.x < SCREEN.width &&
        place.x + size.width > 0 &&
        place.y < SCREEN.height &&
        place.y + size.height > HUD.height
    );
}

/** The middle of a box. */
export function middleOf(place: Place, size: Size): Place {
    return { x: place.x + size.width / 2, y: place.y + size.height / 2 };
}

/** The id of the Brood Mother as a target: the swarm's are numbered from 1, so none is hers. */
export const BOSS_TARGET = 0;

/**
 * One of the swarm, or the boss, as a gun that seeks finds it: `id` is the enemy's (`Enemy.id`), or
 * `BOSS_TARGET` for the boss, and `enemy` the one of the swarm it is, null for the boss.
 */
export interface Target {
    readonly id: number;
    readonly enemy: Enemy | null;
    readonly place: Place;
    readonly size: Size;
}

/**
 * Adds an enemy entering from each of `spawns` to the swarm, in order, each given the run's next id
 * as `world.enlisted` counts it.
 */
export function enlist(world: World, spawns: readonly Spawn[]): void {
    for (const spawn of spawns) {
        world.enlisted += 1;
        world.enemies.push(enemyFrom(spawn, world.rng, world.enlisted));
    }
}

/** What a gun that seeks may strike: the swarm on screen, and the boss while she stands. */
export function targetsOf(world: World): Target[] {
    const targets: Target[] = world.enemies
        .filter((enemy) => enemy.x < SCREEN.width)
        .map((enemy) => ({ id: enemy.id, enemy, place: enemy, size: sizeOf(enemy.kind) }));
    const boss = world.boss;
    if (boss && boss.hp > 0 && boss.x < SCREEN.width) {
        targets.push({ id: BOSS_TARGET, enemy: null, place: boss, size: BOSS });
    }
    return targets;
}

/** The target nearest `from`, by the nearest point of its box, within `reach` of it. */
export function nearestTarget(
    from: Place,
    targets: readonly Target[],
    reach: number,
): Target | undefined {
    let best: Target | undefined;
    let bestDistance = reach;
    for (const target of targets) {
        const distance = distanceTo(from, target);
        if (distance <= bestDistance) {
            best = target;
            bestDistance = distance;
        }
    }
    return best;
}

/** How far `from` is from the nearest point of a target's box: 0 inside it. */
function distanceTo(from: Place, target: Target): number {
    const { place, size } = target;
    const dx = from.x - clamp(from.x, place.x, place.x + size.width);
    const dy = from.y - clamp(from.y, place.y, place.y + size.height);
    return Math.hypot(dx, dy);
}

/** Strikes `target` for `damage`: the one of the swarm it is, or the boss. */
export function strikeTarget(world: World, target: Target, damage: number): void {
    if (target.enemy) {
        strike(world, target.enemy, damage);
    } else {
        strikeBoss(world, damage);
    }
}

/** Strikes `enemy` for `damage`: it flashes, and dies at no health left. */
export function strike(world: World, enemy: Enemy, damage: number): void {
    enemy.hp -= damage;
    enemy.flash = FLASH;
    if (enemy.hp > 0) {
        cue(world, "hit");
    } else if (world.enemies.includes(enemy)) {
        kill(world, enemy);
    }
}

function kill(world: World, enemy: Enemy): void {
    world.enemies = world.enemies.filter((one) => one !== enemy);
    const middle = middleOf(enemy, sizeOf(enemy.kind));
    score(world, pointsFor(enemy.kind, enemy.rank));
    burst(world, middle, enemy.kind === "spitter" ? "acid" : "swarm");
    cue(world, KILL_CUES[enemy.kind]);
    world.lastKill = middle;
    enlist(world, remainsOf(enemy));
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
        cue(world, "thud");
    }
}

/**
 * A hit on the hero. The raised shield, or the blink after the last hit, blocks it outright, the
 * barrier untouched. Else it costs the barrier a hit while the barrier stands, and nothing more;
 * once the barrier is gone, it costs a pip and an upgrade: a stack of rapid fire while there is
 * one, else a weapon tier, every gun's, never below the first; never a gun. Either way the hero
 * blinks, untouchable, for `HERO.invulnerable`, so a cluster of globs costs one hit, not one each.
 */
export function hurt(world: World): void {
    const hero = world.hero;
    if (hero.invulnerable > 0 || hero.shield > 0 || world.phase !== "playing") {
        return;
    }
    hero.invulnerable = HERO.invulnerable;
    if (hero.barrier > 0) {
        hero.barrier -= 1;
        burst(world, barrierMiddle(hero), "barrier");
        cue(world, hero.barrier > 0 ? "clang" : "shatter");
        return;
    }
    hero.pips -= 1;
    if (hero.rapid > 0) {
        hero.rapid -= 1;
    } else {
        hero.tier = Math.max(1, hero.tier - 1);
    }
    burst(world, middleOf(hero, HERO), "hero");
    cue(world, "hurt");
    if (hero.pips <= 0) {
        world.phase = "over";
        cue(world, "over");
    }
}

/**
 * Where the barrier's plate stands in front of `hero`: the left edge of its middle segment, kept on
 * screen when the hero is at the right edge.
 */
export function barrierFront(hero: Hero): number {
    return Math.min(hero.x + HERO.width + BARRIER.gap, SCREEN.width - BARRIER.depth);
}

/** The middle of the barrier's plate, in front of `hero`. */
function barrierMiddle(hero: Hero): Place {
    return { x: barrierFront(hero) + BARRIER.depth / 2, y: hero.y + HERO.height / 2 };
}

/**
 * Drops a power-up centred on `middle`, kept on screen: a gun, now and then from level 2
 * (`gunDrop`), else of the generator's pick by the weights.
 */
export function dropAt(world: World, middle: Place): void {
    placeDrop(world, gunDrop(world) ?? dropKind(world.rng), middle);
}

/** Drops a power-up of `kind` centred on `middle`, kept on screen, with its sound. */
export function placeDrop(world: World, kind: PickupKind, middle: Place): void {
    world.pickups.push({
        kind,
        x: clamp(middle.x - PICKUP.width / 2, 0, SCREEN.width - PICKUP.width),
        y: clamp(middle.y - PICKUP.height / 2, HUD.height, SCREEN.height - PICKUP.height),
    });
    cue(world, "drop");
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

/** Asks for the sound `name`, for the game to play once it takes the world's cues. */
export function cue(world: World, name: Cue): void {
    world.cues.push(name);
}
