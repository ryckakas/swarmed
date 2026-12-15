/**
 * Power-ups: when they drop, what they give, and the use of what is kept.
 *
 * Drops grow scarcer level on level. A kill drops one at the level's chance (`dropChance`) times
 * its kind's `drop`, so the many drop seldom and the tough more often; a cleared wave drops one
 * where its last enemy fell, for sure on level 1 and less likely each level on (`clearDrops`).
 * Rapid fire drops the most of any kind (`PICKUP.weights`).
 *
 * Heal and Shield are kept, not used as they are taken: each adds one to the hero's stock, a medkit
 * or a spare shield, up to three of each (`STOCK`), and one taken with three kept scores instead.
 * The player uses them when they choose. A medkit (`spendMedkit`, H or Z) heals two pips, up to
 * five, and does nothing at full health, so it stays kept; it never raises the weapon or repairs
 * the barrier. A spare shield (`raiseShield`, L or C) blocks every hit for 6 s, and does nothing
 * while one is up. Weapon raises the tier, and scores instead once it is at the top; Barrier puts
 * up a plate that takes 3 hits in the hero's place and lasts until they are taken, from level to
 * level: taking another fills it again, and scores instead while it is whole, as Weapon does at the
 * top tier; Speed makes the hero faster for 8 s; Rapid fire adds a stack, up to five, each firing
 * the volley a fifth more often, untimed until hits take them (`weapons.ts`), and scores instead
 * at five. The super weapons are kept too, in one slot, until fired with secondary fire
 * (`supers.ts`): the beam 7 s of burning, the rockets 14 rockets. Taking one fills it, and puts
 * away the other.
 *
 * Guns drop from level 2 (`gunDrop`): while a gun is left that is neither held nor drifting on
 * screen, about one drop in six is a gun, picked evenly among those, before the weights are read.
 * A level with none to drop, or with every gun found, draws nothing for it, so its drops come as
 * they did. Taking a gun not held adds it to the arsenal, never to be lost, and arms it at once
 * (`arm` in `weapons.ts`); taking one already held, as when two of a kind were on screen, raises
 * the tier as Weapon does.
 *
 * The disk launcher is the Brood Mother's own (`BOSS_GUNS`): no kill or cleared wave drops it,
 * `gunDrop` never picks it, and only she does, beaten, one time in two (`bossDrop`), while the
 * hero does not hold it and none drifts on screen. While it is held or on screen she draws
 * nothing from the generator for it, so a run that has found it goes on as it would without it.
 */

import { type Rng, random } from "./rng";
import { ARMS, BARRIER, BEAM, DISK_LAUNCHER, HERO, PICKUP, RAPID, ROCKET, STOCK } from "./tuning";
import type { GunKind, Hero, PickupKind, SuperKind, World } from "./types";
import { arm, GUNS, TOP_TIER } from "./weapons";

/** A power-up the weights share out: every kind but the guns. */
type Weighted = keyof typeof PICKUP.weights;

/** The power-ups the weights share out, in the order their weights are read. */
const KINDS: readonly Weighted[] = [
    "heal",
    "weapon",
    "shield",
    "barrier",
    "speed",
    "rapid",
    "beam",
    "rockets",
];

/** The guns found on the way, as power-ups: all but the blaster, which every run starts with. */
const FOUND_GUNS: readonly GunKind[] = GUNS.filter((gun): gun is GunKind => gun !== "blaster");

/** The guns only a beaten Brood Mother drops (`bossDrop`), never a kill or a cleared wave. */
const BOSS_GUNS: readonly GunKind[] = ["diskLauncher"];

/** The guns a kill or a cleared wave may drop (`gunDrop`): those found, but the boss's. */
const DROPPED_GUNS: readonly GunKind[] = FOUND_GUNS.filter((gun) => !BOSS_GUNS.includes(gun));

/** What a super weapon holds when taken: seconds of the beam, or rockets. */
const FULL: Readonly<Record<SuperKind, number>> = { beam: BEAM.time, rockets: ROCKET.count };

/** The chance a kill of `drop` (its kind's) drops a power-up on `level`. */
export function dropChance(level: number, drop: number): number {
    const chance = PICKUP.dropChance * PICKUP.dropFalloff ** (level - 1);
    return Math.max(PICKUP.dropLeast, chance) * drop;
}

/** Whether a kill of `drop` (its kind's) on `level` drops a power-up. */
export function drops(rng: Rng, level: number, drop: number): boolean {
    return random(rng) < dropChance(level, drop);
}

/** The chance a cleared wave on `level` drops a power-up. */
export function clearChance(level: number): number {
    return Math.max(PICKUP.clearLeast, 1 - PICKUP.clearFalloff * (level - 1));
}

/** Whether a cleared wave on `level` drops a power-up. */
export function clearDrops(rng: Rng, level: number): boolean {
    return random(rng) < clearChance(level);
}

/** Which power-up drops, by `PICKUP.weights`. */
export function dropKind(rng: Rng): Weighted {
    const weights = PICKUP.weights;
    const total = KINDS.reduce((sum, kind) => sum + weights[kind], 0);
    let draw = random(rng) * total;
    for (const kind of KINDS) {
        draw -= weights[kind];
        if (draw < 0) {
            return kind;
        }
    }
    return "heal";
}

