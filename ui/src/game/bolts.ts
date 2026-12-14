/**
 * The hero's bolts in flight: the blaster's bolts, the slug gun's slugs, the flak cannon's shells
 * and the shards they burst into, and the ripple gun's ripples (`volley` in `weapons.ts` fires
 * them).
 *
 * Each flies straight on until it leaves the screen or has flown its range, a ripple weaving either
 * side of its line as it goes. A ripple has left only once its line has, so one fired along an edge
 * weaves out past it and back. A shell whose fuse has run out bursts into shards flying out all
 * round, which fade after a short way.
 *
 * What a bolt touches of the swarm or the boss it strikes for its damage, and stops there, but for
 * two. A slug that kills flies on with the damage the kill left, through as many as that kills,
 * nearest first, and stops at the first it does not kill, and at the boss. A shell that touches the
 * swarm or the boss strikes it and bursts there into its shards. On a husk a bolt ends in a spark
 * and a shell bursts (`blockShots` in `hazards.ts`).
 *
 * The shards strike whatever they reach, the one the shell burst on as well: a direct hit lands
 * the shell and most of its shards on one target. That is meant. The flak cannon is a short-range
 * gun of high damage by the user's choice, its fuse and shards reaching under half the screen and
 * making the player close in on the swarm to use it: the risk is the price of the damage
 * (`FLAK_CANNON` in `tuning.ts`).
 */

import { cue, inPlay, middleOf, overlaps, strike, strikeBoss } from "./combat";
import { sizeOf } from "./enemies";
import { BOSS, FLAK_CANNON, RIPPLE_GUN } from "./tuning";
import type { Bolt, Enemy, Place, World } from "./types";
import { BOLTS, boltOf } from "./weapons";

/**
 * Moves the hero's bolts on by `dt`, and lets go of those gone from the screen or at the end of
 * their range, a shell at the end of its fuse bursting into shards.
 */
export function moveBolts(world: World, dt: number): void {
    const fused: Bolt[] = [];
    world.bolts = world.bolts.filter((bolt) => {
        fly(bolt, dt);
        if (!inPlay(lineOf(bolt), BOLTS[bolt.kind])) {
            return false;
        }
        if (bolt.range > 0) {
            return true;
        }
        if (bolt.kind === "shell") {
            fused.push(bolt);
        }
        return false;
    });
    burstAll(world, fused);
}

/**
 * Where a bolt would be on its line: a ripple's place without its weave, the rest where they are.
 * Whether a bolt has left is judged by it, so a ripple weaving past an edge comes back.
 */
function lineOf(bolt: Bolt): Place {
    if (bolt.kind !== "ripple") {
        return bolt;
    }
    return { x: bolt.x, y: bolt.y - RIPPLE_GUN.amplitude * Math.sin(bolt.phase) };
}

/** Moves a bolt on by `dt`, spending its range; a ripple weaves about its line as it goes. */
function fly(bolt: Bolt, dt: number): void {
    bolt.x += bolt.vx * dt;
    bolt.y += bolt.vy * dt;
    bolt.range -= Math.hypot(bolt.vx, bolt.vy) * dt;
    if (bolt.kind === "ripple") {
        // Moved by the weave's change alone, so it never drifts off its line.
        const phase = bolt.phase + RIPPLE_GUN.weave * dt;
        bolt.y += RIPPLE_GUN.amplitude * (Math.sin(phase) - Math.sin(bolt.phase));
        bolt.phase = phase % (2 * Math.PI);
    }
}

/** Bursts a flak shell where it is into its shards, flying out all round. */
export function burstShell(world: World, shell: Place): void {
    const { shard } = FLAK_CANNON;
    const middle = middleOf(shell, BOLTS.shell);
    const corner = { x: middle.x - shard.width / 2, y: middle.y - shard.height / 2 };
    for (let index = 0; index < shard.count; index += 1) {
        const angle = (2 * Math.PI * index) / shard.count;
        const vx = Math.cos(angle) * shard.speed;
        const vy = Math.sin(angle) * shard.speed;
        world.bolts.push(boltOf("shard", corner, vx, vy));
    }
    cue(world, "flak");
}

function burstAll(world: World, shells: readonly Bolt[]): void {
    for (const shell of shells) {
        burstShell(world, shell);
    }
}

/**
 * Strikes the swarm with the bolts that touch it: each strikes the first it touches and stops, a
 * shell bursting there, but a slug, which flies on while it kills.
 */
export function hitSwarm(world: World): void {
    const burst: Bolt[] = [];
    world.bolts = world.bolts.filter((bolt) => {
        if (bolt.kind === "slug") {
            return punch(world, bolt);
        }
        const enemy = world.enemies.find((one) => touches(bolt, one));
        if (!enemy) {
            return true;
        }
        strike(world, enemy, bolt.damage);
        if (bolt.kind === "shell") {
            burst.push(bolt);
        }
        return false;
    });
    burstAll(world, burst);
}

function touches(bolt: Bolt, enemy: Enemy): boolean {
    return overlaps(bolt, BOLTS[bolt.kind], enemy, sizeOf(enemy.kind));
}

/**
 * Strikes what a slug touches, nearest first, spending on each the health it had; whether the slug
 * flies on, which it does while it has damage left: a kill that left none spends it, and one it
 * does not kill stops it.
 */
function punch(world: World, slug: Bolt): boolean {
    const touched = world.enemies.filter((one) => touches(slug, one)).sort((a, b) => a.x - b.x);
    for (const enemy of touched) {
        if (slug.damage <= 0) {
            break;
        }
        const health = enemy.hp;
        strike(world, enemy, slug.damage);
        slug.damage -= health;
    }
    return slug.damage > 0;
}

/**
 * Strikes the boss with the bolts that touch her while she stands, each spent on her, a shell
 * bursting there. The world sees to her end.
 */
export function hitBoss(world: World): void {
    const boss = world.boss;
    if (!boss) {
        return;
    }
    const burst: Bolt[] = [];
    world.bolts = world.bolts.filter((bolt) => {
        if (boss.hp <= 0 || !overlaps(bolt, BOLTS[bolt.kind], boss, BOSS)) {
            return true;
        }
        strikeBoss(world, bolt.damage);
        if (bolt.kind === "shell") {
            burst.push(bolt);
        }
        return false;
    });
    burstAll(world, burst);
}
