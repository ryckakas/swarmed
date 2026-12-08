/**
 * The guns that strike at once, the pulse laser and the arc caster, and the traces they leave.
 *
 * A pulse is lines drawn at once from the muzzle, one at each of its tier's heights, each to the
 * right edge or to the first husk in its way, as the beam's line is (`lineBox` in `supers.ts`).
 * Each strikes everything in it, the boss too, once: a thing two lines cross is struck twice.
 * Unlike the beam it leaves acid alone.
 *
 * An arc strikes the nearest of the swarm or the boss on screen and ahead of the muzzle, within
 * `ARC_CASTER.reach` of it, then leaps on as often as its tier gives, each time to the nearest not
 * yet struck within `ARC_CASTER.leap` of the last. It is the one shot husks do not stop: lightning
 * leaps over them. With nothing in its reach it does not fire, as the rockets do not, so no time is
 * lost on an empty sky.
 *
 * Each leaves a trace of the line it struck along (`Trace`), aged as bursts are, for drawing alone.
 */

import { clamp, middleOf, type Size, strike, strikeBoss } from "./combat";
import { sizeOf } from "./enemies";
import { lineBox, strikeLine } from "./supers";
import { ARC_CASTER, type ArcTier, BOSS, PULSE_LASER, type PulseTier, SCREEN } from "./tuning";
import type { Enemy, Place, TraceKind, World } from "./types";
import { muzzleOf, tierIn } from "./weapons";

/** One of the swarm, or the boss (no `enemy`), as an arc finds it. */
interface Target {
    readonly enemy: Enemy | null;
    readonly place: Place;
    readonly size: Size;
}

/** Fires a pulse from the hero's muzzle: a line at each of its tier's heights, striking at once. */
export function pulse(world: World): void {
    const muzzle = muzzleOf(world.hero);
    const { lines } = tierIn<PulseTier>(PULSE_LASER.tiers, world.hero.tier);
    for (const dy of lines) {
        const from = { x: muzzle.x, y: muzzle.y + dy };
        const box = lineBox(from, PULSE_LASER.height, world.husks);
        strikeLine(world, box, PULSE_LASER.damage);
        const end = { x: box.x + box.width, y: from.y };
        leaveTrace(world, "pulse", [from, end], PULSE_LASER.life);
    }
}

/**
 * Fires an arc from the hero's muzzle, when something is in its reach: the nearest ahead struck,
 * then each leap on. Whether it fired.
 */
export function arc(world: World): boolean {
    const muzzle = muzzleOf(world.hero);
    const ahead = targetsOf(world).filter((one) => middleOf(one.place, one.size).x >= muzzle.x);
    const first = nearest(muzzle, ahead, ARC_CASTER.reach);
    if (!first) {
        return false;
    }
    const { leaps } = tierIn<ArcTier>(ARC_CASTER.tiers, world.hero.tier);
    const points = [muzzle, hit(world, first)];
    const struck = [first];
    let last = first;
    for (let leap = 0; leap < leaps; leap += 1) {
        const left = targetsOf(world).filter((one) => !struck.some((was) => same(was, one)));
        const next = nearest(middleOf(last.place, last.size), left, ARC_CASTER.leap);
        if (!next) {
            break;
        }
        points.push(hit(world, next));
        struck.push(next);
        last = next;
    }
    leaveTrace(world, "arc", points, ARC_CASTER.life);
    return true;
}

/** What an arc may strike: the swarm on screen, and the boss while she stands. */
function targetsOf(world: World): Target[] {
    const swarm: Target[] = world.enemies
        .filter((enemy) => enemy.x < SCREEN.width)
        .map((enemy) => ({ enemy, place: enemy, size: sizeOf(enemy.kind) }));
    const boss = world.boss;
    if (boss && boss.hp > 0 && boss.x < SCREEN.width) {
        swarm.push({ enemy: null, place: boss, size: BOSS });
    }
    return swarm;
}

function same(a: Target, b: Target): boolean {
    return a.enemy === b.enemy;
}

/** The target nearest `from`, by the nearest point of its box, within `reach` of it. */
function nearest(from: Place, targets: readonly Target[], reach: number): Target | undefined {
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

/** Strikes a target for the arc's damage; returns its middle, where the arc reached it. */
function hit(world: World, target: Target): Place {
    const middle = middleOf(target.place, target.size);
    if (target.enemy) {
        strike(world, target.enemy, ARC_CASTER.damage);
    } else {
        strikeBoss(world, ARC_CASTER.damage);
    }
    return middle;
}

function leaveTrace(world: World, kind: TraceKind, points: Place[], life: number): void {
    world.traces.push({ kind, points, age: 0, life });
}

/** Ages the traces by `dt`, and lets go of those faded. */
export function ageTraces(world: World, dt: number): void {
    for (const trace of world.traces) {
        trace.age += dt;
    }
    world.traces = world.traces.filter((trace) => trace.age < trace.life);
}
