/**
 * The hero's guns: their order, the arsenal held, each gun's tiers, pace and modes, and the bolts
 * of a volley.
 *
 * The hero holds an arsenal of guns and fires one at a time (`hero.weapon`): the blaster every run
 * starts with, and the guns found on the way, which drop as power-ups from level 2 (`gunDrop` in
 * `pickups.ts`) and are never lost, from level to level. Q and E switch to the gun held before or
 * after the one in hand, in the order of `GUNS` (`switchGun`); a gun newly taken up is armed at once
 * (`arm`). Either names the gun in the HUD for a moment (`ARMS.nameTime`). A switch leaves the time
 * to the next shot as it was, so switching away and back never fires sooner.
 *
 * A gun may have modes (`MODES`), as the disk launcher has two, bounce and pierce: F switches the
 * held gun to its next mode, round them (`switchMode`), and names it as a switch of guns does,
 * leaving the time to the next shot as it was too. A gun of one mode ignores F. Each gun keeps the
 * mode chosen for it (`hero.modes`) while the hero holds another; one never switched is in its
 * first (`modeOf`).
 *
 * Every gun reads the hero's one tier, 1 to 4, through four tiers of its own (`tuning.ts`): a
 * weapon power-up raises it for all of them, and a tier a hit costs (`hurt` in `combat.ts`) is lost
 * for all of them. Rapid fire's stacks quicken every gun alike, each by `RAPID.perStack` of its pace
 * (`cooldownOf`). They are the first upgrade a hit costs: one stack a hit, and only once none is
 * left does a hit lower the tier by one, never below the first.
 *
 * The blaster, the slug gun, the flak cannon and the ripple gun fire bolts that fly (`volley`, and
 * `bolts.ts` as they fly and strike); the pulse laser and the arc caster strike at once
 * (`zaps.ts`); the disk launcher fires a disk of its mode (`disks.ts`). This file reads only the
 * tuning and the types, so what holds the guns (`pickups.ts`, `draw.ts`) takes it without reaching
 * what the guns strike: firing them is the world's (`fireGun` in `world.ts`).
 */

import {
    ARC_CASTER,
    ARMS,
    BLASTER,
    BOLT,
    DISK_LAUNCHER,
    FAR,
    FLAK_CANNON,
    HERO,
    PULSE_LASER,
    RAPID,
    RIPPLE_GUN,
    type RippleTier,
    SLUG_GUN,
    type Tier,
    type Tiers,
} from "./tuning";
import type { Bolt, BoltKind, Cue, GunMode, Hero, Place, WeaponKind } from "./types";

/** The guns, in the order Q and E go through them and the arsenal is kept in. */
export const GUNS: readonly WeaponKind[] = [
    "blaster",
    "slugGun",
    "pulseLaser",
    "flakCannon",
    "rippleGun",
    "arcCaster",
    "diskLauncher",
];

/** The highest tier, every gun's. */
export const TOP_TIER = BLASTER.tiers.length;

/** The sound of each gun firing. */
export const FIRE_CUES: Readonly<Record<WeaponKind, Cue>> = {
    blaster: "fire",
    slugGun: "slug",
    pulseLaser: "pulse",
    flakCannon: "lob",
    rippleGun: "ripple",
    arcCaster: "zap",
    diskLauncher: "disk",
};

/** The modes of each gun that has more than one, in the order F goes through them. */
export const MODES: Partial<Readonly<Record<WeaponKind, readonly GunMode[]>>> = {
    diskLauncher: ["bounce", "pierce"],
};

/** What a bolt of each kind is: its size, the damage it deals and how far it flies. */
export interface BoltSpec {
    readonly width: number;
    readonly height: number;
    readonly damage: number;
    readonly range: number;
}

/** Each kind of bolt. A shell's range is its fuse; the shots that fly until they leave go `FAR`. */
export const BOLTS: Readonly<Record<BoltKind, BoltSpec>> = {
    bolt: { width: BOLT.width, height: BOLT.height, damage: BOLT.damage, range: FAR },
    slug: { width: SLUG_GUN.width, height: SLUG_GUN.height, damage: SLUG_GUN.damage, range: FAR },
    shell: {
        width: FLAK_CANNON.shell.width,
        height: FLAK_CANNON.shell.height,
        damage: FLAK_CANNON.shell.damage,
        range: FLAK_CANNON.shell.fuse,
    },
    shard: {
        width: FLAK_CANNON.shard.width,
        height: FLAK_CANNON.shard.height,
        damage: FLAK_CANNON.shard.damage,
        range: FLAK_CANNON.shard.range,
    },
    ripple: {
        width: RIPPLE_GUN.width,
        height: RIPPLE_GUN.height,
        damage: RIPPLE_GUN.damage,
        range: FAR,
    },
};

/** A gun that fires a volley of bolts, each straight from the muzzle at its tier's angles. */
interface Volley {
    readonly kind: BoltKind;
    readonly tiers: Tiers<Tier>;
}

/** What each volley gun fires, and its tiers. */
const VOLLEYS: Readonly<Record<"blaster" | "slugGun" | "flakCannon", Volley>> = {
    blaster: { kind: "bolt", tiers: BLASTER.tiers },
    slugGun: { kind: "slug", tiers: SLUG_GUN.tiers },
    flakCannon: { kind: "shell", tiers: FLAK_CANNON.tiers },
};

