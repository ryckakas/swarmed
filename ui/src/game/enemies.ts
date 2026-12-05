/**
 * The swarm's kinds and how each moves.
 *
 * - A skitter rushes left and drifts toward the hero's height, slowly enough to dodge.
 * - A spitter flies in to a spot in the right part of the screen, hovers there on a sine path and
 *   spits an acid glob at the hero every 2 s, the first at a random time so a group does not
 *   spit as one.
 * - A carapace crawls in, slow and tanky, swaying a little.
 *
 * Anything that leaves by the left edge is gone, unscored: the wave is cleared without it.
 */

import { between, type Rng, random } from "./rng";
import { CARAPACE, GLOB, HERO, HUD, SCREEN, SKITTER, SPITTER } from "./tuning";
import type { Enemy, EnemyKind, Hero, Shot, Spawn } from "./types";

const KINDS = { skitter: SKITTER, spitter: SPITTER, carapace: CARAPACE } as const;

/** A kind's size. */
export function sizeOf(kind: EnemyKind): { width: number; height: number } {
    return KINDS[kind];
}

/** What killing one of `kind` scores. */
export function pointsFor(kind: EnemyKind): number {
    return KINDS[kind].points;
}

/** An enemy entering from `spawn`. */
export function enemyFrom(spawn: Spawn, rng: Rng): Enemy {
    return {
        kind: spawn.kind,
        x: spawn.x,
        y: spawn.y,
        baseY: spawn.y,
        hp: KINDS[spawn.kind].hp,
        age: 0,
        phase: spawn.phase,
        path: spawn.path,
        timer: random(rng) * SPITTER.spitEvery,
        hoverX: SCREEN.width * between(rng, SPITTER.hoverMin, SPITTER.hoverMax),
        flash: 0,
    };
}

/** Moves `enemy` on by `dt`; returns the glob it spat, if it did. */
export function moveEnemy(enemy: Enemy, hero: Hero, dt: number): Shot | null {
    enemy.age += dt;
    enemy.flash = Math.max(0, enemy.flash - dt);
    switch (enemy.kind) {
        case "skitter":
            moveSkitter(enemy, hero, dt);
            return null;
        case "spitter":
            return moveSpitter(enemy, hero, dt);
        case "carapace":
            enemy.x -= CARAPACE.speed * dt;
            enemy.y = sway(enemy, CARAPACE);
            return null;
        default:
            return null;
    }
}

/** Whether `enemy` has left by the left edge. */
export function escaped(enemy: Enemy): boolean {
    return enemy.x + sizeOf(enemy.kind).width < 0;
}

function moveSkitter(enemy: Enemy, hero: Hero, dt: number): void {
    enemy.x -= SKITTER.speed * dt;
    const aim = hero.y + HERO.height / 2 - SKITTER.height / 2;
    const reach = SKITTER.homing * dt;
    enemy.baseY += Math.max(-reach, Math.min(reach, aim - enemy.baseY));
    enemy.y = enemy.path === "sine" ? sway(enemy, SKITTER) : enemy.baseY;
    enemy.y = Math.max(HUD.height, Math.min(SCREEN.height - SKITTER.height, enemy.y));
}

function moveSpitter(enemy: Enemy, hero: Hero, dt: number): Shot | null {
    if (enemy.x > enemy.hoverX) {
        enemy.x = Math.max(enemy.hoverX, enemy.x - SPITTER.speed * dt);
    }
    enemy.y = sway(enemy, SPITTER);
    enemy.timer -= dt;
    if (enemy.timer > 0 || enemy.x > SCREEN.width - SPITTER.width) {
        return null;
    }
    enemy.timer = SPITTER.spitEvery;
    return aimedGlob(enemy.x, enemy.y + SPITTER.height / 2, hero);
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
