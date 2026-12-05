/**
 * A run of the game as pure data, and the rules that move it on.
 *
 * `step(world, input, dt)` moves a world on by `dt` with the keys held; `press(world, action)`
 * takes a key pressed once (start, pause, resume). Neither touches the DOM, the clock or
 * `Math.random`: the world carries its own seeded generator, so the same seed and the same keys
 * give the same run, and Vitest plays the rules through.
 *
 * A run: the title, then a level's banner ("Sector N"), then four waves and the boss. A wave is
 * cleared when all it sent are dead or gone, and the next starts; the boss beaten, the next
 * level's banner shows and the hero gets two pips back. After level 3's boss a victory screen;
 * Enter carries on into bigger levels. No pips left is game over.
 *
 * Paused is a flag over the banner or play, not a phase of its own: a paused world does not
 * change at all, and only the player resumes it (P, Enter, Space or a click), never anything else.
 */

import { angerOf, moveBoss, newBoss } from "./boss";
import { enemyFrom, escaped, moveEnemy, pointsFor, sizeOf } from "./enemies";
import type { Action, Input } from "./input";
import { applyPickup, dropKind, drops } from "./pickups";
import { seeded } from "./rng";
import { BOLT, BOSS, BURST, FLASH, GLOB, HERO, HUD, LEVEL, PICKUP, SCREEN } from "./tuning";
import type { BurstKind, Enemy, Place, Shot, World } from "./types";
import { type Entry, levelPlan, spawnQueue } from "./waves";
import { tierOf, volley } from "./weapons";

export type { World } from "./types";

/** A world on the title screen, with its generator seeded by `seed` and the best so far. */
export function newWorld(seed: number, best: number): World {
    return { ...freshRun(), phase: "title", best, rng: seeded(seed) };
}

/** The level and wave the world is on, from its plan. */
export function entryOf(world: World): Entry {
    const plan = levelPlan(world.level);
    return plan[Math.min(world.wave, plan.length - 1)] ?? { kind: "boss", level: world.level };
}

/** Whether the world moves when stepped: a banner or play, not paused. */
export function isRunning(world: World): boolean {
    return !world.paused && (world.phase === "banner" || world.phase === "playing");
}

/** Pauses a running world; does nothing to one that is not running. */
export function pause(world: World): void {
    if (isRunning(world)) {
        world.paused = true;
    }
}

/** Resumes a paused world. Only the player does this. */
export function resume(world: World): void {
    world.paused = false;
}

/** Takes a key pressed once. */
export function press(world: World, action: Action): void {
    if (world.paused) {
        if (action === "pause" || action === "confirm" || action === "fire") {
            resume(world);
        }
        return;
    }
    if (action === "pause" || action === "halt") {
        pause(world);
        return;
    }
    if (action !== "confirm") {
        return;
    }
    if (world.phase === "title" || world.phase === "over") {
        startRun(world);
    } else if (world.phase === "victory") {
        nextLevel(world);
    }
}

/** Moves the world on by `dt` seconds with the keys in `input` held. */
export function step(world: World, input: Input, dt: number): void {
    if (world.paused) {
        return;
    }
    if (world.phase === "banner") {
        stepBanner(world, input, dt);
    } else if (world.phase === "playing") {
        stepPlay(world, input, dt);
    }
}

function freshRun(): Omit<World, "phase" | "best" | "rng"> {
    return {
        paused: false,
        time: 0,
        level: 1,
        wave: 0,
        waveTime: 0,
        banner: 0,
        score: 0,
        hero: {
            x: HERO.startX,
            y: (HUD.height + SCREEN.height - HERO.height) / 2,
            pips: HERO.pips,
            tier: 1,
            cooldown: 0,
            invulnerable: 0,
            shield: 0,
            flash: 0,
        },
        bolts: [],
        globs: [],
        enemies: [],
        queue: [],
        boss: null,
        pickups: [],
        bursts: [],
        lastKill: null,
    };
}

function startRun(world: World): void {
    Object.assign(world, freshRun());
    showBanner(world);
}

function showBanner(world: World): void {
    world.phase = "banner";
    world.banner = LEVEL.banner;
    world.wave = 0;
}

function nextLevel(world: World): void {
    world.level += 1;
    world.hero.pips = Math.min(HERO.pips, world.hero.pips + LEVEL.heal);
    showBanner(world);
}

function stepBanner(world: World, input: Input, dt: number): void {
    world.time += dt;
    moveHero(world, input, dt);
    moveShots(world, dt);
    ageBursts(world, dt);
    world.banner -= dt;
    if (world.banner <= 0) {
        world.phase = "playing";
        startEntry(world);
    }
}

