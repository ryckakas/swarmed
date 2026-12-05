import { describe, expect, it } from "vitest";
import { enemyFrom } from "./enemies";
import { type Input, noInput } from "./input";
import { seeded } from "./rng";
import { BOSS, HERO, HUD, LEVEL, LOOP, SCREEN, SKITTER, WAVE } from "./tuning";
import type { Enemy, EnemyKind, PickupKind, World } from "./types";
import { heroRight, isRunning, newWorld, press, step } from "./world";

const DT = LOOP.step;

/** A world in play, on the first wave, with nothing on screen and nothing waiting. */
function playing(seed = 1): World {
    const world = newWorld(seed, 0);
    press(world, "confirm");
    expect(world.phase).toBe("banner");
    world.banner = 0;
    step(world, noInput(), DT);
    expect(world.phase).toBe("playing");
    world.queue = [];
    world.enemies = [];
    return world;
}

function enemyAt(kind: EnemyKind, x: number, y: number): Enemy {
    return enemyFrom({ at: 0, kind, x, y, path: "straight", phase: 0 }, seeded(3));
}

function held(keys: Partial<Input>): Input {
    return { ...noInput(), ...keys };
}

function run(world: World, input: Input, steps: number): void {
    for (let index = 0; index < steps; index += 1) {
        step(world, input, DT);
    }
}

/** An enemy that never comes, so a wave is not cleared under a test. */
function bystander(world: World): void {
    world.queue.push({
        at: 1e9,
        kind: "carapace",
        x: SCREEN.width,
        y: 90,
        path: "straight",
        phase: 0,
    });
}

/** The boss of the level, brought on and settled in place. */
function bossIn(world: World) {
    world.wave = WAVE.perLevel - 1;
    step(world, noInput(), DT);
    const boss = world.boss;
    if (!boss) {
        throw new Error("no boss");
    }
    boss.x = BOSS.restX;
    boss.mode = "idle";
    return boss;
}

