/**
 * The super weapons, which a power-up gives and the hero keeps, in one slot, until it fires them
 * with secondary fire (K or X), held. Fire is the guns' alone, so a super weapon is never spent
 * by firing the gun.
 *
 * - The beam lasts `BEAM.time` seconds of burning: they drain only while secondary fire is held,
 *   so none is lost in a quiet stretch. While it burns it takes the place of the held gun's shots,
 *   whatever the gun: a line from the muzzle to the right edge, or to the first husk in its way,
 *   burning everything in it every `BEAM.tick`, the boss and acid globs too. Let go, the gun fires
 *   again.
 * - The rockets are `ROCKET.count` shots. While secondary fire is held, one leaves every
 *   `ROCKET.cooldown`, beside the gun's shots while fire is held too, but only when there is
 *   something on screen to hit, so none is wasted on an empty sky. Each homes on the nearest of the
 *   swarm or the boss, turning at most `ROCKET.turn` a second, and bursts on the first thing it
 *   touches, a husk too, striking everything within `ROCKET.blast` of it.
 *
 * Either goes once spent, leaving the slot empty for the next.
 */

import { burst, clamp, cue, middleOf, overlaps, type Size, strike, strikeBoss } from "./combat";
import { sizeOf } from "./enemies";
import { huskAt, huskSize } from "./hazards";
import type { Input } from "./input";
import { BEAM, BOSS, GLOB, HERO, HUD, ROCKET, SCREEN } from "./tuning";
import type { Hero, Husk, Place, Shot, Special, World } from "./types";
import { muzzleOf } from "./weapons";

/** A box, by its top left corner and size. */
export type Box = Place & Size;

/**
 * Fires the hero's super weapon for a step of `dt` while secondary fire is held, and puts it away
 * once spent.
 */
export function fireSpecial(world: World, input: Input, dt: number): void {
    const special = world.hero.special;
    if (!special) {
        return;
    }
    special.cooldown = Math.max(0, special.cooldown - dt);
    if (special.kind === "beam") {
        burnBeam(world, special, input.secondary, dt);
    } else {
        launchRocket(world, special, input.secondary);
    }
    if (special.left <= 0) {
        world.hero.special = null;
    }
}

/**
 * Whether the beam burns now: in play, with secondary fire held. Its `firing` stays as play left
 * it through a banner or the victory screen, where it does not burn.
 */
export function beaming(world: World): boolean {
    const special = world.hero.special;
    return world.phase === "playing" && special?.kind === "beam" && special.firing;
}

/**
 * The box of a line `height` tall from `from`, the middle of its left end, to the right edge, or to
 * the first husk in its way: the beam's, and each of the pulse laser's (`zaps.ts`).
 */
export function lineBox(from: Place, height: number, husks: readonly Husk[]): Box {
    const y = from.y - Math.floor(height / 2);
    const line = { x: from.x, y, width: SCREEN.width - from.x, height };
    const ends = husks
        .filter((husk) => overlaps(line, line, husk, huskSize(husk)))
        .map((husk) => Math.max(from.x, husk.x));
    return { ...line, width: Math.min(SCREEN.width, ...ends) - from.x };
}

/** The beam's box from `hero`'s muzzle: to the right edge, or the first husk in its line. */
export function beamBox(hero: Hero, husks: readonly Husk[]): Box {
    return lineBox(muzzleOf(hero), BEAM.height, husks);
}

/** Strikes everything in a line's `box` for `damage`: the swarm in it, and the boss. */
export function strikeLine(world: World, box: Box, damage: number): void {
    const caught = world.enemies.filter((enemy) => overlaps(box, box, enemy, sizeOf(enemy.kind)));
    for (const enemy of caught) {
        strike(world, enemy, damage);
    }
    if (world.boss && overlaps(box, box, world.boss, BOSS)) {
        strikeBoss(world, damage);
    }
}

/** Burns the beam while `firing`, draining its seconds only then. */
function burnBeam(world: World, special: Special, firing: boolean, dt: number): void {
    special.firing = firing;
    if (!firing) {
        return;
    }
    special.left -= dt;
    if (special.cooldown > 0) {
        return;
    }
    special.cooldown = BEAM.tick;
    const box = beamBox(world.hero, world.husks);
    strikeLine(world, box, BEAM.damage);
    world.globs = world.globs.filter((glob) => !overlaps(box, box, glob, GLOB));
}

