/**
 * The Brood Mother, the boss at the end of every level.
 *
 * She drifts in from the right, then bobs there and attacks in turn: a fan of acid aimed at the
 * hero (5, 7 or 9 globs), then a burst of skitters, and from level 2 a charge across the whole
 * screen and back. A charge is wound up first: she draws back and lines up on the hero's height
 * (`windup`, which the screen marks), then rushes left to the left edge, or to the press where
 * there is one, faster each level on (`chargeSpeedOf`), and comes back to her place. Below two
 * thirds and one third of her health she grows angry: she bobs, attacks and charges faster, and
 * her fans thicken, more globs across the same spread. Her health is 120 a level, and her brood
 * is of her level's rank.
 */

import { angleTo, globAt, rankOf } from "./enemies";
import { BOSS, HERO, HUD, SCREEN, SKITTER } from "./tuning";
import type { Boss, Deeds, Hero, Shot, Spawn } from "./types";

export type { Deeds } from "./types";

/** What the boss does in turn. */
export type Attack = "fan" | "brood" | "charge";

/** The boss of `level`, just off the right edge. */
export function newBoss(level: number): Boss {
    const hp = BOSS.hpPerLevel * level;
    return {
        x: SCREEN.width,
        y: restY(),
        baseY: restY(),
        hp,
        maxHp: hp,
        mode: "enter",
        timer: BOSS.attackEvery,
        attack: 0,
        bob: 0,
        flash: 0,
    };
}

/** How angry the boss is, from 0 to 2, by the health she has left. */
export function angerOf(boss: Boss): number {
    const left = boss.hp / boss.maxHp;
    return BOSS.angerAt.filter((mark) => left <= mark).length;
}

/** The attacks of `level`'s boss, in their turn. */
export function attacksOf(level: number): readonly Attack[] {
    return level >= BOSS.chargeFrom ? ["fan", "brood", "fan", "charge"] : ["fan", "brood"];
}

/** How fast `level`'s boss charges before her anger: faster each level, up to a cap. */
export function chargeSpeedOf(level: number): number {
    const gain = 1 + BOSS.chargePerLevel * Math.max(0, level - BOSS.chargeFrom);
    return BOSS.chargeSpeed * Math.min(BOSS.chargeMost, gain);
}

/**
 * Moves the boss on by `dt`; returns what she sent out. `wall` is where her charge stops: the left
 * edge, or the press's face.
 */
export function moveBoss(
    boss: Boss,
    level: number,
    hero: Hero,
    dt: number,
    wall: number = BOSS.chargeTo,
): Deeds {
    const pace = BOSS.anger[angerOf(boss)] ?? 1;
    boss.flash = Math.max(0, boss.flash - dt);
    switch (boss.mode) {
        case "enter":
            boss.x -= BOSS.enterSpeed * dt;
            settle(boss, boss.x <= BOSS.restX);
            return none();
        case "windup":
            windUp(boss, hero, dt);
            return none();
        case "charge":
            boss.x -= chargeSpeedOf(level) * pace * dt;
            if (boss.x <= Math.max(BOSS.chargeTo, wall)) {
                boss.x = Math.max(BOSS.chargeTo, wall);
                boss.mode = "back";
            }
            return none();
        case "back":
            boss.x = Math.min(BOSS.restX, boss.x + BOSS.returnSpeed * dt);
            boss.y = toward(boss.y, bobY(boss), BOSS.aimSpeed * dt);
            settle(boss, boss.x >= BOSS.restX);
            return none();
        default:
            return idle(boss, level, hero, dt * pace);
    }
}

/** Draws back and lines up on the hero's height, then charges. */
function windUp(boss: Boss, hero: Hero, dt: number): void {
    boss.x += (BOSS.windupReach / BOSS.windup) * dt;
    const aim = hero.y + HERO.height / 2 - BOSS.height / 2;
    const low = HUD.height;
    const high = SCREEN.height - BOSS.height;
    boss.y = toward(boss.y, Math.max(low, Math.min(high, aim)), BOSS.aimSpeed * dt);
    boss.timer -= dt;
    if (boss.timer <= 0) {
        boss.mode = "charge";
    }
}

function idle(boss: Boss, level: number, hero: Hero, dt: number): Deeds {
    boss.bob += dt * BOSS.bobSpeed;
    boss.y = bobY(boss);
    boss.timer -= dt;
    if (boss.timer > 0) {
        return none();
    }
    boss.timer = BOSS.attackEvery;
    const attacks = attacksOf(level);
    const attack = attacks[boss.attack % attacks.length] ?? "fan";
    boss.attack += 1;
    return strike(boss, attack, hero, level);
}

function strike(boss: Boss, attack: Attack, hero: Hero, level: number): Deeds {
    switch (attack) {
        case "fan":
            return { globs: fan(boss, hero), brood: [] };
        case "brood":
            return { globs: [], brood: brood(boss, level) };
        default:
            boss.mode = "windup";
            boss.timer = BOSS.windup;
            return none();
    }
}

/** A fan of globs from the boss's mouth, centred on the hero. */
export function fan(boss: Boss, hero: Hero): Shot[] {
    const count = BOSS.fans[angerOf(boss)] ?? BOSS.fans[0];
    const x = boss.x;
    const y = boss.y + BOSS.height / 2;
    const centre = angleTo(x, y, hero);
    const gap = BOSS.fanSpread / (count - 1);
    return Array.from({ length: count }, (_, index) =>
        globAt(x, y, centre - BOSS.fanSpread / 2 + index * gap),
    );
}

function brood(boss: Boss, level: number): Spawn[] {
    const middle = boss.y + BOSS.height / 2 - SKITTER.height / 2;
    return Array.from({ length: BOSS.brood }, (_, index) => ({
        at: 0,
        kind: "skitter",
        rank: rankOf(level),
        x: boss.x,
        y: middle + (index - (BOSS.brood - 1) / 2) * BOSS.broodSpacing,
        path: "straight",
        phase: 0,
    }));
}

function settle(boss: Boss, arrived: boolean): void {
    if (arrived) {
        boss.x = BOSS.restX;
        boss.y = bobY(boss);
        boss.mode = "idle";
        boss.timer = BOSS.attackEvery;
    }
}

/** Where her bob puts her. */
function bobY(boss: Boss): number {
    return boss.baseY + BOSS.bobAmplitude * Math.sin(boss.bob);
}

/** `value` moved toward `target` by at most `reach`. */
function toward(value: number, target: number, reach: number): number {
    return value + Math.max(-reach, Math.min(reach, target - value));
}

function restY(): number {
    return (HUD.height + SCREEN.height) / 2 - BOSS.height / 2;
}

function none(): Deeds {
    return { globs: [], brood: [] };
}
