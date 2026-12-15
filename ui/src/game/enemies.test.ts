import { describe, expect, it } from "vitest";
import { enemyFrom, moveEnemy, telling } from "./enemies";
import { seeded } from "./rng";
import { HATCHER, HERO, LOOP, SCREEN, STINGER } from "./tuning";
import type { Deeds, Enemy, EnemyKind, Hero } from "./types";
import { newWorld } from "./world";

const DT = LOOP.step;
const hero = newWorld(1, 0).hero;

/** How many enemies the tests have made, so the id of the last. */
let made = 0;

/** One of `kind` of `rank` entering at (`x`, `y`), with an id of its own. */
function entering(kind: EnemyKind, x: number, y: number, rank = 0): Enemy {
    made += 1;
    return enemyFrom({ at: 0, kind, rank, x, y, path: "straight", phase: 0 }, seeded(2), made);
}

/**
 * What `enemy` is at each step of `seconds`, and all it sent out, with the hero `target` moved by
 * `steer` before each step.
 */
function follow(enemy: Enemy, seconds: number, target: Hero = hero, steer = (_: Hero) => {}) {
    const deeds: Deeds = { globs: [], brood: [] };
    const steps: { x: number; y: number; timer: number; telling: boolean; brood: number }[] = [];
    for (let index = 0; index < Math.round(seconds / DT); index += 1) {
        steer(target);
        moveEnemy(enemy, target, DT, deeds);
        const { x, y, timer } = enemy;
        steps.push({ x, y, timer, telling: telling(enemy), brood: deeds.brood.length });
    }
    return { steps, deeds };
}

describe("a stinger", () => {
    it("flies to its spot, lines up on the hero, holds still while telling, then darts", () => {
        const stinger = entering("stinger", SCREEN.width, 60);
        const aimed = stinger.timer;
        const target = { ...hero };
        // The hero slips away as the tell begins: the stinger holds its line all the same.
        const { steps } = follow(stinger, 8, target, (moving) => {
            moving.y = telling(stinger) ? hero.y + 40 : hero.y;
        });
        const arrived = steps.findIndex((step) => step.x <= stinger.hoverX);
        expect(steps.slice(0, arrived).every((step) => step.timer === aimed)).toBe(true);
        const tells = steps.flatMap((step, index) => (step.telling ? [index] : []));
        const first = tells[0] ?? -1;
        const last = tells.at(-1) ?? -1;
        expect(tells).toHaveLength(last - first + 1);
        expect(tells.length * DT).toBeCloseTo(STINGER.tell, 1);
        const held = steps.slice(first, last + 1);
        expect(new Set(held.map((step) => `${step.x},${step.y}`)).size).toBe(1);
        const aim = hero.y + HERO.height / 2 - STINGER.height / 2;
        expect(steps[first]?.y).toBeCloseTo(aim, 0);
        const dart = steps.slice(last + 2, last + 12);
        for (const [index, step] of dart.slice(1).entries()) {
            expect((dart[index]?.x ?? 0) - step.x).toBeCloseTo(STINGER.dashSpeed * DT, 5);
        }
        expect(steps.at(-1)?.x).toBeLessThan(0);
    });
});

describe("a hatcher", () => {
    it("hatches its rank's mites every while, only once it is on screen", () => {
        const hatcher = entering("hatcher", SCREEN.width, 80, 2);
        hatcher.timer = 0;
        const onScreen = (SCREEN.width - (SCREEN.width - HATCHER.width)) / HATCHER.speed;
        const { steps, deeds } = follow(hatcher, onScreen + HATCHER.hatchEvery * 2 + DT * 2);
        const firstHatch = steps.findIndex((step) => step.brood > 0);
        expect(firstHatch * DT).toBeCloseTo(onScreen, 1);
        expect(steps.at(-1)?.brood).toBe(HATCHER.hatch * 3);
        const second = steps.findIndex((step) => step.brood > HATCHER.hatch);
        expect((second - firstHatch) * DT).toBeCloseTo(HATCHER.hatchEvery, 1);
        expect(deeds.brood.every((spawn) => spawn.kind === "mite" && spawn.rank === 2)).toBe(true);
    });
});
