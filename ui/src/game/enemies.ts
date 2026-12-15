/**
 * The swarm's kinds and how each moves.
 *
 * - A mite, the least, buzzes left in a cloud and drifts a little toward the hero's height.
 * - A skitter rushes left and drifts toward the hero's height, slowly enough to dodge.
 * - A spitter flies in to a spot in the right part of the screen, hovers there on a sine path and
 *   spits an acid glob at the hero every 2.4 s, the first at a random time so a group does not
 *   spit as one.
 * - A carapace crawls in, slow and tanky, swaying a little.
 * - A stinger flies in to a spot at the right, lines up on the hero's height, holds still for a
 *   moment (`telling`, which the screen marks) and darts across the whole screen.
 * - A hatcher drifts slowly across, hatching mites as it goes and bursting into more when killed.
 *
 * Mites, skitters and stingers are gone on touching the hero, at the cost of a pip; the others
 * stay. Anything that leaves by the left edge is gone, unscored: the wave is cleared without it.
 *
 * Every unit has a resilience rank, from its level (`rankOf`): each rank up gives it half its
 * kind's health more, and shows as its colour (`sprites.ts`).
 */

import { between, type Rng, random } from "./rng";
import {
    CARAPACE,
    GLOB,
    HATCHER,
    HERO,
    HUD,
    MITE,
    RANK,
    SCREEN,
    SKITTER,
    SPITTER,
    STINGER,
} from "./tuning";
import type { Deeds, Enemy, EnemyKind, Hero, Shot, Spawn } from "./types";

/** What the rules read of every kind. */
interface Kind {
    readonly width: number;
    readonly height: number;
    readonly hp: number;
    readonly points: number;
    readonly group: number;
    readonly drop: number;
}

const KINDS: Readonly<Record<EnemyKind, Kind>> = {
    mite: MITE,
    skitter: SKITTER,
    spitter: SPITTER,
    carapace: CARAPACE,
    stinger: STINGER,
    hatcher: HATCHER,
};

/** The kinds that are gone on touching the hero. */
const RAMMERS: ReadonlySet<EnemyKind> = new Set<EnemyKind>(["mite", "skitter", "stinger"]);

/** A kind's size. */
export function sizeOf(kind: EnemyKind): { width: number; height: number } {
    return KINDS[kind];
}

/** What killing one of `kind` at `rank` scores: as much more per rank as its health grew. */
export function pointsFor(kind: EnemyKind, rank: number): number {
    const points = KINDS[kind].points;
    return points + Math.round(points * RANK.hpGrowth * rank);
}

/** The most of `kind` that enter together. */
export function groupOf(kind: EnemyKind): number {
    return KINDS[kind].group;
}

/** What a kill of `kind` multiplies the level's drop chance by. */
export function dropOf(kind: EnemyKind): number {
    return KINDS[kind].drop;
}

/** Whether one of `kind` is gone on touching the hero. */
export function rams(kind: EnemyKind): boolean {
    return RAMMERS.has(kind);
}

/** The resilience rank of `level`'s units: 0 on level 1, one more a level, up to `RANK.top`. */
export function rankOf(level: number): number {
    return Math.max(0, Math.min(RANK.top, level - 1));
}

/** The health of one of `kind` at `rank`: its kind's, and half that more per rank, rounded. */
export function hpOf(kind: EnemyKind, rank: number): number {
    const hp = KINDS[kind].hp;
    return hp + Math.round(hp * RANK.hpGrowth * rank);
}

/** An enemy entering from `spawn`, numbered `id` in its run (`enlist` in `combat.ts` gives it). */
export function enemyFrom(spawn: Spawn, rng: Rng, id: number): Enemy {
    const draw = random(rng);
    return {
        id,
        kind: spawn.kind,
        rank: spawn.rank,
        x: spawn.x,
        y: spawn.y,
        baseY: spawn.y,
        hp: hpOf(spawn.kind, spawn.rank),
        age: 0,
        phase: spawn.phase,
        path: spawn.path,
        timer: firstTimer(spawn.kind, draw),
        hoverX: hoverOf(spawn.kind, rng),
        flash: 0,
    };
}

/** When a kind first acts, from a draw in [0, 1), so a group does not act as one. */
function firstTimer(kind: EnemyKind, draw: number): number {
    switch (kind) {
        case "spitter":
            return draw * SPITTER.spitEvery;
        case "stinger":
            return STINGER.aim + draw * STINGER.aimJitter;
        case "hatcher":
            return draw * HATCHER.hatchEvery;
        default:
            return 0;
    }
}

/** Where a kind that stops at the right stops. */
function hoverOf(kind: EnemyKind, rng: Rng): number {
    const range = kind === "stinger" ? STINGER : SPITTER;
    return SCREEN.width * between(rng, range.hoverMin, range.hoverMax);
}

/** Moves `enemy` on by `dt`, adding what it sends out to `deeds`. */
export function moveEnemy(enemy: Enemy, hero: Hero, dt: number, deeds: Deeds): void {
    enemy.age += dt;
    enemy.flash = Math.max(0, enemy.flash - dt);
    switch (enemy.kind) {
        case "mite":
            moveCrawler(enemy, hero, dt, MITE);
            return;
        case "skitter":
            moveCrawler(enemy, hero, dt, SKITTER);
            return;
        case "spitter":
            moveSpitter(enemy, hero, dt, deeds);
            return;
        case "carapace":
            enemy.x -= CARAPACE.speed * dt;
            enemy.y = sway(enemy, CARAPACE);
            return;
        case "stinger":
            moveStinger(enemy, hero, dt);
            return;
        case "hatcher":
            moveHatcher(enemy, dt, deeds);
            return;
        default:
            return;
    }
}

