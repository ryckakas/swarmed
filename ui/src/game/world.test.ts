import { describe, expect, it } from "vitest";
import { dropAt } from "./combat";
import { hudMiddle } from "./draw";
import { enemyFrom, hpOf, pointsFor } from "./enemies";
import { pressEdge } from "./hazards";
import { type Input, noInput } from "./input";
import { clearChance, dropChance, dropKind } from "./pickups";
import { seeded } from "./rng";
import { beamBox, beaming } from "./supers";
import { TEXT } from "./text";
import {
    ARC_CASTER,
    ARMS,
    BARRIER,
    BEAM,
    BLASTER,
    BOSS,
    CARAPACE,
    FLAK_CANNON,
    GLOB,
    HATCHER,
    HERO,
    HUD,
    HUSK,
    LEVEL,
    LOOP,
    MIST,
    PICKUP,
    PRESS,
    PULSE_LASER,
    RAPID,
    RIPPLE_GUN,
    ROCKET,
    SCREEN,
    SKITTER,
    SLUG_GUN,
    STINGER,
    STOCK,
    WAVE,
} from "./tuning";
import type { Bolt, Cue, Enemy, EnemyKind, PickupKind, WeaponKind, World } from "./types";
import { BOLTS, boltOf, cooldownOf, FIRE_CUES, GUNS, TOP_TIER } from "./weapons";
import {
    heroRight,
    isRunning,
    newWorld,
    pause,
    press,
    resume,
    startsRun,
    step,
    takeCues,
} from "./world";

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

/** A blaster's bolt at (`x`, `y`), flying right at `vx`. */
function boltAt(x: number, y: number, vx = 0): Bolt {
    return boltOf("bolt", { x, y }, vx, 0);
}

function enemyAt(kind: EnemyKind, x: number, y: number, rank = 0): Enemy {
    return enemyFrom({ at: 0, kind, rank, x, y, path: "straight", phase: 0 }, seeded(3));
}

function held(keys: Partial<Input>): Input {
    return { ...noInput(), ...keys };
}

function run(world: World, input: Input, steps: number): void {
    for (let index = 0; index < steps; index += 1) {
        step(world, input, DT);
    }
}

/** Puts a power-up of `kind` on the hero and steps once, so it is taken. */
function take(world: World, kind: PickupKind): void {
    world.pickups.push({ kind, x: world.hero.x, y: world.hero.y });
    step(world, noInput(), DT);
}

/** Puts an acid glob on the hero and steps once, so it hits. */
function spit(world: World): void {
    world.globs.push({ x: world.hero.x + 4, y: world.hero.y + 4, vx: 0, vy: 0 });
    step(world, noInput(), DT);
}

/** Steps until the blink after a hit is over. */
function recover(world: World): void {
    run(world, noInput(), Math.ceil(HERO.invulnerable / DT) + 1);
    expect(world.hero.invulnerable).toBe(0);
}

/** The hero's barrier, pips and weapon tier. */
function standing(world: World): number[] {
    return [world.hero.barrier, world.hero.pips, world.hero.tier];
}