/** Each gun's tiers, read for their pace. */
const PACES: Readonly<Record<WeaponKind, Tiers<{ readonly cooldown: number }>>> = {
    blaster: BLASTER.tiers,
    slugGun: SLUG_GUN.tiers,
    pulseLaser: PULSE_LASER.tiers,
    flakCannon: FLAK_CANNON.tiers,
    rippleGun: RIPPLE_GUN.tiers,
    arcCaster: ARC_CASTER.tiers,
    diskLauncher: DISK_LAUNCHER.tiers,
};

/** Tier `tier` of a gun's `tiers`, from 1; out of range reads as the nearest tier. */
export function tierIn<T>(tiers: Tiers<T>, tier: number): T {
    return tiers[Math.max(0, Math.min(tiers.length - 1, tier - 1))] ?? tiers[0];
}

/** The time between the held gun's shots: its tier's, shortened by the stacks of rapid fire. */
export function cooldownOf(hero: Hero): number {
    const stacks = Math.max(0, Math.min(RAPID.most, hero.rapid));
    return tierIn(PACES[hero.weapon], hero.tier).cooldown / (1 + RAPID.perStack * stacks);
}

/** The hero's muzzle: where its shots leave from, a line's middle. */
export function muzzleOf(hero: Hero): Place {
    return { x: hero.x + HERO.muzzleX, y: hero.y + HERO.muzzleY };
}

/** A new bolt of `kind` with its top left corner at `place`, flying at (`vx`, `vy`). */
export function boltOf(kind: BoltKind, place: Place, vx: number, vy: number, phase = 0): Bolt {
    const { damage, range } = BOLTS[kind];
    return { kind, x: place.x, y: place.y, vx, vy, damage, range, phase };
}

/** The bolts of one volley of the held gun; none for a gun that strikes at once, or a disk's. */
export function volley(hero: Hero): Bolt[] {
    switch (hero.weapon) {
        case "pulseLaser":
        case "arcCaster":
        case "diskLauncher":
            return [];
        case "rippleGun":
            return ripples(hero);
        default:
            return spread(hero, VOLLEYS[hero.weapon]);
    }
}

/** A volley gun's bolts: one for each shot of its tier, each at its height and angle. */
function spread(hero: Hero, gun: Volley): Bolt[] {
    const tier = tierIn(gun.tiers, hero.tier);
    const muzzle = muzzleOf(hero);
    const half = BOLTS[gun.kind].height / 2;
    return tier.shots.map((shot) =>
        boltOf(
            gun.kind,
            { x: muzzle.x, y: muzzle.y + shot.dy - half },
            Math.cos(shot.angle) * tier.speed,
            Math.sin(shot.angle) * tier.speed,
        ),
    );
}

/** The ripple gun's ripples: one for each place in the weave its tier gives, on the muzzle's line. */
function ripples(hero: Hero): Bolt[] {
    const { phases } = tierIn<RippleTier>(RIPPLE_GUN.tiers, hero.tier);
    const muzzle = muzzleOf(hero);
    const top = muzzle.y - RIPPLE_GUN.height / 2;
    return phases.map((phase) =>
        boltOf(
            "ripple",
            { x: muzzle.x, y: top + RIPPLE_GUN.amplitude * Math.sin(phase) },
            RIPPLE_GUN.speed,
            0,
            phase,
        ),
    );
}

/**
 * Takes up `gun`: a gun not held joins the arsenal, in the guns' order, and is armed and named at
 * once, as one held is.
 */
export function arm(hero: Hero, gun: WeaponKind): void {
    if (!hero.arsenal.includes(gun)) {
        hero.arsenal = GUNS.filter((one) => one === gun || hero.arsenal.includes(one));
    }
    hero.weapon = gun;
    hero.named = ARMS.nameTime;
}

/**
 * Switches to the gun held `by` one after the one in hand (-1 for the one before), round the
 * arsenal, and names it; whether it switched, which it does not with one gun held.
 */
export function switchGun(hero: Hero, by: 1 | -1): boolean {
    const held = GUNS.filter((gun) => hero.arsenal.includes(gun));
    if (held.length < 2) {
        return false;
    }
    const at = held.indexOf(hero.weapon);
    arm(hero, held[(at + by + held.length) % held.length] ?? hero.weapon);
    return true;
}

/** The held gun's mode: the one chosen for it, else its first; null for a gun of one mode. */
export function modeOf(hero: Hero): GunMode | null {
    const modes = MODES[hero.weapon];
    if (!modes) {
        return null;
    }
    return hero.modes[hero.weapon] ?? modes[0] ?? null;
}

/**
 * Switches the held gun to its next mode, round them, and names it, leaving the time to the next
 * shot as it was; whether it switched, which it does not for a gun of fewer than two modes.
 */
export function switchMode(hero: Hero): boolean {
    const modes = MODES[hero.weapon] ?? [];
    const mode = modeOf(hero);
    if (!mode || modes.length < 2) {
        return false;
    }
    hero.modes[hero.weapon] = modes[(modes.indexOf(mode) + 1) % modes.length] ?? mode;
    hero.named = ARMS.nameTime;
    return true;
}