function startEntry(world: World): void {
    const entry = entryOf(world);
    world.waveTime = 0;
    if (entry.kind === "boss") {
        world.boss = newBoss(world.level);
        world.queue = [];
    } else {
        world.queue = spawnQueue(entry.counts, world.rng);
    }
}

function stepPlay(world: World, input: Input, dt: number): void {
    world.time += dt;
    world.waveTime += dt;
    moveHero(world, input, dt);
    release(world);
    moveShots(world, dt);
    moveSwarm(world, dt);
    moveTheBoss(world, dt);
    movePickups(world, dt);
    hitSwarm(world);
    hitBoss(world);
    hitHero(world);
    takePickups(world);
    ageBursts(world, dt);
    checkCleared(world);
}

function moveHero(world: World, input: Input, dt: number): void {
    const hero = world.hero;
    const dx = Number(input.right) - Number(input.left);
    const dy = Number(input.down) - Number(input.up);
    const scale = dx !== 0 && dy !== 0 ? Math.SQRT1_2 : 1;
    hero.x = clamp(hero.x + dx * scale * HERO.speed * dt, 0, heroRight());
    hero.y = clamp(hero.y + dy * scale * HERO.speed * dt, HUD.height, SCREEN.height - HERO.height);
    hero.cooldown = Math.max(0, hero.cooldown - dt);
    hero.invulnerable = Math.max(0, hero.invulnerable - dt);
    hero.shield = Math.max(0, hero.shield - dt);
    hero.flash = Math.max(0, hero.flash - dt);
    if (input.fire && hero.cooldown <= 0) {
        world.bolts.push(...volley(hero));
        hero.cooldown = tierOf(hero.tier).cooldown;
        hero.flash = HERO.flash;
    }
}

/** The furthest right the hero's left edge goes: the hero keeps to the left part. */
export function heroRight(): number {
    return SCREEN.width * HERO.zone - HERO.width;
}

function release(world: World): void {
    const due = world.queue.filter((spawn) => spawn.at <= world.waveTime);
    if (due.length === 0) {
        return;
    }
    world.queue = world.queue.filter((spawn) => spawn.at > world.waveTime);
    world.enemies.push(...due.map((spawn) => enemyFrom(spawn, world.rng)));
}

function moveShots(world: World, dt: number): void {
    world.bolts = world.bolts.filter((bolt) => fly(bolt, dt, BOLT));
    world.globs = world.globs.filter((glob) => fly(glob, dt, GLOB));
}

/** Moves a shot; whether it is still on screen. */
function fly(shot: Shot, dt: number, size: { width: number; height: number }): boolean {
    shot.x += shot.vx * dt;
    shot.y += shot.vy * dt;
    return (
        shot.x < SCREEN.width &&
        shot.x + size.width > 0 &&
        shot.y < SCREEN.height &&
        shot.y + size.height > HUD.height
    );
}

function moveSwarm(world: World, dt: number): void {
    for (const enemy of world.enemies) {
        const glob = moveEnemy(enemy, world.hero, dt);
        if (glob) {
            world.globs.push(glob);
        }
    }
    world.enemies = world.enemies.filter((enemy) => !escaped(enemy));
}

function moveTheBoss(world: World, dt: number): void {
    if (!world.boss) {
        return;
    }
    const deeds = moveBoss(world.boss, world.level, world.hero, dt);
    world.globs.push(...deeds.globs);
    world.enemies.push(...deeds.brood.map((spawn) => enemyFrom(spawn, world.rng)));
}

function movePickups(world: World, dt: number): void {
    for (const pickup of world.pickups) {
        pickup.x -= PICKUP.speed * dt;
    }
    world.pickups = world.pickups.filter((pickup) => pickup.x + PICKUP.width > 0);
}

function hitSwarm(world: World): void {
    world.bolts = world.bolts.filter((bolt) => {
        const enemy = world.enemies.find((one) => overlaps(bolt, BOLT, one, sizeOf(one.kind)));
        if (!enemy) {
            return true;
        }
        enemy.hp -= BOLT.damage;
        enemy.flash = FLASH;
        if (enemy.hp <= 0) {
            kill(world, enemy);
        }
        return false;
    });
}

function kill(world: World, enemy: Enemy): void {
    world.enemies = world.enemies.filter((one) => one !== enemy);
    const size = sizeOf(enemy.kind);
    const middle = { x: enemy.x + size.width / 2, y: enemy.y + size.height / 2 };
    score(world, pointsFor(enemy.kind));
    burst(world, middle, enemy.kind === "spitter" ? "acid" : "swarm");
    world.lastKill = middle;
    if (drops(world.rng)) {
        dropAt(world, middle);
    }
}

