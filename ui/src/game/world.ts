/**
 * A run of the game as pure data, and the rules that move it on.
 *
 * `step(world, input, dt)` moves a world on by `dt` with the keys held; `press(world, action)`
 * takes a key pressed once (start, restart, pause, resume, switching guns or a gun's mode, raising
 * a shield, using a medkit). Neither touches the DOM, the clock or `Math.random`: the world
 * carries its own seeded generator, so the same seed and the same keys give the same run, and
 * Vitest plays the rules through.
 *
 * A run: the title, then a level's banner ("Sector N"), then four waves and the boss. A wave is
 * cleared when all it sent are dead or gone, and the next starts; the boss beaten, the next
 * level's banner shows and the hero's pips are filled again, its guns, barrier, rapid fire and
 * stock kept as they are. A beaten boss may drop the disk launcher where she fell (`bossDrop` in
 * `pickups.ts`), and it drifts on through the banner as any power-up does. After level 3's boss a
 * victory screen; Enter carries on into bigger levels. No pips left is game over ("You've got
 * swarmed"), and a new run starts with the blaster alone, no barrier, no rapid fire and nothing
 * kept.
 *
 * The hero flies across the whole screen and fires the gun it holds while fire is held (`fireGun`):
 * a volley of bolts (`weapons.ts`, then `bolts.ts` as they fly), a disk of the disk launcher's
 * mode (`disks.ts`), or a pulse or an arc that strikes at once (`zaps.ts`). Q and E switch guns in
 * a banner or in play (`switchGun` in `weapons.ts`), never while paused, and do nothing with one
 * gun held. F switches the held gun's mode the same way (`switchMode`), and does nothing, making
 * no sound, for a gun of one mode. What hurts and what kills is in `combat.ts`, the super weapons
 * in `supers.ts`, and the husks and the press that stand in the way and the mists that hide the
 * swarm in `hazards.ts`.
 *
 * The hero keeps some power-ups for the player to use when they choose (`pickups.ts`): medkits and
 * spare shields, up to three of each, and one super weapon. K or X, held, fires the super weapon
 * (`supers.ts`), the beam silencing the gun only while it burns. L or C raises a spare shield and
 * H or Z uses a medkit, in a banner or in play, never while paused; each does nothing, and makes no
 * sound, with nothing to do: none kept, a shield up, or full health for a medkit.
 *
 * Paused is a flag over the banner or play, not a phase of its own: a paused world does not
 * change at all, and only the player resumes it (P, Enter, Space or J, or a click), never anything
 * else.
 *
 * R starts a new run at any time. On the title or game over there is no run to lose, and it starts
 * at once, as Enter does. In a banner or play, paused or not, or on the victory screen, it asks
 * first (`restartAsked`, a flag over the pause, as the pause is over the phase): the world pauses
 * under the question, Enter starts the new run, and Escape or P go back to where it was, paused,
 * never running. While it asks, no other key does anything and nothing resumes the world, a click
 * included, so firing or a stray click never answers it.
 *
 * What is heard is asked for as the rules go: each thing that makes a sound adds its cue to
 * `world.cues` (`cue` in `combat.ts`), and the game takes them after each frame (`takeCues`) and
 * plays them (`audio.ts`). The rules never read them back, so a run plays the same heard or not.
 */

import { hitBoss, hitSwarm, moveBolts } from "./bolts";
import { moveBoss, newBoss } from "./boss";
import {
    burst,
    clamp,
    cue,
    dropAt,
    enlist,
    hurt,
    inPlay,
    middleOf,
    overlaps,
    placeDrop,
    score,
} from "./combat";
import { hitDisks, launchDisk, moveDisks } from "./disks";
import { escaped, moveEnemy, rams, sizeOf, telling } from "./enemies";
import {
    blockShots,
    huskAt,
    moveHusks,
    moveMists,
    movePress,
    newPress,
    pressEdge,
} from "./hazards";
import type { Action, Input } from "./input";
import {
    applyPickup,
    bossDrop,
    clearDrops,
    isGun,
    isSuper,
    raiseShield,
    spendMedkit,
} from "./pickups";
import { seeded } from "./rng";
import { burstRockets, fireSpecial, moveRockets } from "./supers";
import { BOSS, GLOB, HERO, HUD, LEVEL, PICKUP, SCREEN } from "./tuning";
import type { Cue, Deeds, Hero, World } from "./types";
import { type Entry, huskLine, levelPlan, mistLine, spawnQueue } from "./waves";
import { cooldownOf, FIRE_CUES, switchGun, switchMode, volley } from "./weapons";
import { ageTraces, arc, pulse } from "./zaps";