/**
 * The gun a drop on `world`'s level is, if it is one: from `ARMS.from`, while a gun is left that is
 * neither held nor drifting on screen, at `ARMS.share`, picked evenly among those. It draws from
 * the generator only then, so a level before, or a run with no gun left to find, drops as it did.
 */
export function gunDrop(world: World): GunKind | null {
    if (world.level < ARMS.from) {
        return null;
    }
    const left = DROPPED_GUNS.filter(
        (gun) =>
            !(world.hero.arsenal.includes(gun) || world.pickups.some((one) => one.kind === gun)),
    );
    if (left.length === 0 || random(world.rng) >= ARMS.share) {
        return null;
    }
    return left[Math.floor(random(world.rng) * left.length)] ?? null;
}

/**
 * The gun the Brood Mother, beaten, drops, if she drops one: her own (`BOSS_GUNS`), the first
 * neither held nor drifting on screen, at `DISK_LAUNCHER.drop`. With none such, as while the hero
 * holds the disk launcher or one is on screen, it draws nothing from the generator.
 */
export function bossDrop(world: World): GunKind | null {
    const gun = BOSS_GUNS.find(
        (one) => !(world.hero.arsenal.includes(one) || world.pickups.some((it) => it.kind === one)),
    );
    if (!gun || random(world.rng) >= DISK_LAUNCHER.drop) {
        return null;
    }
    return gun;
}

/** Gives the hero what `kind` gives; returns the points it scores. */
export function applyPickup(hero: Hero, kind: PickupKind): number {
    if (isGun(kind)) {
        return takeGun(hero, kind);
    }
    if (isSuper(kind)) {
        hero.special = { kind, left: FULL[kind], cooldown: 0, firing: false };
        return 0;
    }
    switch (kind) {
        case "heal":
            return keep(hero, "medkits", STOCK.medkits);
        case "weapon":
            return upgrade(hero);
        case "shield":
            return keep(hero, "spareShields", STOCK.shields);
        case "barrier":
            return fillBarrier(hero);
        case "speed":
            hero.boost = PICKUP.boost;
            return 0;
        case "rapid":
            return stack(hero);
    }
}

/**
 * Takes up a gun: one not held joins the arsenal, armed; one already held raises the tier as
 * Weapon does. Returns the points it scores.
 */
function takeGun(hero: Hero, gun: GunKind): number {
    if (hero.arsenal.includes(gun)) {
        return upgrade(hero);
    }
    arm(hero, gun);
    return 0;
}

/** What the hero keeps in stock: its medkits and its spare shields. */
type Stock = "medkits" | "spareShields";

/** Keeps one more of `stock`, up to `most`; returns the points it scores instead at the most. */
function keep(hero: Hero, stock: Stock, most: number): number {
    if (hero[stock] >= most) {
        return PICKUP.maxedPoints;
    }
    hero[stock] += 1;
    return 0;
}

/**
 * Uses a medkit kept: heals `PICKUP.heal` pips, up to full. With none kept, or at full health, it
 * does nothing and the medkit stays kept. Whether it healed.
 */
export function spendMedkit(hero: Hero): boolean {
    if (hero.medkits <= 0 || hero.pips >= HERO.pips) {
        return false;
    }
    hero.pips = Math.min(HERO.pips, hero.pips + PICKUP.heal);
    hero.medkits -= 1;
    return true;
}

/**
 * Raises a spare shield kept, for `PICKUP.shield` seconds. With none kept, or one up, it does
 * nothing. Whether it went up.
 */
export function raiseShield(hero: Hero): boolean {
    if (hero.spareShields <= 0 || hero.shield > 0) {
        return false;
    }
    hero.shield = PICKUP.shield;
    hero.spareShields -= 1;
    return true;
}

/** Fills the hero's barrier; returns the points it scores instead while the barrier is whole. */
function fillBarrier(hero: Hero): number {
    if (hero.barrier >= BARRIER.hits) {
        return PICKUP.maxedPoints;
    }
    hero.barrier = BARRIER.hits;
    return 0;
}

/** Adds a stack of rapid fire; returns the points it scores instead once at the most. */
function stack(hero: Hero): number {
    if (hero.rapid >= RAPID.most) {
        return PICKUP.maxedPoints;
    }
    hero.rapid += 1;
    return 0;
}

/** Raises the hero's weapon a tier; returns the points it scores instead once at the top. */
function upgrade(hero: Hero): number {
    if (hero.tier >= TOP_TIER) {
        return PICKUP.maxedPoints;
    }
    hero.tier += 1;
    return 0;
}

/** Whether `kind` is a gun's power-up: any gun but the blaster, the boss's too. */
export function isGun(kind: PickupKind): kind is GunKind {
    return FOUND_GUNS.some((gun) => gun === kind);
}

/** Whether `kind` is a super weapon's power-up. */
export function isSuper(kind: PickupKind): kind is SuperKind {
    return Object.hasOwn(FULL, kind);
}

/** How much of a super weapon is left, from 1 when taken to 0. */
export function specialShare(kind: SuperKind, left: number): number {
    return Math.max(0, Math.min(1, left / FULL[kind]));
}
