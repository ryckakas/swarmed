/**
 * The disk launcher's disks in flight: launched, moved on, and striking what they touch.
 *
 * The disk launcher, the one gun only a beaten Brood Mother drops (`bossDrop` in `pickups.ts`),
 * fires one disk a shot from the muzzle, centred on its line and flying right (`launchDisk`), in
 * the mode the hero has the gun in (`modeOf` in `weapons.ts`). Every strike of a disk, of either
 * mode, deals its mode's full damage (`DISK_LAUNCHER`), never less. A disk tells what it struck
 * from the rest by id alone (`targetsOf` in `combat.ts`): it keeps only ids, and matches them
 * against the targets as they stand each step, so one killed, escaped or gone off screen, or the
 * boss beaten, is simply no longer among them.
 *
 * A bounce disk has one strike, and one more for each of its tier's bounces (`hits`). It flies
 * straight until it touches one of the swarm or the boss it has not struck yet, and strikes the
 * nearest such it touches, one a step, spending a hit; with none left it is gone. Else it bounces
 * on (`ricochet`): its next target is the nearest it has not struck within `reach` of the middle
 * of the one struck, on screen, and it steers straight at that target's middle each step at its
 * speed. If its target is gone before it gets there, or is one it has struck already (which the
 * game never sets, and `readRun` lets go of in a save), it picks the nearest not struck within
 * `reach` of itself instead. With none in reach either way, it flies on the way it was going,
 * keeping its hits, and strikes the next new one it touches, until it leaves the screen. It never
 * strikes one twice (`struck`).
 *
 * A pierce disk flies straight on through everything in its line, never stopping on the swarm or
 * the boss. It strikes each it newly touches at once and keeps it as a contact, which it strikes
 * again every `tick` for as long as it still touches it, so what it stays in longest takes the
 * most. A contact it no longer touches, or one dead or gone, is dropped, so one it touches again
 * later is new to it and struck again at once.
 *
 * As tuned, only the Brood Mother is struck more than once. The swarm comes on toward the disk,
 * so it crosses even a carapace or a hatcher, the widest of the swarm, in under a tick: a still
 * carapace (16 px and the disk's 6 at 140 px/s, 0.157 s) would outlast one, but one coming on at
 * its 20 px/s holds the disk 0.1375 s, and a hatcher, still or not, less. The Brood Mother, 48 px
 * wide, holds it about 0.39 s at rest, so is struck on contact and twice more.
 *
 * A husk stops a disk of either mode in a spark, as it does a bolt (`blockShots` in `hazards.ts`),
 * and a disk is let go once out of play.
 */

import {
    cue,
    inPlay,
    middleOf,
    nearestTarget,
    overlaps,
    strikeTarget,
    type Target,
    targetsOf,
} from "./combat";
import { DISK_LAUNCHER, type DiskTier } from "./tuning";
import type { BounceDisk, Contact, Disk, Hero, PierceDisk, Place, World } from "./types";
import { modeOf, muzzleOf, tierIn } from "./weapons";

const { bounce: BOUNCE, pierce: PIERCE } = DISK_LAUNCHER;

/**
 * How near 0 a contact's wait may be and be out: steps that add up to a tick are a tick, though
 * their sum in floating point may fall a hair short of it.
 */
const DUE = 1e-9;

/**
 * A disk launched from the hero's muzzle, centred on its line, flying right, in the mode the hero
 * has the disk launcher in: a bounce disk with a strike for each of its tier's bounces and one
 * more, or a pierce disk.
 */
export function launchDisk(hero: Hero): Disk {
    const muzzle = muzzleOf(hero);
    const place = { x: muzzle.x, y: muzzle.y - DISK_LAUNCHER.height / 2 };
    if (modeOf(hero) === "pierce") {
        return { mode: "pierce", ...place, vx: PIERCE.speed, vy: 0, contacts: [] };
    }
    const { bounces } = tierIn<DiskTier>(DISK_LAUNCHER.tiers, hero.tier);
    return {
        mode: "bounce",
        ...place,
        vx: BOUNCE.speed,
        vy: 0,
        hits: 1 + bounces,
        struck: [],
        target: null,
    };
}

/**
 * Moves the disks on by `dt`, a bounce disk with a target steering straight at it, and lets go of
 * those out of play.
 */