describe("world", () => {
    it("starts on the title, and Enter starts a run on its first level's banner", () => {
        const world = newWorld(1, 500);
        expect(world.phase).toBe("title");
        expect(world.best).toBe(500);
        step(world, held({ right: true }), DT);
        expect(world.hero.x).toBe(HERO.startX);
        press(world, "confirm");
        expect(world.phase).toBe("banner");
        expect(world.level).toBe(1);
        run(world, noInput(), Math.ceil(LEVEL.banner / DT) + 1);
        expect(world.phase).toBe("playing");
        expect(world.queue.length).toBeGreaterThan(0);
    });

    it("keeps the hero in bounds, in the left part of the screen", () => {
        const world = playing();
        bystander(world);
        run(world, held({ left: true, up: true }), 600);
        expect(world.hero.x).toBe(0);
        expect(world.hero.y).toBe(HUD.height);
        run(world, held({ right: true, down: true }), 600);
        expect(world.hero.x).toBe(heroRight());
        expect(world.hero.x + HERO.width).toBeLessThanOrEqual(SCREEN.width * HERO.zone);
        expect(world.hero.y).toBe(SCREEN.height - HERO.height);
    });

    it("fires each tier's pattern", () => {
        const fired = [1, 2, 3, 4].map((tier) => {
            const world = playing();
            bystander(world);
            world.hero.tier = tier;
            step(world, held({ fire: true }), DT);
            return world.bolts;
        });
        expect(fired.map((bolts) => bolts.length)).toEqual([1, 2, 3, 5]);
        const [single, twin, three, five] = fired;
        expect(single?.[0]?.vy).toBe(0);
        expect(twin?.map((bolt) => bolt.vy)).toEqual([0, 0]);
        expect(new Set(twin?.map((bolt) => bolt.y)).size).toBe(2);
        expect(three?.map((bolt) => Math.sign(bolt.vy))).toEqual([-1, 0, 1]);
        expect(five?.map((bolt) => Math.sign(bolt.vy))).toEqual([-1, -1, 0, 1, 1]);
    });

    it("waits out the cooldown between volleys", () => {
        const world = playing();
        bystander(world);
        step(world, held({ fire: true }), DT);
        step(world, held({ fire: true }), DT);
        expect(world.bolts).toHaveLength(1);
    });

    it("kills a skitter with a bolt and scores it", () => {
        const world = playing();
        bystander(world);
        const { x, y } = world.hero;
        world.enemies.push(enemyAt("skitter", x + 40, y + HERO.muzzleY - SKITTER.height / 2));
        run(world, held({ fire: true }), 30);
        expect(world.enemies.filter((enemy) => enemy.kind === "skitter")).toEqual([]);
        expect(world.score).toBe(SKITTER.points);
        expect(world.best).toBe(SKITTER.points);
    });

    it("costs one pip on contact, then leaves the hero untouchable for a while", () => {
        const world = playing();
        bystander(world);
        const { x, y } = world.hero;
        world.enemies.push(enemyAt("carapace", x, y));
        step(world, noInput(), DT);
        expect(world.hero.pips).toBe(HERO.pips - 1);
        expect(world.hero.invulnerable).toBeGreaterThan(0);
        run(world, noInput(), 10);
        expect(world.hero.pips).toBe(HERO.pips - 1);
        world.enemies = [];
        bystander(world);
        run(world, noInput(), Math.ceil(HERO.invulnerable / DT));
        expect(world.hero.invulnerable).toBe(0);
    });

    it("heals up to 5 pips and raises the weapon up to tier 4", () => {
        const world = playing();
        bystander(world);
        const take = (kind: PickupKind) => {
            world.pickups.push({ kind, x: world.hero.x, y: world.hero.y });
            step(world, noInput(), DT);
        };
        world.hero.pips = 2;
        take("heal");
        expect(world.hero.pips).toBe(4);
        take("heal");
        expect(world.hero.pips).toBe(5);
        for (let index = 0; index < 5; index += 1) {
            take("weapon");
        }
        expect(world.hero.tier).toBe(4);
        expect(world.score).toBeGreaterThan(0);
    });

    it("blocks hits behind a shield", () => {
        const world = playing();
        bystander(world);
        world.pickups.push({ kind: "shield", x: world.hero.x, y: world.hero.y });
        step(world, noInput(), DT);
        expect(world.hero.shield).toBeGreaterThan(0);
        const { x, y } = world.hero;
        world.enemies.push(enemyAt("carapace", x, y));
        world.globs.push({ x: x + 4, y: y + 4, vx: 0, vy: 0 });
        run(world, noInput(), 5);
        expect(world.hero.pips).toBe(HERO.pips);
    });

    it("ends the run at 0 pips", () => {
        const world = playing();
        bystander(world);
        world.hero.pips = 1;
        world.globs.push({ x: world.hero.x + 4, y: world.hero.y + 4, vx: 0, vy: 0 });
        step(world, noInput(), DT);
        expect(world.phase).toBe("over");
        expect(isRunning(world)).toBe(false);
        press(world, "confirm");
        expect(world.phase).toBe("banner");
        expect(world.hero.pips).toBe(HERO.pips);
        expect(world.score).toBe(0);
    });

    it("lets power-ups drift and be taken during a level's banner", () => {
        const world = newWorld(1, 0);
        press(world, "confirm");
        expect(world.phase).toBe("banner");
        const { x, y } = world.hero;
        world.pickups.push({ kind: "weapon", x, y }, { kind: "heal", x: 200, y: 40 });
        step(world, noInput(), DT);
        expect(world.phase).toBe("banner");
        expect(world.hero.tier).toBe(2);
        expect(world.pickups).toHaveLength(1);
        expect(world.pickups[0]?.x).toBeLessThan(200);
    });

    it("does not change while paused, and resumes only by the player", () => {
        const world = playing();
        run(world, held({ fire: true }), 3);
        world.enemies.push(enemyAt("spitter", 200, 60));
        press(world, "halt");
        expect(world.paused).toBe(true);
        const before = structuredClone(world);
        run(world, held({ fire: true, up: true }), 120);
        expect(world).toEqual(before);
        press(world, "halt");
        press(world, "left");
        expect(world.paused).toBe(true);
        press(world, "confirm");
        expect(world.paused).toBe(false);
        press(world, "pause");
        expect(world.paused).toBe(true);
        press(world, "fire");
        expect(world.paused).toBe(false);
    });

    it("starts the next wave when one is cleared, and drops a power-up for it", () => {
        const world = playing();
        expect(world.wave).toBe(0);
        step(world, noInput(), DT);
        expect(world.wave).toBe(1);
        expect(world.queue.length).toBeGreaterThan(0);
        expect(world.pickups).toHaveLength(1);
    });

    it("brings the boss after the level's waves", () => {
        const world = playing();
        world.wave = WAVE.perLevel - 1;
        step(world, noInput(), DT);
        expect(world.wave).toBe(WAVE.perLevel);
        expect(world.boss?.hp).toBe(BOSS.hpPerLevel);
    });

    it("clears the level when the boss is beaten and starts the next", () => {
        const world = playing();
        const boss = bossIn(world);
        boss.hp = 1;
        world.hero.pips = 2;
        world.bolts.push({ x: boss.x + 10, y: boss.y + 10, vx: 0, vy: 0 });
        step(world, noInput(), DT);
        expect(world.boss).toBeNull();
        expect(world.score).toBe(BOSS.pointsPerLevel);
        expect(world.level).toBe(2);
        expect(world.phase).toBe("banner");
        expect(world.hero.pips).toBe(2 + LEVEL.heal);
        run(world, noInput(), Math.ceil(LEVEL.banner / DT) + 1);
        expect(world.phase).toBe("playing");
        expect(world.wave).toBe(0);
        expect(world.queue.length).toBeGreaterThan(0);
    });

    it("shows victory after level 3's boss, and Enter carries on", () => {
        const world = playing();
        world.level = LEVEL.victoryAfter;
        const boss = bossIn(world);
        boss.hp = 1;
        world.bolts.push({ x: boss.x + 10, y: boss.y + 10, vx: 0, vy: 0 });
        step(world, noInput(), DT);
        expect(world.phase).toBe("victory");
        press(world, "confirm");
        expect(world.phase).toBe("banner");
        expect(world.level).toBe(LEVEL.victoryAfter + 1);
    });

    it("plays the same run from the same seed", () => {
        const play = (seed: number) => {
            const world = newWorld(seed, 0);
            press(world, "confirm");
            for (let index = 0; index < 3000; index += 1) {
                const up = Math.floor(index / 90) % 2 === 0;
                step(world, held({ fire: true, up, down: !up }), DT);
            }
            return world;
        };
        const first = play(42);
        expect(play(42)).toEqual(first);
        expect(first.score).toBeGreaterThan(0);
        expect(play(43)).not.toEqual(first);
    });
});