/** An enemy that never comes, so a wave is not cleared under a test. */
function bystander(world: World): void {
    world.queue.push({
        at: 1e9,
        kind: "carapace",
        rank: 0,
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

    it("lets the hero fly across the whole screen, and keeps it on it", () => {
        const world = playing();
        bystander(world);
        run(world, held({ left: true, up: true }), 600);
        expect(world.hero.x).toBe(0);
        expect(world.hero.y).toBe(HUD.height);
        run(world, held({ right: true, down: true }), 600);
        expect(world.hero.x).toBe(heroRight());
        expect(world.hero.x + HERO.width).toBe(SCREEN.width);
        expect(world.hero.y).toBe(SCREEN.height - HERO.height);
    });

    it("flies faster under a speed boost, until it runs out", () => {
        const world = playing();
        bystander(world);
        world.hero.x = 0;
        run(world, held({ right: true }), 30);
        const plain = world.hero.x;
        world.hero.x = 0;
        world.pickups.push({ kind: "speed", x: 0, y: world.hero.y });
        step(world, noInput(), DT);
        run(world, held({ right: true }), 30);
        expect(world.hero.x).toBeCloseTo(plain * HERO.boost, 5);
        run(world, noInput(), Math.ceil(PICKUP.boost / DT));
        expect(world.hero.boost).toBe(0);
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

    it("makes units of a higher rank tougher and worth more", () => {
        expect([0, 1, 2, 3, 4].map((rank) => hpOf("skitter", rank))).toEqual([1, 2, 2, 3, 3]);
        expect([0, 1, 4].map((rank) => hpOf("carapace", rank))).toEqual([6, 9, 18]);
        expect(pointsFor("spitter", 2)).toBeGreaterThan(pointsFor("spitter", 0));
        const world = playing();
        bystander(world);
        const { x, y } = world.hero;
        world.enemies.push(enemyAt("skitter", x + 60, y + HERO.muzzleY - SKITTER.height / 2, 1));
        world.bolts.push(boltAt(x + 60, y + HERO.muzzleY));
        step(world, noInput(), DT);
        expect(world.enemies.filter((enemy) => enemy.kind === "skitter")).toHaveLength(1);
        world.bolts.push(boltAt(x + 60, y + HERO.muzzleY));
        step(world, noInput(), DT);
        expect(world.enemies.filter((enemy) => enemy.kind === "skitter")).toEqual([]);
        expect(world.score).toBe(pointsFor("skitter", 1));
    });

    it("loses mites, skitters and stingers that touch the hero, and keeps the rest", () => {
        const rammers: EnemyKind[] = ["mite", "skitter", "stinger"];
        const kinds: EnemyKind[] = [...rammers, "spitter", "carapace", "hatcher"];
        for (const kind of kinds) {
            const world = playing();
            bystander(world);
            const { x, y } = world.hero;
            world.enemies.push(enemyAt(kind, x, y));
            step(world, noInput(), DT);
            expect(world.hero.pips, kind).toBe(HERO.pips - 1);
            const kept = world.enemies.some((enemy) => enemy.kind === kind);
            expect(kept, kind).toBe(!rammers.includes(kind));
        }
    });

    it("bursts a killed hatcher into mites", () => {
        const world = playing();
        bystander(world);
        const hatcher = enemyAt("hatcher", 200, 80);
        hatcher.hp = 1;
        world.enemies.push(hatcher);
        world.bolts.push(boltAt(202, 85));
        step(world, noInput(), DT);
        const mites = world.enemies.filter((enemy) => enemy.kind === "mite");
        expect(mites).toHaveLength(HATCHER.burst);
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

    it("costs a pip and a weapon tier on contact, then leaves the hero untouchable a while", () => {
        const world = playing();
        bystander(world);
        world.hero.tier = 3;
        const { x, y } = world.hero;
        world.enemies.push(enemyAt("carapace", x, y));
        step(world, noInput(), DT);
        expect(world.hero.pips).toBe(HERO.pips - 1);
        expect(world.hero.tier).toBe(2);
        expect(world.hero.invulnerable).toBeGreaterThan(0);
        run(world, noInput(), 10);
        expect(world.hero.pips).toBe(HERO.pips - 1);
        expect(world.hero.tier).toBe(2);
        world.enemies = [];
        bystander(world);
        run(world, noInput(), Math.ceil(HERO.invulnerable / DT));
        expect(world.hero.invulnerable).toBe(0);
    });

    it("raises the weapon up to tier 4, and scores for one taken at the top", () => {
        const world = playing();
        bystander(world);
        for (let index = 0; index < TOP_TIER; index += 1) {
            take(world, "weapon");
        }
        expect(world.hero.tier).toBe(TOP_TIER);
        expect(world.score).toBe(PICKUP.maxedPoints);
    });

    it("never takes the weapon below its first tier", () => {
        const world = playing();
        bystander(world);
        expect(world.hero.tier).toBe(1);
        world.globs.push({ x: world.hero.x + 4, y: world.hero.y + 4, vx: 0, vy: 0 });
        step(world, noInput(), DT);
        expect([world.hero.pips, world.hero.tier]).toEqual([HERO.pips - 1, 1]);
    });

    it("blocks hits behind a shield kept and raised", () => {
        const world = playing();
        bystander(world);
        world.hero.tier = 3;
        world.pickups.push({ kind: "shield", x: world.hero.x, y: world.hero.y });
        step(world, noInput(), DT);
        expect([world.hero.shield, world.hero.spareShields]).toEqual([0, 1]);
        press(world, "shield");
        expect(world.hero.shield).toBeGreaterThan(0);
        const { x, y } = world.hero;
        world.enemies.push(enemyAt("carapace", x, y));
        world.globs.push({ x: x + 4, y: y + 4, vx: 0, vy: 0 });
        run(world, noInput(), 5);
        expect([world.hero.pips, world.hero.tier]).toEqual([HERO.pips, 3]);
    });

    it("takes a hit on the barrier at no cost to the pips or the weapon", () => {
        const world = playing();
        bystander(world);
        world.hero.tier = 3;
        expect(world.hero.barrier).toBe(0);
        take(world, "barrier");
        expect(standing(world)).toEqual([BARRIER.hits, HERO.pips, 3]);
        // Struck three times in one frame, the barrier takes one hit, then the hero blinks.
        const { x, y } = world.hero;
        world.enemies.push(enemyAt("carapace", x, y), enemyAt("carapace", x + 2, y + 2));
        world.husks.push({ size: "small", x, y });
        step(world, noInput(), DT);
        expect(standing(world)).toEqual([BARRIER.hits - 1, HERO.pips, 3]);
        expect(world.hero.invulnerable).toBeGreaterThan(0);
        expect(world.bursts.map((one) => one.kind)).toEqual(["barrier"]);
    });

    it("breaks the barrier on its third hit, and the next costs a pip and a tier", () => {
        const world = playing();
        bystander(world);
        world.hero.tier = 3;
        take(world, "barrier");
        for (let hit = 1; hit <= BARRIER.hits; hit += 1) {
            spit(world);
            expect(standing(world)).toEqual([BARRIER.hits - hit, HERO.pips, 3]);
            recover(world);
        }
        spit(world);
        expect(standing(world)).toEqual([0, HERO.pips - 1, 2]);
        expect(world.bursts.at(-1)?.kind).toBe("hero");
    });

    it("keeps the barrier's burst on screen with the hero at the right edge", () => {
        const world = playing();
        bystander(world);
        world.hero.barrier = BARRIER.hits;
        world.hero.x = heroRight();
        spit(world);
        expect(world.hero.barrier).toBe(BARRIER.hits - 1);
        expect(world.bursts.map((one) => [one.kind, one.x])).toEqual([
            ["barrier", SCREEN.width - BARRIER.depth / 2],
        ]);
    });

    it("blocks hits behind the timed shield without touching the barrier", () => {
        const world = playing();
        bystander(world);
        world.hero.tier = 3;
        take(world, "barrier");
        take(world, "shield");
        press(world, "shield");
        const { x, y } = world.hero;
        world.enemies.push(enemyAt("carapace", x, y));
        spit(world);
        run(world, noInput(), 5);
        expect(standing(world)).toEqual([BARRIER.hits, HERO.pips, 3]);
        expect(world.hero.invulnerable).toBe(0);
    });

    it("leaves a damaged barrier alone, a heal taken and a medkit used alike", () => {
        const world = playing();
        bystander(world);
        world.hero.pips = 2;
        world.hero.barrier = 1;
        take(world, "heal");
        expect([...standing(world), world.hero.medkits]).toEqual([1, 2, 1, 1]);
        press(world, "medkit");
        expect([...standing(world), world.hero.medkits]).toEqual([1, 4, 1, 0]);
    });

    it("fills the barrier again with a second one, and scores for one taken while it is whole", () => {
        const world = playing();
        bystander(world);
        world.hero.barrier = 1;
        take(world, "barrier");
        expect([world.hero.barrier, world.score]).toEqual([BARRIER.hits, 0]);
        take(world, "barrier");
        expect([world.hero.barrier, world.score]).toEqual([BARRIER.hits, PICKUP.maxedPoints]);
    });

    it("keeps the barrier into the next level, and starts a new run without one", () => {
        const world = playing();
        const boss = bossIn(world);
        boss.hp = 1;
        world.hero.barrier = 2;
        world.bolts.push(boltAt(boss.x + 10, boss.y + 10));
        step(world, noInput(), DT);
        expect([world.level, world.phase]).toEqual([2, "banner"]);
        run(world, noInput(), Math.ceil(LEVEL.banner / DT) + 1);
        expect(world.phase).toBe("playing");
        expect(world.hero.barrier).toBe(2);
        world.phase = "over";
        press(world, "confirm");
        expect(world.hero.barrier).toBe(0);
    });

    it("burns everything in the beam's line, through to a husk, while secondary fire is held", () => {
        const world = playing();
        bystander(world);
        world.pickups.push({ kind: "beam", x: world.hero.x, y: world.hero.y });
        step(world, noInput(), DT);
        expect(world.hero.special?.kind).toBe("beam");
        const line = world.hero.y + HERO.muzzleY - SKITTER.height / 2;
        world.enemies.push(enemyAt("skitter", 120, line), enemyAt("skitter", 260, line));
        world.husks.push({ size: "large", x: 200, y: line - 4 });
        const box = beamBox(world.hero, world.husks);
        expect(box.x + box.width).toBe(200);
        world.globs.push({ x: 150, y: world.hero.y + HERO.muzzleY - 1, vx: 0, vy: 0 });
        step(world, held({ fire: true, secondary: true }), DT);
        expect(world.enemies).toHaveLength(1);
        expect(world.enemies[0]?.x).toBeGreaterThan(200);
        expect(world.globs).toEqual([]);
        expect(world.bolts).toEqual([]);
        run(world, held({ secondary: true }), Math.ceil(BEAM.time / DT));
        expect(world.hero.special).toBeNull();
    });

    it("fires the gun in a level's banner with a beam kept, fire and secondary held alike", () => {
        const world = newWorld(1, 0);
        press(world, "confirm");
        expect(world.phase).toBe("banner");
        world.hero.special = { kind: "beam", left: BEAM.time, cooldown: 0, firing: false };
        takeCues(world);
        step(world, held({ fire: true, secondary: true }), DT);
        expect(world.phase).toBe("banner");
        expect(world.bolts.length).toBeGreaterThan(0);
        expect(takeCues(world)).toContain(FIRE_CUES.blaster);
        expect(world.hero.special?.left).toBe(BEAM.time);
        expect(beaming(world)).toBe(false);
    });

    it("keeps the beam's seconds while secondary fire is let go, the gun firing meanwhile", () => {
        const world = playing();
        bystander(world);
        world.hero.special = { kind: "beam", left: BEAM.time, cooldown: 0, firing: false };
        run(world, held({ fire: true }), Math.ceil(BEAM.time / DT) + 10);
        expect(world.hero.special).toEqual({
            kind: "beam",
            left: BEAM.time,
            cooldown: 0,
            firing: false,
        });
        expect(world.bolts.length).toBeGreaterThan(0);
        step(world, held({ fire: true, secondary: true }), DT);
        expect(world.hero.special?.left).toBeCloseTo(BEAM.time - DT);
        expect(beaming(world)).toBe(true);
        step(world, held({ fire: true }), DT);
        expect(world.hero.special?.left).toBeCloseTo(BEAM.time - DT);
        expect(beaming(world)).toBe(false);
    });

    it("launches a limited number of homing rockets, only with something to hit", () => {
        const world = playing();
        bystander(world);
        world.hero.special = { kind: "rockets", left: 2, cooldown: 0, firing: false };
        run(world, held({ secondary: true }), 30);
        expect(world.rockets).toEqual([]);
        expect(world.hero.special?.left).toBe(2);
        world.enemies.push(enemyAt("carapace", 200, 20), enemyAt("carapace", 214, 20));
        run(world, held({ fire: true }), 30);
        expect(world.rockets).toEqual([]);
        expect(world.hero.special?.left).toBe(2);
        run(world, held({ secondary: true }), Math.ceil((ROCKET.cooldown * 2) / DT));
        expect(world.hero.special).toBeNull();
        run(world, noInput(), 120);
        expect(world.rockets).toEqual([]);
        expect(world.enemies.filter((enemy) => enemy.kind === "carapace")).toEqual([]);
    });

    it("stops shots on husks, which nothing breaks and which hurt to touch", () => {
        const world = playing();
        bystander(world);
        const husk = { size: "small" as const, x: 150, y: 60 };
        world.husks.push(husk);
        world.bolts.push(boltAt(140, 63, 300));
        world.globs.push({ x: 166, y: 63, vx: -GLOB.speed, vy: 0 });
        run(world, noInput(), 10);
        expect([world.bolts, world.globs]).toEqual([[], []]);
        expect(world.husks).toHaveLength(1);
        expect(husk.x).toBeLessThan(150);
        world.hero.x = husk.x;
        world.hero.y = husk.y;
        step(world, noInput(), DT);
        expect(world.hero.pips).toBe(HERO.pips - 1);
        run(world, noInput(), Math.ceil((150 + HUSK.small.width) / HUSK.speed / DT) + 1);
        expect(world.husks).toEqual([]);
    });

    it("brings husks with the waves only from level 3", () => {
        for (const level of [1, 2, 3]) {
            const world = playing();
            world.level = level;
            step(world, noInput(), DT);
            expect(world.husks.length > 0, String(level)).toBe(level >= HUSK.from);
        }
    });

    it("brings mists from level 4, which hurt and stop nothing as they drift by", () => {
        for (const level of [3, 4]) {
            const world = playing();
            world.level = level;
            step(world, noInput(), DT);
            expect(world.mists.length > 0, String(level)).toBe(level >= MIST.from);
        }
        const world = playing();
        bystander(world);
        const mist = { size: "large" as const, x: 100, y: 40 };
        world.mists.push(mist);
        world.hero.x = 110;
        world.hero.y = 50;
        world.enemies.push(enemyAt("carapace", 150, 60));
        world.bolts.push(boltAt(120, 66, 300));
        step(world, noInput(), DT);
        expect(world.hero.pips).toBe(HERO.pips);
        expect(world.enemies[0]?.hp).toBe(hpOf("carapace", 0));
        run(world, noInput(), 10);
        expect(world.enemies[0]?.hp).toBeLessThan(hpOf("carapace", 0));
        expect(mist.x).toBeLessThan(100);
        run(world, noInput(), Math.ceil((100 + MIST.large.width) / MIST.speed / DT) + 1);
        expect(world.mists).toEqual([]);
    });

    it("drops fewer power-ups in higher levels", () => {
        const kills = [1, 2, 3, 5, 8].map((level) => dropChance(level, 1));
        expect(kills).toEqual([...kills].sort((a, b) => b - a));
        expect(kills[0]).toBe(PICKUP.dropChance);
        const clears = [1, 2, 3, 5, 8].map(clearChance);
        expect(clears[0]).toBe(1);
        expect(clears).toEqual([...clears].sort((a, b) => b - a));
        expect(clears.at(-1)).toBeGreaterThan(0);
    });

    it("shares out drops by weights that add up to 1", () => {
        const total = Object.values(PICKUP.weights).reduce((sum, weight) => sum + weight, 0);
        expect(total).toBeCloseTo(1, 10);
    });

    it("drops every kind of power-up that has a weight, the barrier too", () => {
        const rng = seeded(1);
        const kinds = new Set(Array.from({ length: 2000 }, () => dropKind(rng)));
        expect([...kinds].sort()).toEqual(Object.keys(PICKUP.weights).sort());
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

    it("clears the level when the boss is beaten and starts the next, with full pips", () => {
        const world = playing();
        const boss = bossIn(world);
        boss.hp = 1;
        world.hero.pips = 1;
        world.bolts.push(boltAt(boss.x + 10, boss.y + 10));
        step(world, noInput(), DT);
        expect(world.boss).toBeNull();
        expect(world.score).toBe(BOSS.pointsPerLevel);
        expect(world.level).toBe(2);
        expect(world.phase).toBe("banner");
        expect(world.hero.pips).toBe(HERO.pips);
        run(world, noInput(), Math.ceil(LEVEL.banner / DT) + 1);
        expect(world.phase).toBe("playing");
        expect(world.wave).toBe(0);
        expect(world.queue.length).toBeGreaterThan(0);
    });

    it("brings the press to boss fights from level 3, pushing the hero, gone with her", () => {
        for (const level of [2, 3]) {
            const world = playing();
            world.level = level;
            bossIn(world);
            expect(world.press !== null, String(level)).toBe(level >= PRESS.from);
        }
        const world = playing();
        world.level = PRESS.from;
        const boss = bossIn(world);
        world.hero.x = 0;
        boss.hp = 1e6;
        world.hero.shield = 1e6;
        run(world, noInput(), Math.round(PRESS.period / 2 / DT));
        const edge = pressEdge(world.press);
        expect(edge).toBeGreaterThan(SCREEN.width * PRESS.reach * 0.9);
        expect(world.hero.x).toBe(edge);
        run(world, held({ left: true }), 10);
        expect(world.hero.x).toBeGreaterThanOrEqual(pressEdge(world.press));
        boss.hp = 0;
        step(world, noInput(), DT);
        expect(world.press).toBeNull();
    });

    it("shows victory after level 3's boss, and Enter carries on", () => {
        const world = playing();
        world.level = LEVEL.victoryAfter;
        const boss = bossIn(world);
        boss.hp = 1;
        world.bolts.push(boltAt(boss.x + 10, boss.y + 10));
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

describe("restarting", () => {
    /** A world in play some way into its run, with points scored and a gun found. */
    function midRun(): World {
        const world = playing();
        world.level = 2;
        world.wave = 2;
        world.score = 1200;
        world.hero.arsenal.push("slugGun");
        world.hero.medkits = 2;
        run(world, held({ fire: true }), 30);
        return world;
    }

    it("asks first during a run, paused under the question, which nothing but its keys changes", () => {
        const world = midRun();
        takeCues(world);
        press(world, "restart");
        expect([world.paused, world.restartAsked]).toEqual([true, true]);
        expect(takeCues(world)).toEqual(["pause"]);
        const before = structuredClone(world);
        run(world, held({ fire: true, up: true }), 120);
        const others = [
            "fire",
            "secondary",
            "shield",
            "medkit",
            "next",
            "restart",
            "sound",
        ] as const;
        for (const action of others) {
            press(world, action);
        }
        resume(world);
        expect(world).toEqual(before);
    });

    it("goes back to the pause on Escape or P, never running, and asks again on R", () => {
        for (const back of ["halt", "pause"] as const) {
            const world = midRun();
            press(world, "restart");
            const asked = structuredClone(world);
            press(world, back);
            expect([world.paused, world.restartAsked], back).toEqual([true, false]);
            expect({ ...world, restartAsked: true }, back).toEqual(asked);
            press(world, "restart");
            expect([world.paused, world.restartAsked], back).toEqual([true, true]);
        }
    });

    it("asks from a pause too, and starts a new run on Enter, the best kept", () => {
        const world = midRun();
        world.best = 1500;
        press(world, "pause");
        takeCues(world);
        press(world, "restart");
        expect(takeCues(world)).toEqual([]);
        press(world, "confirm");
        expect([world.phase, world.paused, world.restartAsked]).toEqual(["banner", false, false]);
        expect([world.level, world.wave, world.score, world.time]).toEqual([1, 0, 0, 0]);
        expect([world.hero.arsenal, world.hero.medkits, world.hero.pips]).toEqual([
            ["blaster"],
            0,
            HERO.pips,
        ]);
        expect(world.best).toBe(1500);
        expect(takeCues(world)).toEqual(["sector"]);
    });

    it("asks on the victory screen, going back to it or starting over from the first level", () => {
        const world = midRun();
        world.phase = "victory";
        press(world, "restart");
        expect([world.paused, world.restartAsked]).toEqual([false, true]);
        press(world, "halt");
        expect([world.phase, world.restartAsked]).toEqual(["victory", false]);
        press(world, "restart");
        press(world, "confirm");
        expect([world.phase, world.level, world.score]).toEqual(["banner", 1, 0]);
    });

    it("starts a run at once on the title or game over, with no run to lose", () => {
        const title = newWorld(1, 0);
        expect(startsRun(title, "restart")).toBe(true);
        press(title, "restart");
        expect([title.phase, title.restartAsked]).toEqual(["banner", false]);
        const over = midRun();
        over.phase = "over";
        press(over, "restart");
        expect([over.phase, over.level, over.score, over.restartAsked]).toEqual([
            "banner",
            1,
            0,
            false,
        ]);
    });

    it("says which keys start a new run, as pressing them does", () => {
        const actions = ["confirm", "restart", "fire", "pause", "halt", "medkit"] as const;
        const worlds: [string, () => World][] = [
            ["title", () => newWorld(1, 0)],
            ["over", () => Object.assign(midRun(), { phase: "over" })],
            ["playing", midRun],
            ["paused", () => Object.assign(midRun(), { paused: true })],
            ["victory", () => Object.assign(midRun(), { phase: "victory" })],
            ["asked", () => Object.assign(midRun(), { paused: true, restartAsked: true })],
        ];
        for (const [name, make] of worlds) {
            for (const action of actions) {
                const world = make();
                world.score = 1;
                const said = startsRun(world, action);
                press(world, action);
                expect(said, `${name} ${action}`).toBe(world.level === 1 && world.score === 0);
            }
        }
    });
});

describe("rapid fire", () => {
    it("fires the volley more often with each stack of rapid fire, twice as often at the most", () => {
        const volleys = (stacks: number) => {
            const world = playing();
            bystander(world);
            world.hero.rapid = stacks;
            takeCues(world);
            run(world, held({ fire: true }), 120);
            return takeCues(world).filter((cue) => cue === "fire").length;
        };
        const [none, one, most] = [0, 1, RAPID.most].map(volleys);
        expect(one).toBeGreaterThan(none ?? 0);
        expect(most).toBeGreaterThan(one ?? 0);
        const hero = playing().hero;
        for (const tier of [1, TOP_TIER]) {
            const plain = cooldownOf({ ...hero, tier, rapid: 0 });
            const once = plain / (1 + RAPID.perStack);
            expect(cooldownOf({ ...hero, tier, rapid: 1 })).toBeCloseTo(once, 10);
            expect(cooldownOf({ ...hero, tier, rapid: RAPID.most })).toBeCloseTo(plain / 2, 10);
            expect(cooldownOf({ ...hero, tier, rapid: RAPID.most + 3 })).toBeCloseTo(plain / 2, 10);
        }
    });

    it("stacks rapid fire up to five, untimed, and scores one taken at five", () => {
        const world = playing();
        bystander(world);
        for (let stack = 1; stack <= RAPID.most; stack += 1) {
            take(world, "rapid");
            expect(world.hero.rapid).toBe(stack);
        }
        expect(world.score).toBe(0);
        take(world, "rapid");
        expect(world.hero.rapid).toBe(RAPID.most);
        expect(world.score).toBe(PICKUP.maxedPoints);
        run(world, noInput(), 60 * 60);
        expect(world.hero.rapid).toBe(RAPID.most);
    });

    it("takes a stack of rapid fire for a hit before a weapon tier, past the barrier", () => {
        const world = playing();
        bystander(world);
        world.hero.tier = 3;
        world.hero.rapid = 2;
        world.hero.barrier = 1;
        spit(world);
        expect([world.hero.rapid, ...standing(world)]).toEqual([2, 0, HERO.pips, 3]);
        recover(world);
        spit(world);
        expect([world.hero.rapid, ...standing(world)]).toEqual([1, 0, HERO.pips - 1, 3]);
        recover(world);
        spit(world);
        expect([world.hero.rapid, ...standing(world)]).toEqual([0, 0, HERO.pips - 2, 3]);
        recover(world);
        spit(world);
        expect([world.hero.rapid, ...standing(world)]).toEqual([0, 0, HERO.pips - 3, 2]);
        recover(world);
        world.hero.rapid = 1;
        world.hero.shield = PICKUP.shield;
        spit(world);
        expect([world.hero.rapid, ...standing(world)]).toEqual([1, 0, HERO.pips - 3, 2]);
    });

    it("keeps rapid fire from level to level, and starts a new run without it", () => {
        const world = playing();
        world.hero.rapid = 3;
        const boss = bossIn(world);
        boss.hp = 1;
        world.bolts.push(boltAt(boss.x + 10, boss.y + 10));
        step(world, noInput(), DT);
        expect(world.level).toBe(2);
        expect(world.hero.rapid).toBe(3);
        world.phase = "over";
        press(world, "confirm");
        expect(world.hero.rapid).toBe(0);
    });

    it("drops rapid fire the most of any kind", () => {
        const { rapid, ...others } = PICKUP.weights;
        expect(rapid).toBeGreaterThan(Math.max(...Object.values(others)));
    });
});

/** The hero's stock: its medkits and spare shields kept. */
function stock(world: World): number[] {
    return [world.hero.medkits, world.hero.spareShields];
}

describe("the stock", () => {
    it("keeps heals as medkits and shields as spare shields, up to three, scoring for one more", () => {
        const world = playing();
        bystander(world);
        world.hero.pips = 2;
        for (let kept = 1; kept <= STOCK.medkits; kept += 1) {
            take(world, "heal");
            take(world, "shield");
            expect([...stock(world), world.hero.pips, world.hero.shield], String(kept)).toEqual([
                kept,
                kept,
                2,
                0,
            ]);
        }
        expect(world.score).toBe(0);
        take(world, "heal");
        expect([...stock(world), world.score]).toEqual([3, 3, PICKUP.maxedPoints]);
        take(world, "shield");
        expect([...stock(world), world.score]).toEqual([3, 3, PICKUP.maxedPoints * 2]);
        expect(STOCK).toEqual({ medkits: 3, shields: 3 });
    });

    it("keeps a heal taken at full health as a medkit, never raising the weapon", () => {
        const world = playing();
        bystander(world);
        take(world, "heal");
        expect([world.hero.pips, world.hero.tier, world.hero.medkits, world.score]).toEqual([
            HERO.pips,
            1,
            1,
            0,
        ]);
        world.hero.tier = TOP_TIER;
        take(world, "heal");
        expect([world.hero.tier, world.hero.medkits, world.score]).toEqual([TOP_TIER, 2, 0]);
    });

    it("heals two pips with a medkit, up to five, spending one each time, never the weapon", () => {
        const world = playing();
        bystander(world);
        world.hero.pips = 2;
        world.hero.tier = 2;
        world.hero.medkits = 3;
        press(world, "medkit");
        expect([world.hero.pips, world.hero.medkits]).toEqual([2 + PICKUP.heal, 2]);
        press(world, "medkit");
        expect([world.hero.pips, world.hero.medkits, world.hero.tier]).toEqual([HERO.pips, 1, 2]);
    });

    it("does nothing with a medkit at full health, keeping it, or with none kept", () => {
        const world = playing();
        bystander(world);
        world.hero.medkits = 2;
        press(world, "medkit");
        expect([world.hero.pips, world.hero.medkits]).toEqual([HERO.pips, 2]);
        world.hero.pips = 3;
        world.hero.medkits = 0;
        press(world, "medkit");
        expect([world.hero.pips, world.hero.medkits]).toEqual([3, 0]);
    });

    it("raises a spare shield for its time, spending one, and blocks hits behind it", () => {
        const world = playing();
        bystander(world);
        world.hero.tier = 3;
        world.hero.spareShields = 2;
        press(world, "shield");
        expect([world.hero.shield, world.hero.spareShields]).toEqual([PICKUP.shield, 1]);
        spit(world);
        expect([world.hero.pips, world.hero.tier, world.hero.invulnerable]).toEqual([
            HERO.pips,
            3,
            0,
        ]);
    });

    it("does nothing with the shield key while one is up, or with none kept", () => {
        const world = playing();
        bystander(world);
        world.hero.spareShields = 2;
        press(world, "shield");
        run(world, noInput(), 10);
        const left = world.hero.shield;
        press(world, "shield");
        expect([world.hero.shield, world.hero.spareShields]).toEqual([left, 1]);
        run(world, noInput(), Math.ceil(PICKUP.shield / DT));
        expect(world.hero.shield).toBe(0);
        press(world, "shield");
        expect([world.hero.shield, world.hero.spareShields]).toEqual([PICKUP.shield, 0]);
        world.hero.shield = 0;
        press(world, "shield");
        expect([world.hero.shield, world.hero.spareShields]).toEqual([0, 0]);
    });

    it("spends nothing while paused, nor resumes, and spends in a level's banner", () => {
        const world = playing();
        bystander(world);
        world.hero.pips = 2;
        world.hero.medkits = 1;
        world.hero.spareShields = 1;
        pause(world);
        for (const action of ["medkit", "shield", "secondary"] as const) {
            press(world, action);
        }
        expect([...stock(world), world.hero.pips, world.hero.shield]).toEqual([1, 1, 2, 0]);
        expect(world.paused).toBe(true);
        const banner = newWorld(1, 0);
        press(banner, "confirm");
        expect(banner.phase).toBe("banner");
        banner.hero.pips = 2;
        banner.hero.medkits = 1;
        banner.hero.spareShields = 1;
        press(banner, "medkit");
        press(banner, "shield");
        expect([...stock(banner), banner.hero.pips, banner.hero.shield]).toEqual([
            0,
            0,
            2 + PICKUP.heal,
            PICKUP.shield,
        ]);
    });

    it("spends nothing on the title, game over or the victory screen", () => {
        for (const phase of ["title", "over", "victory"] as const) {
            const world = playing();
            world.phase = phase;
            world.hero.pips = 2;
            world.hero.medkits = 1;
            world.hero.spareShields = 1;
            press(world, "medkit");
            press(world, "shield");
            expect([...stock(world), world.hero.pips, world.hero.shield], phase).toEqual([
                1, 1, 2, 0,
            ]);
        }
    });

    it("keeps the stock and the super weapon into the next level, and starts a new run empty", () => {
        const world = playing();
        const boss = bossIn(world);
        boss.hp = 1;
        world.hero.medkits = 2;
        world.hero.spareShields = 3;
        world.hero.special = { kind: "rockets", left: 5, cooldown: 0, firing: false };
        world.bolts.push(boltAt(boss.x + 10, boss.y + 10));
        step(world, noInput(), DT);
        expect([world.level, world.phase]).toEqual([2, "banner"]);
        run(world, noInput(), Math.ceil(LEVEL.banner / DT) + 1);
        expect(world.phase).toBe("playing");
        expect(stock(world)).toEqual([2, 3]);
        expect(world.hero.special?.left).toBe(5);
        world.phase = "over";
        press(world, "confirm");
        expect([...stock(world), world.hero.special]).toEqual([0, 0, null]);
    });
});

describe("the world's cues", () => {
    /** Steps once with `input`; returns the cues of that step alone. */
    function heard(world: World, input: Input = noInput()): Cue[] {
        takeCues(world);
        step(world, input, DT);
        return takeCues(world);
    }

    /** A bolt standing on `enemy`, so the next step strikes it. */
    function boltOn(world: World, enemy: { x: number; y: number }): void {
        world.bolts.push(boltAt(enemy.x, enemy.y));
    }

    it("hands the cues over in order and keeps none", () => {
        const world = newWorld(1, 0);
        expect(world.cues).toEqual([]);
        press(world, "confirm");
        press(world, "pause");
        expect(takeCues(world)).toEqual(["sector", "pause"]);
        expect(world.cues).toEqual([]);
    });

    it("plays a sector's tune as a run starts, and blips for a pause and resume by the player", () => {
        const world = newWorld(1, 0);
        press(world, "pause");
        expect(takeCues(world)).toEqual([]);
        press(world, "confirm");
        expect(takeCues(world)).toEqual(["sector"]);
        press(world, "halt");
        press(world, "pause");
        expect(takeCues(world)).toEqual(["pause", "resume"]);
        pause(world);
        expect(takeCues(world)).toEqual([]);
    });

    it("sounds each volley, a strike that leaves one standing, and a kill by its size", () => {
        const world = playing();
        bystander(world);
        expect(heard(world, held({ fire: true }))).toEqual(["fire"]);
        world.bolts = [];
        const tough = enemyAt("carapace", 200, 80);
        world.enemies.push(tough);
        boltOn(world, tough);
        expect(heard(world)).toEqual(["hit"]);
        const kills: Record<EnemyKind, Cue> = {
            mite: "pop",
            skitter: "pop",
            stinger: "pop",
            spitter: "splat",
            carapace: "crunch",
            hatcher: "crunch",
        };
        for (const [kind, cue] of Object.entries(kills)) {
            const enemy = enemyAt(kind as EnemyKind, 200, 120);
            enemy.hp = 1;
            world.enemies.push(enemy);
            boltOn(world, enemy);
            expect(heard(world), kind).toContain(cue);
        }
    });

    it("sounds a hit on the barrier, its breaking, a hit on the hero and the end", () => {
        const world = playing();
        bystander(world);
        world.hero.barrier = 2;
        takeCues(world);
        spit(world);
        expect(takeCues(world)).toEqual(["clang"]);
        recover(world);
        spit(world);
        expect(takeCues(world)).toEqual(["shatter"]);
        recover(world);
        world.hero.pips = 2;
        spit(world);
        expect(takeCues(world)).toEqual(["hurt"]);
        recover(world);
        spit(world);
        expect(takeCues(world)).toEqual(["hurt", "over"]);
    });

    it("chimes as a power-up drops and as it is taken, a super weapon its own way", () => {
        const world = playing();
        expect(heard(world)).toContain("drop");
        bystander(world);
        world.pickups = [];
        takeCues(world);
        take(world, "shield");
        expect(takeCues(world)).toEqual(["pickup"]);
        take(world, "rockets");
        expect(takeCues(world)).toEqual(["power"]);
    });

    it("chimes as a shield goes up and a medkit heals, and is silent when either does nothing", () => {
        const world = playing();
        bystander(world);
        world.hero.spareShields = 1;
        world.hero.medkits = 1;
        takeCues(world);
        press(world, "medkit");
        press(world, "shield");
        press(world, "shield");
        expect(takeCues(world)).toEqual(["power"]);
        world.hero.pips = 2;
        press(world, "medkit");
        press(world, "medkit");
        expect(takeCues(world)).toEqual(["pickup"]);
    });

    it("sounds a rocket as it leaves and as it bursts", () => {
        const world = playing();
        bystander(world);
        world.hero.special = { kind: "rockets", left: 1, cooldown: 0, firing: false };
        world.enemies.push(enemyAt("carapace", 200, 20));
        expect(heard(world, held({ secondary: true }))).toContain("rocket");
        const cues: Cue[] = [];
        for (let index = 0; index < 120 && !cues.includes("blast"); index += 1) {
            cues.push(...heard(world));
        }
        expect(cues).toContain("blast");
    });

    it("hums the beam only while it burns in play", () => {
        const world = playing();
        bystander(world);
        world.hero.special = { kind: "beam", left: BEAM.time, cooldown: 0, firing: false };
        step(world, held({ secondary: true }), DT);
        expect(beaming(world)).toBe(true);
        step(world, held({ fire: true }), DT);
        expect(beaming(world)).toBe(false);
        step(world, held({ secondary: true }), DT);
        world.phase = "banner";
        expect(beaming(world)).toBe(false);
    });

    it("warns once as a stinger lines up for its dart", () => {
        const world = playing();
        bystander(world);
        const stinger = enemyAt("stinger", 200, 80);
        stinger.x = stinger.hoverX;
        stinger.timer = STINGER.tell + DT / 2;
        world.enemies.push(stinger);
        expect(heard(world)).toEqual(["tell"]);
        expect(heard(world)).toEqual([]);
    });

    it("roars as the Brood Mother comes, and sounds her fan, brood, strikes, charge and fall", () => {
        const world = playing();
        world.level = 2;
        world.wave = WAVE.perLevel - 1;
        expect(heard(world)).toContain("roar");
        const boss = bossIn(world);
        const attack = (index: number) => {
            boss.attack = index;
            boss.timer = 0;
            return heard(world);
        };
        expect(attack(0)).toEqual(["spit"]);
        expect(attack(1)).toEqual(["hatch"]);
        expect(attack(3)).toEqual(["windup"]);
        boss.mode = "idle";
        world.enemies = [];
        world.globs = [];
        world.hero.shield = 1e6;
        boss.timer = 1e6;
        boltOn(world, boss);
        expect(heard(world)).toEqual(["thud"]);
        boss.hp = 1;
        boltOn(world, boss);
        expect(heard(world)).toEqual(["thud", "fall", "sector"]);
    });

    it("plays the victory after the last level's boss", () => {
        const world = playing();
        world.level = LEVEL.victoryAfter;
        const boss = bossIn(world);
        boss.hp = 1;
        world.bolts.push(boltAt(boss.x + 10, boss.y + 10));
        expect(heard(world)).toEqual(["thud", "fall", "victory"]);
    });

    it("plays the same run whether its cues are taken or left", () => {
        const play = (taking: boolean) => {
            const world = newWorld(42, 0);
            press(world, "confirm");
            for (let index = 0; index < 1500; index += 1) {
                step(world, held({ fire: true, up: index % 120 < 60 }), DT);
                if (taking) {
                    takeCues(world);
                }
            }
            return world;
        };
        const left = play(false);
        expect(left.cues.length).toBeGreaterThan(0);
        expect(play(true)).toEqual({ ...left, cues: [] });
    });
});

/** A world in play holding every gun, `gun` in hand, with nothing on screen. */
function holding(gun: WeaponKind, tier = 1): World {
    const world = playing();
    bystander(world);
    world.hero.arsenal = [...GUNS];
    world.hero.weapon = gun;
    world.hero.tier = tier;
    return world;
}

/** The middle of the hero's muzzle line: where a bolt's middle leaves from. */
function muzzle(world: World) {
    return { x: world.hero.x + HERO.muzzleX, y: world.hero.y + HERO.muzzleY };
}

/** A carapace standing on the muzzle's line, its left edge `dx` ahead of the muzzle. */
function onLine(world: World, dx: number): Enemy {
    const { x, y } = muzzle(world);
    const enemy = enemyAt("carapace", x + dx, y - CARAPACE.height / 2);
    world.enemies.push(enemy);
    return enemy;
}

/** Steps once with fire held, and secondary fire too when `secondary`; returns that step's cues. */
function shoot(world: World, secondary = false): Cue[] {
    takeCues(world);
    step(world, held({ fire: true, secondary }), DT);
    return takeCues(world);
}

/** A world that fired `gun` once at `tier`, a line of carapaces before it. */
function firedOnce(gun: WeaponKind, tier: number): World {
    const world = holding(gun, tier);
    for (let index = 0; index < 8; index += 1) {
        onLine(world, 40 + index * 20);
    }
    shoot(world);
    return world;
}

/**
 * Steps `world` with `input` until `done`, at most `most` steps, doing `between` after each;
 * returns the steps taken and the cues heard.
 */
function stepUntil(
    world: World,
    input: Input,
    done: () => boolean,
    between: () => void = () => undefined,
): { steps: number; cues: Cue[] } {
    const cues: Cue[] = [];
    let steps = 0;
    while (!done() && steps < 240) {
        step(world, input, DT);
        cues.push(...takeCues(world));
        between();
        steps += 1;
    }
    return { steps, cues };
}

/** How far each of `bolts` strays above and below `line` over `steps` steps of `world`. */
function strays(world: World, bolts: readonly Bolt[], line: number, steps: number): number[][] {
    const offsets = bolts.map((bolt) => [bolt.y - line]);
    for (let index = 0; index < steps; index += 1) {
        step(world, noInput(), DT);
        for (const [at, bolt] of bolts.entries()) {
            offsets[at]?.push(bolt.y - line);
        }
    }
    return offsets.map((each) => [Math.min(...each), Math.max(...each)]);
}

/**
 * Steps `world` `steps` times with nothing held; returns the furthest right any bolt's right edge
 * reached, and how many sparks bolts struck on husks.
 */
function follow(world: World, steps: number): { furthest: number; sparks: number } {
    let furthest = Number.NEGATIVE_INFINITY;
    let sparks = 0;
    for (let index = 0; index < steps; index += 1) {
        step(world, noInput(), DT);
        sparks += world.bursts.filter((one) => one.kind === "spark" && one.age <= DT).length;
        const edges = world.bolts.map((bolt) => bolt.x + BOLTS[bolt.kind].width);
        furthest = Math.max(furthest, ...edges);
    }
    return { furthest, sparks };
}

/** A world in play on the boss, the hero holding `gun` with its muzzle on her middle, 80 px off. */
function facingBoss(gun: WeaponKind) {
    const world = playing();
    world.hero.arsenal = [...GUNS];
    world.hero.weapon = gun;
    const boss = bossIn(world);
    world.hero.x = boss.x - 80;
    world.hero.y = boss.y + BOSS.height / 2 - HERO.muzzleY;
    return { world, boss };
}

/** The kinds of `count` drops at the middle of `world`, with only `kept` on screen at each. */
function drops(world: World, kept: World["pickups"], count: number): PickupKind[] {
    return Array.from({ length: count }, () => {
        world.pickups = [...kept];
        dropAt(world, { x: 100, y: 100 });
        return world.pickups.at(-1)?.kind ?? "heal";
    });
}

/** The guns that drop. */
const DROPPED: readonly PickupKind[] = GUNS.filter((gun) => gun !== "blaster");

/** A run from `seed` holding every gun, fired throughout, switching to the next now and then. */
function playGuns(seed: number): World {
    const world = newWorld(seed, 0);
    press(world, "confirm");
    world.hero.arsenal = [...GUNS];
    for (let index = 0; index < 3000; index += 1) {
        if (index % 150 === 0) {
            press(world, "next");
        }
        const up = Math.floor(index / 90) % 2 === 0;
        step(world, held({ fire: true, up, down: !up }), DT);
    }
    return world;
}

describe("guns firing", () => {
    it("fires each volley gun's shots at each of its tiers, at its tier's pace", () => {
        const guns: [WeaponKind, string, number[], readonly { cooldown: number }[]][] = [
            ["blaster", "bolt", [1, 2, 3, 5], BLASTER.tiers],
            ["slugGun", "slug", [1, 2, 3, 3], SLUG_GUN.tiers],
            ["flakCannon", "shell", [1, 2, 3, 3], FLAK_CANNON.tiers],
            ["rippleGun", "ripple", [1, 2, 3, 4], RIPPLE_GUN.tiers],
        ];
        for (const [gun, kind, counts, table] of guns) {
            const worlds = [1, 2, 3, 4].map((tier) => firedOnce(gun, tier));
            const fired = worlds.map((world) => world.bolts.filter((bolt) => bolt.kind === kind));
            expect(
                fired.map((bolts) => bolts.length),
                gun,
            ).toEqual(counts);
            expect(worlds.map((world) => world.traces.length)).toEqual([0, 0, 0, 0]);
            expect(worlds.map((world) => world.hero.cooldown)).toEqual(
                table.map((one) => one.cooldown),
            );
        }
    });

    it("pulses its tier's lines and arcs its tier's leaps, at their tiers' pace, firing no bolt", () => {
        const pulses = [1, 2, 3, 4].map((tier) => firedOnce("pulseLaser", tier));
        expect(pulses.map((world) => world.traces.length)).toEqual([1, 2, 3, 3]);
        expect(pulses.map((world) => world.hero.cooldown)).toEqual(
            PULSE_LASER.tiers.map((one) => one.cooldown),
        );
        const heights = pulses.map((world) =>
            world.traces.map((trace) => (trace.points[0]?.y ?? 0) - muzzle(world).y),
        );
        expect(heights).toEqual(PULSE_LASER.tiers.map((one) => [...one.lines]));
        const arcs = [1, 2, 3, 4].map((tier) => firedOnce("arcCaster", tier));
        // The muzzle, the first struck, and one point for each leap.
        expect(arcs.map((world) => world.traces[0]?.points.length)).toEqual(
            ARC_CASTER.tiers.map((one) => 2 + one.leaps),
        );
        expect(arcs.map((world) => world.hero.cooldown)).toEqual(
            ARC_CASTER.tiers.map((one) => one.cooldown),
        );
        expect([...pulses, ...arcs].flatMap((world) => world.bolts)).toEqual([]);
    });

    it("never fires sooner for a switch", () => {
        const world = holding("slugGun");
        world.hero.arsenal = ["blaster", "slugGun"];
        shoot(world);
        expect(world.bolts.map((bolt) => bolt.kind)).toEqual(["slug"]);
        press(world, "previous");
        const { steps } = stepUntil(
            world,
            held({ fire: true }),
            () => world.bolts.some((bolt) => bolt.kind === "bolt"),
            () => {
                press(world, "next");
                press(world, "previous");
            },
        );
        expect(steps * DT).toBeGreaterThanOrEqual(SLUG_GUN.tiers[0].cooldown - DT);
    });

    it("burns the beam in place of any gun's shots, and launches rockets beside any", () => {
        for (const gun of GUNS) {
            const world = holding(gun);
            onLine(world, 60);
            world.hero.special = { kind: "beam", left: BEAM.time, cooldown: 0, firing: false };
            const cues = shoot(world, true);
            expect([world.bolts, world.traces], gun).toEqual([[], []]);
            expect(cues, gun).not.toContain(FIRE_CUES[gun]);
            const rockets = holding(gun);
            onLine(rockets, 60);
            rockets.hero.special = { kind: "rockets", left: 3, cooldown: 0, firing: false };
            const both = shoot(rockets, true);
            expect(both, gun).toEqual(expect.arrayContaining(["rocket", FIRE_CUES[gun]]));
        }
    });

    it("sounds each gun as it fires", () => {
        const sounds: Record<WeaponKind, Cue> = {
            blaster: "fire",
            slugGun: "slug",
            pulseLaser: "pulse",
            flakCannon: "lob",
            rippleGun: "ripple",
            arcCaster: "zap",
        };
        for (const gun of GUNS) {
            const world = holding(gun);
            onLine(world, 60);
            expect(shoot(world), gun).toContain(sounds[gun]);
        }
    });
});

describe("holding guns", () => {
    it("switches with Q and E through the guns held only, in order, naming each, never paused", () => {
        const world = playing();
        bystander(world);
        takeCues(world);
        press(world, "next");
        press(world, "previous");
        expect([world.hero.weapon, world.hero.named, takeCues(world)]).toEqual(["blaster", 0, []]);
        world.hero.arsenal = ["blaster", "pulseLaser", "arcCaster"];
        const forth = [1, 2, 3].map(() => {
            press(world, "next");
            return world.hero.weapon;
        });
        expect(forth).toEqual(["pulseLaser", "arcCaster", "blaster"]);
        const back = [1, 2, 3].map(() => {
            press(world, "previous");
            return world.hero.weapon;
        });
        expect(back).toEqual(["arcCaster", "pulseLaser", "blaster"]);
        expect(takeCues(world)).toEqual(Array.from({ length: 6 }, () => "switch"));
        expect(world.hero.named).toBe(ARMS.nameTime);
        expect(hudMiddle(world)).toBe(TEXT.blaster);
        press(world, "next");
        expect(hudMiddle(world)).toBe(TEXT.pulseLaser);
        run(world, noInput(), Math.ceil(ARMS.nameTime / DT) + 1);
        expect(world.hero.named).toBe(0);
        expect(hudMiddle(world)).toContain(TEXT.sector);
        press(world, "pause");
        takeCues(world);
        press(world, "next");
        expect([world.hero.weapon, world.paused, takeCues(world)]).toEqual([
            "pulseLaser",
            true,
            [],
        ]);
        const title = newWorld(1, 0);
        title.hero.arsenal = [...GUNS];
        press(title, "next");
        expect(title.hero.weapon).toBe("blaster");
    });

    it("adds a gun taken up, armed and named at once, and raises the tier for one held", () => {
        const world = playing();
        bystander(world);
        world.hero.tier = 2;
        takeCues(world);
        take(world, "arcCaster");
        expect([world.hero.weapon, world.hero.arsenal]).toEqual([
            "arcCaster",
            ["blaster", "arcCaster"],
        ]);
        expect([world.hero.named, world.hero.tier, world.score]).toEqual([ARMS.nameTime, 2, 0]);
        take(world, "slugGun");
        expect([world.hero.weapon, world.hero.arsenal]).toEqual([
            "slugGun",
            ["blaster", "slugGun", "arcCaster"],
        ]);
        expect(takeCues(world)).toEqual(["power", "power"]);
        take(world, "arcCaster");
        expect([world.hero.weapon, world.hero.tier]).toEqual(["slugGun", 3]);
        expect(world.hero.arsenal).toEqual(["blaster", "slugGun", "arcCaster"]);
        world.hero.tier = TOP_TIER;
        take(world, "slugGun");
        expect(world.score).toBe(PICKUP.maxedPoints);
    });

    it("shares the tier and rapid fire among the guns, through a switch and a hit, losing no gun", () => {
        const world = holding("blaster", 3);
        world.hero.rapid = 1;
        press(world, "next");
        expect([world.hero.weapon, world.hero.tier, world.hero.rapid]).toEqual(["slugGun", 3, 1]);
        const slug = (SLUG_GUN.tiers[2]?.cooldown ?? 0) / (1 + RAPID.perStack);
        expect(cooldownOf(world.hero)).toBeCloseTo(slug, 10);
        spit(world);
        recover(world);
        spit(world);
        expect([world.hero.tier, world.hero.rapid]).toEqual([2, 0]);
        press(world, "previous");
        expect([world.hero.weapon, world.hero.tier, world.hero.rapid]).toEqual(["blaster", 2, 0]);
        take(world, "weapon");
        press(world, "next");
        expect([world.hero.weapon, world.hero.tier]).toEqual(["slugGun", 3]);
        expect(world.hero.arsenal).toEqual(GUNS);
    });

    it("keeps the guns into the next level, and starts a new run with the blaster alone", () => {
        const world = playing();
        world.hero.arsenal = ["blaster", "rippleGun"];
        world.hero.weapon = "rippleGun";
        const boss = bossIn(world);
        boss.hp = 1;
        world.bolts.push(boltAt(boss.x + 10, boss.y + 10));
        step(world, noInput(), DT);
        expect(world.level).toBe(2);
        expect([world.hero.weapon, world.hero.arsenal]).toEqual([
            "rippleGun",
            ["blaster", "rippleGun"],
        ]);
        world.phase = "over";
        press(world, "confirm");
        expect([world.hero.weapon, world.hero.arsenal, world.hero.named]).toEqual([
            "blaster",
            ["blaster"],
            0,
        ]);
    });

    it("switches guns during a level's banner", () => {
        const world = newWorld(1, 0);
        press(world, "confirm");
        expect(world.phase).toBe("banner");
        world.hero.arsenal = [...GUNS];
        takeCues(world);
        press(world, "next");
        expect([world.hero.weapon, takeCues(world)]).toEqual(["slugGun", ["switch"]]);
        press(world, "previous");
        press(world, "previous");
        expect(world.hero.weapon).toBe("arcCaster");
    });

    it("plays the same run from the same seed, switching guns", () => {
        const first = playGuns(42);
        expect(playGuns(42)).toEqual(first);
        expect(first.score).toBeGreaterThan(0);
    });
});

describe("gun drops", () => {
    it("drops no gun on level 1, drawing from the generator as it did before guns", () => {
        const world = playing(9);
        const same = seeded(world.rng.state);
        const plain = Array.from({ length: 500 }, () => dropKind(same));
        expect(drops(world, [], 500)).toEqual(plain);
        expect(world.rng.state).toBe(same.state);
    });

    it("drops guns from level 2, about one drop in six, among those not held or on screen", () => {
        const world = playing(9);
        world.level = ARMS.from;
        const dropped = drops(world, [], 6000).filter((kind) => DROPPED.includes(kind));
        expect(dropped.length / 6000).toBeGreaterThan(ARMS.share * 0.8);
        expect(dropped.length / 6000).toBeLessThan(ARMS.share * 1.2);
        expect(new Set(dropped)).toEqual(new Set(DROPPED));
        world.hero.arsenal = ["blaster", "slugGun", "pulseLaser"];
        const onScreen = [{ kind: "flakCannon" as const, x: 200, y: 40 }];
        const left = drops(world, onScreen, 3000).filter((kind) => DROPPED.includes(kind));
        expect(new Set(left)).toEqual(new Set(["rippleGun", "arcCaster"]));
    });

    it("drops no gun with every gun held, and draws nothing for one", () => {
        const world = playing(9);
        world.level = ARMS.from + 1;
        world.hero.arsenal = [...GUNS];
        const same = seeded(world.rng.state);
        expect(drops(world, [], 500)).toEqual(Array.from({ length: 500 }, () => dropKind(same)));
    });
});

describe("each gun's shots", () => {
    it("punches a slug through a line it kills, to stop at one it does not, and at the boss", () => {
        const world = holding("slugGun");
        const mites = [40, 50, 60, 70, 80].map((dx) => onLine(world, dx));
        for (const mite of mites) {
            mite.hp = 1;
        }
        const wall = onLine(world, 100);
        const behind = onLine(world, 130);
        shoot(world);
        run(world, noInput(), 40);
        expect(world.enemies.filter((enemy) => mites.includes(enemy))).toEqual([]);
        expect(wall.hp).toBe(hpOf("carapace", 0) - (SLUG_GUN.damage - mites.length));
        expect(behind.hp).toBe(hpOf("carapace", 0));
        expect(world.bolts).toEqual([]);
        const fight = playing();
        fight.hero.weapon = "slugGun";
        const boss = bossIn(fight);
        fight.bolts.push(boltOf("slug", { x: boss.x - 4, y: boss.y + 10 }, 200, 0));
        step(fight, noInput(), DT);
        expect(boss.hp).toBe(boss.maxHp - SLUG_GUN.damage);
        expect(fight.bolts).toEqual([]);
    });

    it("strikes all in a pulse's line at once, through to a husk, and leaves acid be", () => {
        const world = holding("pulseLaser");
        const near = onLine(world, 60);
        const far = onLine(world, 120);
        const hidden = onLine(world, 230);
        const aside = enemyAt("carapace", muzzle(world).x + 60, muzzle(world).y + 30);
        world.enemies.push(aside);
        world.husks.push({ size: "large", x: muzzle(world).x + 180, y: muzzle(world).y - 8 });
        world.globs.push({ x: muzzle(world).x + 90, y: muzzle(world).y - 1, vx: 0, vy: 0 });
        expect(shoot(world)).toContain("pulse");
        const full = hpOf("carapace", 0);
        expect([near.hp, far.hp, hidden.hp, aside.hp]).toEqual([full - 1, full - 1, full, full]);
        expect(world.globs).toHaveLength(1);
        expect(world.traces.map((trace) => trace.points.map((point) => point.x))).toEqual([
            [muzzle(world).x, muzzle(world).x + 180],
        ]);
        run(world, noInput(), Math.ceil(PULSE_LASER.life / DT));
        expect(world.traces).toEqual([]);
    });

    it("bursts a flak shell into shards at its fuse, which fade within half the screen", () => {
        const world = holding("flakCannon");
        const from = muzzle(world);
        const fired = shoot(world);
        expect(world.bolts.map((bolt) => bolt.kind)).toEqual(["shell"]);
        const { cues } = stepUntil(world, noInput(), () =>
            world.bolts.every((bolt) => bolt.kind !== "shell"),
        );
        expect([...fired, ...cues]).toContain("flak");
        const shards = world.bolts;
        expect(shards.map((bolt) => bolt.kind)).toEqual(
            Array.from({ length: FLAK_CANNON.shard.count }, () => "shard"),
        );
        // A short-range gun, by the user's choice: the shell bursts once it has flown 80 px, within
        // one step's flight past that, and its shards reach about 120 px from the muzzle.
        const travel = FLAK_CANNON.tiers[0].speed * DT;
        const middle =
            shards.reduce((sum, shard) => sum + shard.x, 0) / shards.length +
            FLAK_CANNON.shard.width / 2;
        const flown = middle - FLAK_CANNON.shell.width / 2 - from.x;
        expect(flown).toBeGreaterThanOrEqual(80 - 1e-6);
        expect(flown).toBeLessThanOrEqual(80 + travel);
        const fade = Math.ceil(FLAK_CANNON.shard.range / FLAK_CANNON.shard.speed / DT);
        // From two steps before the fade to one past it: a whole number of steps' flight can use up
        // a shard's range a hair early.
        run(world, noInput(), fade - 2);
        expect(world.bolts).toHaveLength(FLAK_CANNON.shard.count);
        const { furthest } = follow(world, 3);
        expect(furthest - from.x).toBeGreaterThan(115);
        expect(furthest - from.x).toBeLessThan(130);
        expect(world.bolts).toEqual([]);
    });

    it("lands a direct flak hit's shell and most of its shards on what it burst on", () => {
        // The user's choice: the shards strike the one the shell burst on too. In this setup a
        // carapace 30 px off takes the shell and seven of the eight shards, 16 in all.
        const struck = holding("flakCannon");
        const target = onLine(struck, 30);
        target.hp = 100;
        expect(shoot(struck)).toContain("lob");
        run(struck, noInput(), 30);
        expect(100 - target.hp).toBe(FLAK_CANNON.shell.damage + 7 * FLAK_CANNON.shard.damage);
        expect(struck.bolts).toEqual([]);
        // The boss, struck by the shell, then by all eight shards: 18.
        const fight = playing();
        fight.hero.weapon = "flakCannon";
        const boss = bossIn(fight);
        fight.bolts.push(boltOf("shell", { x: boss.x - 2, y: boss.y + 18 }, 200, 0));
        step(fight, noInput(), DT);
        expect(boss.hp).toBe(boss.maxHp - FLAK_CANNON.shell.damage);
        expect(fight.bolts.map((bolt) => bolt.kind)).toContain("shard");
        run(fight, noInput(), 30);
        const all = FLAK_CANNON.shell.damage + FLAK_CANNON.shard.count * FLAK_CANNON.shard.damage;
        expect(boss.hp).toBe(boss.maxHp - all);
    });

    it("weaves ripples either side of the muzzle's line, within their amplitude", () => {
        const world = holding("rippleGun", TOP_TIER);
        const line = muzzle(world).y - RIPPLE_GUN.height / 2;
        shoot(world);
        const ripples = [...world.bolts];
        expect(ripples).toHaveLength(4);
        const reach = RIPPLE_GUN.amplitude + 1e-9;
        // Long enough for a whole weave and more.
        for (const [lowest = 0, highest = 0] of strays(world, ripples, line, 40)) {
            expect(lowest).toBeGreaterThanOrEqual(-reach);
            expect(highest).toBeLessThanOrEqual(reach);
            expect(highest - lowest).toBeGreaterThan(RIPPLE_GUN.amplitude * 1.9);
        }
        expect(ripples.map((ripple) => ripple.vy)).toEqual([0, 0, 0, 0]);
    });

    it("keeps ripples fired along the top or bottom edge, each weaving back to the right side", () => {
        for (const y of [HUD.height, SCREEN.height - HERO.height]) {
            for (const tier of [1, 2, 3, 4]) {
                const world = holding("rippleGun", tier);
                world.hero.y = y;
                shoot(world);
                const ripples = [...world.bolts];
                run(world, noInput(), 120);
                const out = ripples.map((ripple) => ripple.x >= SCREEN.width);
                expect(out, `y ${y}, tier ${tier}`).toEqual(ripples.map(() => true));
            }
        }
    });

    it("leaps an arc on from one it killed", () => {
        const world = holding("arcCaster");
        const first = onLine(world, 60);
        first.hp = 1;
        const next = onLine(world, 90);
        shoot(world);
        expect(world.enemies).not.toContain(first);
        expect(next.hp).toBe(hpOf("carapace", 0) - 1);
        expect(world.traces[0]?.points).toHaveLength(3);
    });

    it("arcs to the nearest ahead within reach, leaps on within its leap, over husks", () => {
        const world = holding("arcCaster");
        const { x, y } = muzzle(world);
        const behind = enemyAt("carapace", world.hero.x - 30, y - CARAPACE.height / 2);
        world.enemies.push(behind);
        const beyond = onLine(world, ARC_CASTER.reach + 10);
        expect(shoot(world)).toEqual([]);
        expect([world.traces, world.hero.cooldown]).toEqual([[], 0]);
        world.enemies = world.enemies.filter((enemy) => enemy !== beyond);
        const chain = [60, 90, 120, 150].map((dx) => onLine(world, dx));
        const apart = onLine(world, 250);
        world.husks.push({ size: "small", x: x + 30, y: y - 5 });
        expect(shoot(world)).toContain("zap");
        const full = hpOf("carapace", 0);
        // Tier 1 leaps twice: the first three of the chain.
        expect([...chain, apart, behind].map((enemy) => enemy.hp)).toEqual([
            full - 1,
            full - 1,
            full - 1,
            full,
            full,
            full,
        ]);
        world.hero.tier = TOP_TIER;
        world.hero.cooldown = 0;
        shoot(world);
        expect([...chain, apart, behind].map((enemy) => enemy.hp)).toEqual([
            full - 2,
            full - 2,
            full - 2,
            full - 1,
            full,
            full,
        ]);
    });
});

describe("guns on the boss and on husks", () => {
    it("strikes the boss with a pulse and with an arc", () => {
        for (const gun of ["pulseLaser", "arcCaster"] as const) {
            const { world, boss } = facingBoss(gun);
            expect(shoot(world), gun).toContain("thud");
            expect(boss.hp, gun).toBe(boss.maxHp - 1);
        }
    });

    it("ends a boss a pulse or an arc strikes down before she moves again", () => {
        for (const gun of ["pulseLaser", "arcCaster"] as const) {
            const { world, boss } = facingBoss(gun);
            boss.hp = 1;
            boss.attack = 0;
            boss.timer = 0;
            const cues = shoot(world);
            expect(cues, gun).toEqual(expect.arrayContaining(["thud", "fall", "sector"]));
            expect(
                cues.filter((one) => ["spit", "hatch", "windup"].includes(one)),
                gun,
            ).toEqual([]);
            expect([world.level, world.boss, world.globs], gun).toEqual([2, null, []]);
        }
    });

    it("stops a slug on a husk in a spark, sparing what is behind it", () => {
        const world = holding("slugGun");
        const { x, y } = muzzle(world);
        world.husks.push({ size: "large", x: x + 40, y: y - 8 });
        const behind = onLine(world, 90);
        shoot(world);
        const { furthest, sparks } = follow(world, 40);
        expect([world.bolts, sparks]).toEqual([[], 1]);
        expect(furthest).toBeLessThanOrEqual(x + 40 + HUSK.large.width);
        expect(behind.hp).toBe(hpOf("carapace", 0));
    });

    it("bursts a flak shell on a husk into its shards, which the husk stops in turn", () => {
        const world = holding("flakCannon");
        const { x, y } = muzzle(world);
        world.husks.push({ size: "small", x: x + 30, y: y - 5 });
        shoot(world);
        const { cues } = stepUntil(world, noInput(), () =>
            world.bolts.some((bolt) => bolt.kind === "shard"),
        );
        expect(cues).toContain("flak");
        expect(world.bolts.map((bolt) => bolt.kind)).toEqual(
            Array.from({ length: FLAK_CANNON.shard.count }, () => "shard"),
        );
        const { furthest, sparks } = follow(world, 20);
        expect(world.bolts).toEqual([]);
        expect(sparks).toBeGreaterThan(0);
        expect(furthest).toBeLessThanOrEqual(x + 30 + HUSK.small.width);
    });
});