/** Whether `enemy` has left by the left edge. */
export function escaped(enemy: Enemy): boolean {
    return enemy.x + sizeOf(enemy.kind).width < 0;
}

/** Whether `enemy` is a stinger holding still before its dart, which the screen marks. */
export function telling(enemy: Enemy): boolean {
    return (
        enemy.kind === "stinger" &&
        enemy.x <= enemy.hoverX &&
        enemy.timer > 0 &&
        enemy.timer <= STINGER.tell
    );
}

/** What a killed `enemy` leaves behind: a hatcher's mites. */
export function remainsOf(enemy: Enemy): Spawn[] {
    return enemy.kind === "hatcher" ? hatchlings(enemy, HATCHER.burst) : [];
}

/** How a mite or a skitter moves: left, homing on the hero's height, on its path. */
interface Crawler {
    readonly height: number;
    readonly speed: number;
    readonly homing: number;
    readonly sineAmplitude: number;
    readonly sineSpeed: number;
}

function moveCrawler(enemy: Enemy, hero: Hero, dt: number, kind: Crawler): void {
    enemy.x -= kind.speed * dt;
    const aim = hero.y + HERO.height / 2 - kind.height / 2;
    const reach = kind.homing * dt;
    enemy.baseY += Math.max(-reach, Math.min(reach, aim - enemy.baseY));
    enemy.y = enemy.path === "sine" ? sway(enemy, kind) : enemy.baseY;
    enemy.y = Math.max(HUD.height, Math.min(SCREEN.height - kind.height, enemy.y));
}

function moveSpitter(enemy: Enemy, hero: Hero, dt: number, deeds: Deeds): void {
    if (enemy.x > enemy.hoverX) {
        enemy.x = Math.max(enemy.hoverX, enemy.x - SPITTER.speed * dt);
    }
    enemy.y = sway(enemy, SPITTER);
    enemy.timer -= dt;
    if (enemy.timer > 0 || enemy.x > SCREEN.width - SPITTER.width) {
        return;
    }
    enemy.timer = SPITTER.spitEvery;
    deeds.globs.push(aimedGlob(enemy.x, enemy.y + SPITTER.height / 2, hero));
}

function moveStinger(enemy: Enemy, hero: Hero, dt: number): void {
    if (enemy.timer <= 0) {
        enemy.x -= STINGER.dashSpeed * dt;
        return;
    }
    if (enemy.x > enemy.hoverX) {
        enemy.x = Math.max(enemy.hoverX, enemy.x - STINGER.speed * dt);
        return;
    }
    enemy.timer -= dt;
    if (enemy.timer > STINGER.tell) {
        const aim = hero.y + HERO.height / 2 - STINGER.height / 2;
        const reach = STINGER.track * dt;
        enemy.y += Math.max(-reach, Math.min(reach, aim - enemy.y));
        enemy.baseY = enemy.y;
    }
}

function moveHatcher(enemy: Enemy, dt: number, deeds: Deeds): void {
    enemy.x -= HATCHER.speed * dt;
    enemy.y = sway(enemy, HATCHER);
    if (enemy.x > SCREEN.width - HATCHER.width) {
        return;
    }
    enemy.timer -= dt;
    if (enemy.timer <= 0) {
        enemy.timer = HATCHER.hatchEvery;
        deeds.brood.push(...hatchlings(enemy, HATCHER.hatch));
    }
}

/** `count` mites leaving `enemy`'s middle, of its rank, fanned out over its height. */
function hatchlings(enemy: Enemy, count: number): Spawn[] {
    const size = sizeOf(enemy.kind);
    const x = enemy.x + size.width / 2 - MITE.width / 2;
    const middle = enemy.y + size.height / 2 - MITE.height / 2;
    return Array.from({ length: count }, (_, index) => ({
        at: 0,
        kind: "mite",
        rank: enemy.rank,
        x,
        y: Math.max(
            HUD.height,
            Math.min(
                SCREEN.height - MITE.height,
                middle + (index - (count - 1) / 2) * HATCHER.spread,
            ),
        ),
        path: "sine",
        phase: index,
    }));
}

function sway(
    enemy: Enemy,
    kind: { readonly sineAmplitude: number; readonly sineSpeed: number },
): number {
    return enemy.baseY + kind.sineAmplitude * Math.sin(enemy.phase + enemy.age * kind.sineSpeed);
}

/** A glob from (`x`, `y`) toward the hero's middle. */
export function aimedGlob(x: number, y: number, hero: Hero): Shot {
    return globAt(x, y, angleTo(x, y, hero));
}

/** A glob from (`x`, `y`) flying at `angle` (0 is to the right). */
export function globAt(x: number, y: number, angle: number): Shot {
    return {
        x: x - GLOB.width / 2,
        y: y - GLOB.height / 2,
        vx: Math.cos(angle) * GLOB.speed,
        vy: Math.sin(angle) * GLOB.speed,
    };
}

/** The angle from (`x`, `y`) to the hero's middle. */
export function angleTo(x: number, y: number, hero: Hero): number {
    return Math.atan2(hero.y + HERO.height / 2 - y, hero.x + HERO.width / 2 - x);
}
