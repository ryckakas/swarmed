/**
 * The Brood Mother, the boss at the end of every level.
 *
 * She drifts in from the right, then bobs there and attacks in turn: a fan of acid aimed at the
 * hero (5, 7 or 9 globs), then a burst of skitters, and from level 3 a charge across the screen
 * and back. Below two thirds and one third of her health she grows angry: she bobs and attacks
 * faster, and her fans thicken, more globs across the same spread. Her health is 120 a level.
 */

import { angleTo, globAt } from "./enemies";
import { BOSS, HUD, SCREEN, SKITTER } from "./tuning";
import type { Boss, Hero, Shot, Spawn } from "./types";

/** What the boss does in turn. */
export type Attack = "fan" | "brood" | "charge";

/** What a step of the boss sends out. */
export interface Deeds {
    globs: Shot[];
    brood: Spawn[];
}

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

/** Moves the boss on by `dt`; returns what she sent out. */
export function moveBoss(boss: Boss, level: number, hero: Hero, dt: number): Deeds {
    const pace = BOSS.anger[angerOf(boss)] ?? 1;
    boss.flash = Math.max(0, boss.flash - dt);
    switch (boss.mode) {
        case "enter":
            boss.x -= BOSS.enterSpeed * dt;
            settle(boss, boss.x <= BOSS.restX);
            return none();
        case "charge":
            boss.x -= BOSS.chargeSpeed * pace * dt;
            if (boss.x <= BOSS.restX - BOSS.chargeReach) {
                boss.mode = "back";
            }
            return none();
        case "back":
            boss.x += BOSS.returnSpeed * dt;
            settle(boss, boss.x >= BOSS.restX);
            return none();
        default:
            return idle(boss, level, hero, dt * pace);
    }
}

function idle(boss: Boss, level: number, hero: Hero, dt: number): Deeds {
    boss.bob += dt * BOSS.bobSpeed;
    boss.y = boss.baseY + BOSS.bobAmplitude * Math.sin(boss.bob);
    boss.timer -= dt;
    if (boss.timer > 0) {
        return none();
    }
    boss.timer = BOSS.attackEvery;
    const attacks = attacksOf(level);
    const attack = attacks[boss.attack % attacks.length] ?? "fan";
    boss.attack += 1;
    return strike(boss, attack, hero);
}

function strike(boss: Boss, attack: Attack, hero: Hero): Deeds {
    switch (attack) {
        case "fan":
            return { globs: fan(boss, hero), brood: [] };
        case "brood":
            return { globs: [], brood: brood(boss) };
        default:
            boss.mode = "charge";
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

function brood(boss: Boss): Spawn[] {
    const middle = boss.y + BOSS.height / 2 - SKITTER.height / 2;
    return Array.from({ length: BOSS.brood }, (_, index) => ({
        at: 0,
        kind: "skitter",
        x: boss.x,
        y: middle + (index - (BOSS.brood - 1) / 2) * BOSS.broodSpacing,
        path: "straight",
        phase: 0,
    }));
}

function settle(boss: Boss, arrived: boolean): void {
    if (arrived) {
        boss.x = BOSS.restX;
        boss.mode = "idle";
    }
}

function restY(): number {
    return (HUD.height + SCREEN.height) / 2 - BOSS.height / 2;
}

function none(): Deeds {
    return { globs: [], brood: [] };
}