function hitBoss(world: World): void {
    const boss = world.boss;
    if (!boss) {
        return;
    }
    world.bolts = world.bolts.filter((bolt) => {
        if (boss.hp <= 0 || !overlaps(bolt, BOLT, boss, BOSS)) {
            return true;
        }
        boss.hp -= BOLT.damage;
        boss.flash = FLASH;
        return false;
    });
    if (boss.hp <= 0) {
        bossDown(world);
    }
}

function bossDown(world: World): void {
    const boss = world.boss;
    if (!boss) {
        return;
    }
    score(world, BOSS.pointsPerLevel * world.level);
    burst(world, { x: boss.x + BOSS.width / 2, y: boss.y + BOSS.height / 2 }, "boss");
    for (const enemy of world.enemies) {
        burst(world, enemy, "swarm");
    }
    world.boss = null;
    world.enemies = [];
    world.globs = [];
    world.bolts = [];
    if (world.level === LEVEL.victoryAfter) {
        world.phase = "victory";
    } else {
        nextLevel(world);
    }
}

function hitHero(world: World): void {
    const hero = world.hero;
    const touching = world.enemies.filter((enemy) =>
        overlaps(hero, HERO, enemy, sizeOf(enemy.kind)),
    );
    for (const enemy of touching) {
        hurt(world);
        if (enemy.kind === "skitter") {
            world.enemies = world.enemies.filter((one) => one !== enemy);
            burst(world, enemy, "swarm");
        }
    }
    if (world.boss && overlaps(hero, HERO, world.boss, BOSS)) {
        hurt(world);
    }
    const hits = world.globs.filter((glob) => overlaps(hero, HERO, glob, GLOB));
    if (hits.length > 0) {
        world.globs = world.globs.filter((glob) => !hits.includes(glob));
        hurt(world);
    }
}

/** Costs the hero a pip, unless shielded or still blinking from the last hit. */
function hurt(world: World): void {
    const hero = world.hero;
    if (hero.invulnerable > 0 || hero.shield > 0 || world.phase !== "playing") {
        return;
    }
    hero.pips -= 1;
    hero.invulnerable = HERO.invulnerable;
    burst(world, { x: hero.x + HERO.width / 2, y: hero.y + HERO.height / 2 }, "hero");
    if (hero.pips <= 0) {
        world.phase = "over";
    }
}

function takePickups(world: World): void {
    const taken = world.pickups.filter((pickup) => overlaps(world.hero, HERO, pickup, PICKUP));
    for (const pickup of taken) {
        score(world, applyPickup(world.hero, pickup.kind));
    }
    world.pickups = world.pickups.filter((pickup) => !taken.includes(pickup));
}

function checkCleared(world: World): void {
    const entry = entryOf(world);
    if (world.phase !== "playing" || entry.kind !== "wave") {
        return;
    }
    if (world.queue.length > 0 || world.enemies.length > 0) {
        return;
    }
    dropAt(world, world.lastKill ?? { x: SCREEN.width * HERO.zone, y: SCREEN.height / 2 });
    world.wave += 1;
    startEntry(world);
}

function dropAt(world: World, middle: Place): void {
    world.pickups.push({
        kind: dropKind(world.rng),
        x: clamp(middle.x - PICKUP.width / 2, 0, SCREEN.width - PICKUP.width),
        y: clamp(middle.y - PICKUP.height / 2, HUD.height, SCREEN.height - PICKUP.height),
    });
}

function score(world: World, points: number): void {
    world.score += points;
    world.best = Math.max(world.best, world.score);
}

function burst(world: World, middle: Place, kind: BurstKind): void {
    const life = kind === "boss" ? BURST.bossLife : BURST.life;
    world.bursts.push({ x: middle.x, y: middle.y, kind, age: 0, life });
}

function ageBursts(world: World, dt: number): void {
    for (const one of world.bursts) {
        one.age += dt;
    }
    world.bursts = world.bursts.filter((one) => one.age < one.life);
}

/** Whether two boxes, each by its top left corner and size, overlap. */
export function overlaps(
    a: Place,
    aSize: { readonly width: number; readonly height: number },
    b: Place,
    bSize: { readonly width: number; readonly height: number },
): boolean {
    return (
        a.x < b.x + bSize.width &&
        b.x < a.x + aSize.width &&
        a.y < b.y + bSize.height &&
        b.y < a.y + aSize.height
    );
}

function clamp(value: number, low: number, high: number): number {
    return Math.max(low, Math.min(high, value));
}

/** How angry the boss on screen is, from 0 to 2, or null with none. */
export function bossAnger(world: World): number | null {
    return world.boss ? angerOf(world.boss) : null;
}