export function moveDisks(world: World, dt: number): void {
    // Steering strikes nothing, so the targets stand as they are for every disk this step.
    const targets = targetsOf(world);
    for (const disk of world.disks) {
        if (disk.mode === "bounce") {
            steer(disk, targets);
        }
        disk.x += disk.vx * dt;
        disk.y += disk.vy * dt;
    }
    world.disks = world.disks.filter((disk) => inPlay(disk, DISK_LAUNCHER));
}

/**
 * Turns a bounce disk straight at its target's middle; one whose target is gone, or struck
 * already, takes the nearest not struck within reach of itself instead, or none, and flies on as
 * it was going.
 */
function steer(disk: BounceDisk, targets: readonly Target[]): void {
    if (disk.target === null) {
        return;
    }
    const left = unstruck(disk, targets);
    let target = left.find((one) => one.id === disk.target);
    if (!target) {
        target = nearestTarget(middleOf(disk, DISK_LAUNCHER), left, BOUNCE.reach);
        disk.target = target?.id ?? null;
    }
    if (target) {
        aim(disk, middleOf(target.place, target.size));
    }
}

/** Points a bounce disk's flight at `at` at its speed, unless it is there already. */
function aim(disk: BounceDisk, at: Place): void {
    const from = middleOf(disk, DISK_LAUNCHER);
    const dx = at.x - from.x;
    const dy = at.y - from.y;
    const length = Math.hypot(dx, dy);
    if (length > 0) {
        disk.vx = (dx / length) * BOUNCE.speed;
        disk.vy = (dy / length) * BOUNCE.speed;
    }
}

/** Of `targets`, those a bounce disk has not struck. */
function unstruck(disk: BounceDisk, targets: readonly Target[]): Target[] {
    return targets.filter((one) => !disk.struck.includes(one.id));
}

/** Of `targets`, those a disk touches. */
function touching(disk: Disk, targets: readonly Target[]): Target[] {
    return targets.filter((one) => overlaps(disk, DISK_LAUNCHER, one.place, one.size));
}

/**
 * Strikes what the disks touch over a step of `dt`: each bounce disk the nearest it touches and
 * has not struck, gone with its last hit; each pierce disk all it newly touches, and again in time
 * what it still touches. The world sees to the boss's end.
 */
export function hitDisks(world: World, dt: number): void {
    world.disks = world.disks.filter((disk) => {
        if (disk.mode === "bounce") {
            return ricochet(world, disk);
        }
        pierce(world, disk, dt);
        return true;
    });
}

/**
 * Strikes the nearest a bounce disk touches and has not struck, spending a hit, and sends it on to
 * the nearest not struck within reach of that one, or straight on with none. Whether it flies on,
 * which it does while it has hits left.
 */
function ricochet(world: World, disk: BounceDisk): boolean {
    const touched = touching(disk, unstruck(disk, targetsOf(world)));
    const struck = nearestTarget(middleOf(disk, DISK_LAUNCHER), touched, Number.POSITIVE_INFINITY);
    if (!struck) {
        return true;
    }
    const from = middleOf(struck.place, struck.size);
    strikeTarget(world, struck, BOUNCE.damage);
    disk.struck.push(struck.id);
    disk.hits -= 1;
    if (disk.hits <= 0) {
        return false;
    }
    cue(world, "ricochet");
    disk.target = nearestTarget(from, unstruck(disk, targetsOf(world)), BOUNCE.reach)?.id ?? null;
    return true;
}

/**
 * Strikes what a pierce disk touches: each newly touched at once, each still touched again once
 * its wait is out; it keeps as contacts only what it touches.
 */
function pierce(world: World, disk: PierceDisk, dt: number): void {
    const contacts: Contact[] = [];
    for (const target of touching(disk, targetsOf(world))) {
        const contact = disk.contacts.find((one) => one.id === target.id);
        if (!contact) {
            strikeTarget(world, target, PIERCE.damage);
            contacts.push({ id: target.id, wait: PIERCE.tick });
            continue;
        }
        contact.wait -= dt;
        if (contact.wait <= DUE) {
            strikeTarget(world, target, PIERCE.damage);
            contact.wait += PIERCE.tick;
        }
        contacts.push(contact);
    }
    disk.contacts = contacts;
}