export type { World } from "./types";

/** A world on the title screen, with its generator seeded by `seed` and the best so far. */
export function newWorld(seed: number, best: number): World {
    return { ...freshRun(), phase: "title", best, rng: seeded(seed), cues: [] };
}

/** The cues asked for since they were last taken, in order; the world is left with none. */
export function takeCues(world: World): Cue[] {
    const cues = world.cues;
    world.cues = [];
    return cues;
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

/** Resumes a paused world. Only the player does this, and never while asked to restart. */
export function resume(world: World): void {
    if (world.paused && !world.restartAsked) {
        world.paused = false;
        cue(world, "resume");
    }
}

/** Which way each key that switches guns goes through the arsenal. */
const SWITCHES: Partial<Readonly<Record<Action, 1 | -1>>> = { previous: -1, next: 1 };

/** A key that spends from the stock: what it does (whether it did anything) and its sound. */
interface Spend {
    readonly spend: (hero: Hero) => boolean;
    readonly sound: Cue;
}

/** What each key that spends from the stock does. */
const SPENDS: Partial<Readonly<Record<Action, Spend>>> = {
    shield: { spend: raiseShield, sound: "power" },
    medkit: { spend: spendMedkit, sound: "pickup" },
};

/** Takes a key pressed once. */
export function press(world: World, action: Action): void {
    const by = SWITCHES[action];
    const spend = SPENDS[action];
    if (startsRun(world, action)) {
        startRun(world);
    } else if (world.restartAsked) {
        answer(world, action);
    } else if (action === "restart") {
        askRestart(world);
    } else if (world.paused) {
        if (action === "pause" || action === "confirm" || action === "fire") {
            resume(world);
        }
    } else if (action === "pause" || action === "halt") {
        halt(world);
    } else if (by !== undefined) {
        switchTo(world, by);
    } else if (action === "mode") {
        switchModeOf(world);
    } else if (spend) {
        spendStock(world, spend);
    } else if (action === "confirm") {
        confirm(world);
    }
}

/**
 * Whether pressing `action` starts a new run: Enter or R on the title or game over, where there is
 * no run to lose, and Enter answering the question R asks during one.
 */
export function startsRun(world: World, action: Action): boolean {
    if (world.restartAsked) {
        return action === "confirm";
    }
    const none = world.phase === "title" || world.phase === "over";
    return none && (action === "confirm" || action === "restart");
}

/** Pauses the world, with its sound when it was running, and asks whether the player is sure. */
function askRestart(world: World): void {
    halt(world);
    world.restartAsked = true;
}

/** Takes a key while R asks: Escape or P go back to where it was, any other does nothing. */
function answer(world: World, action: Action): void {
    if (action === "halt" || action === "pause") {
        world.restartAsked = false;
    }
}

/** Pauses a running world for the player, with its sound. */
function halt(world: World): void {
    if (isRunning(world)) {
        pause(world);
        cue(world, "pause");
    }
}

/** Switches to the gun held `by` one on, in a banner or in play, with its sound. */
function switchTo(world: World, by: 1 | -1): void {
    if (isRunning(world) && switchGun(world.hero, by)) {
        cue(world, "switch");
    }
}

/** Switches the held gun's mode, in a banner or in play, with a switch's sound when it did. */
function switchModeOf(world: World): void {
    if (isRunning(world) && switchMode(world.hero)) {
        cue(world, "switch");
    }
}

/** Spends from the stock in a banner or in play, with its sound when it did anything. */
function spendStock(world: World, { spend, sound }: Spend): void {
    if (isRunning(world) && spend(world.hero)) {
        cue(world, sound);
    }
}

/** Carries on from the victory screen; a run starts from the title or game over by `startsRun`. */
function confirm(world: World): void {
    if (world.phase === "victory") {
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

function freshRun(): Omit<World, "phase" | "best" | "rng" | "cues"> {
    return {
        paused: false,
        restartAsked: false,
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
            weapon: "blaster",
            arsenal: ["blaster"],
            modes: {},
            named: 0,
            tier: 1,
            cooldown: 0,
            invulnerable: 0,
            shield: 0,
            barrier: 0,
            rapid: 0,
            boost: 0,
            flash: 0,
            special: null,
            medkits: 0,
            spareShields: 0,
        },
        bolts: [],
        disks: [],
        rockets: [],
        globs: [],
        enemies: [],
        enlisted: 0,
        queue: [],
        boss: null,
        press: null,
        husks: [],
        mists: [],
        pickups: [],
        bursts: [],
        traces: [],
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
    cue(world, "sector");
}

/**
 * On to the next level, with the hero's pips filled again and its guns, barrier and stock as they
 * were.
 */
function nextLevel(world: World): void {
    world.level += 1;
    world.hero.pips = HERO.pips;
    showBanner(world);
}

function stepBanner(world: World, input: Input, dt: number): void {
    world.time += dt;
    moveHero(world, input, dt);
    moveShots(world, dt);
    moveDisks(world, dt);
    moveRockets(world, dt);
    movePickups(world, dt);
    takePickups(world);
    ageBursts(world, dt);
    ageTraces(world, dt);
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
        world.press = newPress(world.level);
        world.queue = [];
        cue(world, "roar");
    } else {
        world.queue = spawnQueue(entry, world.rng);
        world.husks.push(...huskLine(entry.level, entry.wave, world.rng));
        world.mists.push(...mistLine(entry.level, entry.wave, world.rng));
    }
}

function stepPlay(world: World, input: Input, dt: number): void {
    world.time += dt;
    world.waveTime += dt;
    movePress(world, dt);
    moveHero(world, input, dt);
    release(world);
    moveShots(world, dt);
    moveDisks(world, dt);
    moveRockets(world, dt);
    moveSwarm(world, dt);
    moveTheBoss(world, dt);
    moveHusks(world, dt);
    moveMists(world, dt);
    movePickups(world, dt);
    fireSpecial(world, input, dt);
    blockShots(world);
    burstRockets(world);
    hitSwarm(world);
    hitBoss(world);
    hitDisks(world, dt);
    checkBoss(world);
    hitHero(world);
    takePickups(world);
    ageBursts(world, dt);
    ageTraces(world, dt);
    checkCleared(world);
}

function moveHero(world: World, input: Input, dt: number): void {
    const hero = world.hero;
    const dx = Number(input.right) - Number(input.left);
    const dy = Number(input.down) - Number(input.up);
    const scale = dx !== 0 && dy !== 0 ? Math.SQRT1_2 : 1;
    const speed = HERO.speed * (hero.boost > 0 ? HERO.boost : 1) * scale * dt;
    hero.x = clamp(hero.x + dx * speed, pressEdge(world.press), heroRight());
    hero.y = clamp(hero.y + dy * speed, HUD.height, SCREEN.height - HERO.height);
    hero.cooldown = Math.max(0, hero.cooldown - dt);
    hero.invulnerable = Math.max(0, hero.invulnerable - dt);
    hero.shield = Math.max(0, hero.shield - dt);
    hero.boost = Math.max(0, hero.boost - dt);
    hero.flash = Math.max(0, hero.flash - dt);
    hero.named = Math.max(0, hero.named - dt);
    fire(world, input);
}

/**
 * Fires the held gun while fire is held and it is ready; the beam takes its place only while it
 * burns, in play with secondary fire held. In a banner the beam does not burn, so the gun fires.
 */
function fire(world: World, input: Input): void {
    const hero = world.hero;
    const burning = world.phase === "playing" && input.secondary && hero.special?.kind === "beam";
    if (!input.fire || hero.cooldown > 0 || burning || !fireGun(world)) {
        return;
    }
    hero.cooldown = cooldownOf(hero);
    hero.flash = HERO.flash;
    cue(world, FIRE_CUES[hero.weapon]);
}

/**
 * Fires the held gun once: a volley of bolts, a disk, or a pulse or an arc that strikes at once.
 * Whether it fired: the arc caster does not with nothing in its reach.
 */
function fireGun(world: World): boolean {
    switch (world.hero.weapon) {
        case "pulseLaser":
            pulse(world);
            return true;
        case "arcCaster":
            return arc(world);
        case "diskLauncher":
            world.disks.push(launchDisk(world.hero));
            return true;
        default:
            world.bolts.push(...volley(world.hero));
            return true;
    }
}

/** The furthest right the hero's left edge goes: the right edge, as the hero flies anywhere. */
export function heroRight(): number {
    return SCREEN.width - HERO.width;
}

function release(world: World): void {
    const due = world.queue.filter((spawn) => spawn.at <= world.waveTime);
    if (due.length === 0) {
        return;
    }
    world.queue = world.queue.filter((spawn) => spawn.at > world.waveTime);
    enlist(world, due);
}

function moveShots(world: World, dt: number): void {
    moveBolts(world, dt);
    world.globs = world.globs.filter((glob) => {
        glob.x += glob.vx * dt;
        glob.y += glob.vy * dt;
        return inPlay(glob, GLOB);
    });
}

/** Moves the swarm on, sounding a stinger as it starts to line up for its dart. */
function moveSwarm(world: World, dt: number): void {
    const deeds: Deeds = { globs: [], brood: [] };
    for (const enemy of world.enemies) {
        const told = telling(enemy);
        moveEnemy(enemy, world.hero, dt, deeds);
        if (!told && telling(enemy)) {
            cue(world, "tell");
        }
    }
    world.enemies = world.enemies.filter((enemy) => !escaped(enemy));
    sendOut(world, deeds);
}

/**
 * Moves the boss on, sounding her wind-up as a charge begins. One struck down this step, by a pulse
 * or an arc as the hero fired, does nothing more before her end (`checkBoss`).
 */
function moveTheBoss(world: World, dt: number): void {
    const boss = world.boss;
    if (!boss || boss.hp <= 0) {
        return;
    }
    const before = boss.mode;
    const deeds = moveBoss(boss, world.level, world.hero, dt, pressEdge(world.press));
    if (before !== "windup" && boss.mode === "windup") {
        cue(world, "windup");
    }
    sendOut(world, deeds);
}

/** Adds what the swarm or the boss sent out to the world, and its sound: acid spat, mites hatched. */
function sendOut(world: World, deeds: Deeds): void {
    world.globs.push(...deeds.globs);
    enlist(world, deeds.brood);
    if (deeds.globs.length > 0) {
        cue(world, "spit");
    }
    if (deeds.brood.length > 0) {
        cue(world, "hatch");
    }
}

function movePickups(world: World, dt: number): void {
    for (const pickup of world.pickups) {
        pickup.x -= PICKUP.speed * dt;
    }
    world.pickups = world.pickups.filter((pickup) => pickup.x + PICKUP.width > 0);
}

/** Ends the boss once she has nothing left, whatever struck her down. */
function checkBoss(world: World): void {
    if (world.boss && world.boss.hp <= 0) {
        bossDown(world);
    }
}

/**
 * The boss beaten: she scores, bursts and falls, and may drop the disk launcher where she fell,
 * left to drift through the banner as power-ups do; the field is cleared of all else.
 */
function bossDown(world: World): void {
    const boss = world.boss;
    if (!boss) {
        return;
    }
    const middle = middleOf(boss, BOSS);
    score(world, BOSS.pointsPerLevel * world.level);
    burst(world, middle, "boss");
    cue(world, "fall");
    const gun = bossDrop(world);
    if (gun) {
        placeDrop(world, gun, middle);
    }
    for (const enemy of world.enemies) {
        burst(world, enemy, "swarm");
    }
    world.boss = null;
    world.press = null;
    world.enemies = [];
    world.globs = [];
    world.bolts = [];
    world.disks = [];
    world.rockets = [];
    world.husks = [];
    world.mists = [];
    if (world.level === LEVEL.victoryAfter) {
        world.phase = "victory";
        cue(world, "victory");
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
        if (rams(enemy.kind)) {
            world.enemies = world.enemies.filter((one) => one !== enemy);
            burst(world, enemy, "swarm");
        }
    }
    if (world.boss && overlaps(hero, HERO, world.boss, BOSS)) {
        hurt(world);
    }
    if (huskAt(world.husks, hero, HERO)) {
        hurt(world);
    }
    const hits = world.globs.filter((glob) => overlaps(hero, HERO, glob, GLOB));
    if (hits.length > 0) {
        world.globs = world.globs.filter((glob) => !hits.includes(glob));
        hurt(world);
    }
}

function takePickups(world: World): void {
    const taken = world.pickups.filter((pickup) => overlaps(world.hero, HERO, pickup, PICKUP));
    for (const pickup of taken) {
        score(world, applyPickup(world.hero, pickup.kind));
        cue(world, isSuper(pickup.kind) || isGun(pickup.kind) ? "power" : "pickup");
    }
    world.pickups = world.pickups.filter((pickup) => !taken.includes(pickup));
}

/**
 * Starts the next entry once a wave has sent all it had and none of it is left, dropping a
 * power-up where its last fell, as likely as the level gives.
 */
function checkCleared(world: World): void {
    const entry = entryOf(world);
    if (world.phase !== "playing" || entry.kind !== "wave") {
        return;
    }
    if (world.queue.length > 0 || world.enemies.length > 0) {
        return;
    }
    if (clearDrops(world.rng, world.level)) {
        dropAt(world, world.lastKill ?? { x: SCREEN.width / 2, y: SCREEN.height / 2 });
    }
    world.wave += 1;
    startEntry(world);
}

function ageBursts(world: World, dt: number): void {
    for (const one of world.bursts) {
        one.age += dt;
    }
    world.bursts = world.bursts.filter((one) => one.age < one.life);
}
