/**
 * What stands in the hero's way, and nothing breaks: husks and the press; and what hides the
 * swarm: mists.
 *
 * Husks come with the waves from level 3 (`huskLine` in `waves.ts`) and drift slowly left until
 * they leave. They stop every shot but the arc: the guns' bolts, the disk launcher's disks of
 * either mode and acid globs end on them in a spark, a flak shell bursts on one into its shards,
 * rockets burst on them (`supers.ts`), and the beam and each line of the pulse laser end at the
 * first in their line. Only lightning gets past: the arc caster's arc leaps over them (`zaps.ts`),
 * as lightning will. Touching one costs the hero a pip.
 * The swarm flies past them, behind them on screen. They are not of the wave: a wave is cleared
 * with husks still about, and the next wave's join them. A beaten boss takes them with her.
 *
 * Mists come with the waves from level 4 and drift left a little faster. They touch nothing: all
 * pass through them unharmed. They only hide: the swarm is drawn under them (`draw.ts`), so the
 * player cannot see what is in one, only shots going in and bursts coming out. A beaten boss takes
 * them with her too.
 *
 * The press comes in the boss fights from level 3: a wall from the left edge, the hero's back,
 * that keeps moving out and back on a smooth beat (`pressEdge`), out to 30% of the screen and
 * further each level on. The hero cannot fly into it and is pushed before it, and the Brood
 * Mother's charge stops at its face, so her attacks leave less room to dodge. It does not hurt.
 * It goes when she does.
 */

import { burstShell } from "./bolts";
import { burst, middleOf, overlaps, type Size } from "./combat";
import { DISK_LAUNCHER, GLOB, HUSK, MIST, PRESS, SCREEN } from "./tuning";
import type { Bolt, Husk, Place, Press, World } from "./types";
import { BOLTS } from "./weapons";

/** A husk's size. */
export function huskSize(husk: Husk): Size {
    return HUSK[husk.size];
}

/** The husk a box at `place` of `size` touches, if any. */
export function huskAt(husks: readonly Husk[], place: Place, size: Size): Husk | undefined {
    return husks.find((husk) => overlaps(place, size, husk, huskSize(husk)));
}

/** Moves the husks on by `dt`, and lets go of those past the left edge. */
export function moveHusks(world: World, dt: number): void {
    for (const husk of world.husks) {
        husk.x -= HUSK.speed * dt;
    }
    world.husks = world.husks.filter((husk) => husk.x + huskSize(husk).width > 0);
}

/** Moves the mists on by `dt`, and lets go of those past the left edge. */
export function moveMists(world: World, dt: number): void {
    for (const mist of world.mists) {
        mist.x -= MIST.speed * dt;
    }
    world.mists = world.mists.filter((mist) => mist.x + MIST[mist.size].width > 0);
}

/**
 * Ends every bolt, disk and glob that hit a husk, in a spark, but a flak shell, which bursts there.
 */
export function blockShots(world: World): void {
    if (world.husks.length === 0) {
        return;
    }
    const shells: Bolt[] = [];
    world.bolts = world.bolts.filter((bolt) => {
        const size = BOLTS[bolt.kind];
        if (!huskAt(world.husks, bolt, size)) {
            return true;
        }
        if (bolt.kind === "shell") {
            shells.push(bolt);
        } else {
            burst(world, middleOf(bolt, size), "spark");
        }
        return false;
    });
    for (const shell of shells) {
        burstShell(world, shell);
    }
    world.disks = world.disks.filter((disk) => !stopped(world, disk, DISK_LAUNCHER));
    world.globs = world.globs.filter((glob) => !stopped(world, glob, GLOB));
}

function stopped(world: World, shot: Place, size: Size): boolean {
    if (!huskAt(world.husks, shot, size)) {
        return false;
    }
    burst(world, middleOf(shot, size), "spark");
    return true;
}

/** The press of `level`'s boss fight, or none before `PRESS.from`. */
export function newPress(level: number): Press | null {
    if (level < PRESS.from) {
        return null;
    }
    const share = Math.min(PRESS.most, PRESS.reach + PRESS.perLevel * (level - PRESS.from));
    return { time: 0, reach: SCREEN.width * share };
}

/** Where the press's face is now: the left edge of the room the hero has. */
export function pressEdge(press: Press | null): number {
    if (!press) {
        return 0;
    }
    return (press.reach * (1 - Math.cos((2 * Math.PI * press.time) / PRESS.period))) / 2;
}

/** Moves the press on by `dt`, pushing the hero before it. */
export function movePress(world: World, dt: number): void {
    if (!world.press) {
        return;
    }
    world.press.time += dt;
    world.hero.x = Math.max(world.hero.x, pressEdge(world.press));
}