/** Launches a rocket while `firing`, when it is ready and there is something to hit. */
function launchRocket(world: World, special: Special, firing: boolean): void {
    if (!firing || special.cooldown > 0 || targetsOf(world).length === 0) {
        return;
    }
    special.cooldown = ROCKET.cooldown;
    special.left -= 1;
    const hero = world.hero;
    world.rockets.push({
        x: hero.x + HERO.muzzleX - ROCKET.width / 2,
        y: hero.y + HERO.muzzleY - ROCKET.height / 2,
        vx: ROCKET.speed,
        vy: 0,
    });
    cue(world, "rocket");
}

/** The middles of what a rocket may home on: the swarm on screen and the boss. */
function targetsOf(world: World): Place[] {
    const swarm = world.enemies
        .filter((enemy) => enemy.x < SCREEN.width)
        .map((enemy) => middleOf(enemy, sizeOf(enemy.kind)));
    const boss = world.boss && world.boss.x < SCREEN.width ? [middleOf(world.boss, BOSS)] : [];
    return [...swarm, ...boss];
}

/**
 * Moves the rockets on by `dt`, each turning toward the nearest target, and lets go of the gone.
 */
export function moveRockets(world: World, dt: number): void {
    if (world.rockets.length === 0) {
        return;
    }
    const targets = targetsOf(world);
    world.rockets = world.rockets.filter((rocket) => {
        steer(rocket, nearest(middleOf(rocket, ROCKET), targets), dt);
        rocket.x += rocket.vx * dt;
        rocket.y += rocket.vy * dt;
        return (
            rocket.x < SCREEN.width &&
            rocket.x + ROCKET.width > 0 &&
            rocket.y < SCREEN.height &&
            rocket.y + ROCKET.height > HUD.height
        );
    });
}

function nearest(from: Place, targets: readonly Place[]): Place | null {
    let best: Place | null = null;
    let bestDistance = Number.POSITIVE_INFINITY;
    for (const target of targets) {
        const distance = (target.x - from.x) ** 2 + (target.y - from.y) ** 2;
        if (distance < bestDistance) {
            best = target;
            bestDistance = distance;
        }
    }
    return best;
}

/** Turns `rocket` toward `target` by at most what it turns in `dt`. */
function steer(rocket: Shot, target: Place | null, dt: number): void {
    if (!target) {
        return;
    }
    const middle = middleOf(rocket, ROCKET);
    const heading = Math.atan2(rocket.vy, rocket.vx);
    const wanted = Math.atan2(target.y - middle.y, target.x - middle.x);
    const turn = Math.atan2(Math.sin(wanted - heading), Math.cos(wanted - heading));
    const angle = heading + clamp(turn, -ROCKET.turn * dt, ROCKET.turn * dt);
    rocket.vx = Math.cos(angle) * ROCKET.speed;
    rocket.vy = Math.sin(angle) * ROCKET.speed;
}

/** Bursts every rocket that touched the swarm, the boss or a husk. */
export function burstRockets(world: World): void {
    if (world.rockets.length === 0) {
        return;
    }
    const spent = world.rockets.filter((rocket) => touches(world, rocket));
    world.rockets = world.rockets.filter((rocket) => !spent.includes(rocket));
    for (const rocket of spent) {
        blast(world, middleOf(rocket, ROCKET));
    }
}

function touches(world: World, rocket: Shot): boolean {
    return (
        world.enemies.some((enemy) => overlaps(rocket, ROCKET, enemy, sizeOf(enemy.kind))) ||
        (world.boss !== null && overlaps(rocket, ROCKET, world.boss, BOSS)) ||
        huskAt(world.husks, rocket, ROCKET) !== undefined
    );
}

/** A rocket's burst at `centre`: everything within its reach is struck. */
function blast(world: World, centre: Place): void {
    burst(world, centre, "blast");
    cue(world, "blast");
    const reach = ROCKET.blast;
    const caught = world.enemies.filter((enemy) => near(centre, enemy, sizeOf(enemy.kind), reach));
    for (const enemy of caught) {
        strike(world, enemy, ROCKET.damage);
    }
    if (world.boss && near(centre, world.boss, BOSS, reach)) {
        strikeBoss(world, ROCKET.bossDamage);
    }
}

/** Whether a box comes within `reach` of `centre`. */
function near(centre: Place, place: Place, size: Size, reach: number): boolean {
    const dx = centre.x - clamp(centre.x, place.x, place.x + size.width);
    const dy = centre.y - clamp(centre.y, place.y, place.y + size.height);
    return dx * dx + dy * dy <= reach * reach;
}
