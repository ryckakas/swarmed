import { describe, expect, it } from "vitest";
import { enemyFrom, hpOf, pointsFor } from "./enemies";
import { pressEdge } from "./hazards";
import { type Input, noInput } from "./input";
import { clearChance, dropChance, dropKind } from "./pickups";
import { seeded } from "./rng";
import { beamBox, beaming } from "./supers";
import {
    BARRIER,
    BEAM,
    BOSS,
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
    RAPID,
    ROCKET,
    SCREEN,
    SKITTER,
    STINGER,
    WAVE,
} from "./tuning";
import type { Cue, Enemy, EnemyKind, PickupKind, World } from "./types";
import { cooldownOf, TOP_TIER } from "./weapons";
import { heroRight, isRunning, newWorld, pause, press, step, takeCues } from "./world";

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
        world.bolts.push({ x: x + 60, y: y + HERO.muzzleY, vx: 0, vy: 0 });
        step(world, noInput(), DT);
        expect(world.enemies.filter((enemy) => enemy.kind === "skitter")).toHaveLength(1);
        world.bolts.push({ x: x + 60, y: y + HERO.muzzleY, vx: 0, vy: 0 });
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
        world.bolts.push({ x: 202, y: 85, vx: 0, vy: 0 });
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

    it("heals up to 5 pips and raises the weapon up to tier 4", () => {
        const world = playing();
        bystander(world);
        world.hero.pips = 2;
        take(world, "heal");
        expect(world.hero.pips).toBe(4);
        take(world, "heal");
        expect(world.hero.pips).toBe(5);
        for (let index = 0; index < 5; index += 1) {
            take(world, "weapon");
        }
        expect(world.hero.tier).toBe(4);
        expect(world.score).toBeGreaterThan(0);
    });

    it("only heals below full health, even when the heal fills it", () => {
        const world = playing();
        bystander(world);
        world.hero.pips = HERO.pips - 1;
        world.hero.tier = 2;
        take(world, "heal");
        expect([world.hero.pips, world.hero.tier, world.score]).toEqual([HERO.pips, 2, 0]);
    });

    it("raises the weapon a tier instead of healing at full health", () => {
        const world = playing();
        bystander(world);
        expect([world.hero.pips, world.hero.tier]).toEqual([HERO.pips, 1]);
        take(world, "heal");
        expect([world.hero.pips, world.hero.tier, world.score]).toEqual([HERO.pips, 2, 0]);
    });

    it("scores as a maxed weapon does for a heal at full health and the top tier", () => {
        const world = playing();
        bystander(world);
        world.hero.tier = TOP_TIER;
        take(world, "heal");
        expect([world.hero.pips, world.hero.tier]).toEqual([HERO.pips, TOP_TIER]);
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

    it("blocks hits behind a shield", () => {
        const world = playing();
        bystander(world);
        world.hero.tier = 3;
        world.pickups.push({ kind: "shield", x: world.hero.x, y: world.hero.y });
        step(world, noInput(), DT);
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
        const { x, y } = world.hero;
        world.enemies.push(enemyAt("carapace", x, y));
        spit(world);
        run(world, noInput(), 5);
        expect(standing(world)).toEqual([BARRIER.hits, HERO.pips, 3]);
        expect(world.hero.invulnerable).toBe(0);
    });

    it("repairs a damaged barrier with a heal, a hit at a time, and leaves the pips alone", () => {
        const world = playing();
        bystander(world);
        world.hero.pips = 2;
        world.hero.barrier = 1;
        take(world, "heal");
        expect(standing(world)).toEqual([2, 2, 1]);
        take(world, "heal");
        expect(standing(world)).toEqual([BARRIER.hits, 2, 1]);
    });

    it("heals as before with the barrier full: pips, and at full pips the weapon", () => {
        const world = playing();
        bystander(world);
        world.hero.pips = 3;
        world.hero.barrier = BARRIER.hits;
        take(world, "heal");
        expect(standing(world)).toEqual([BARRIER.hits, 5, 1]);
        take(world, "heal");
        expect(standing(world)).toEqual([BARRIER.hits, 5, 2]);
        expect(world.score).toBe(0);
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
        world.bolts.push({ x: boss.x + 10, y: boss.y + 10, vx: 0, vy: 0 });
        step(world, noInput(), DT);
        expect([world.level, world.phase]).toEqual([2, "banner"]);
        run(world, noInput(), Math.ceil(LEVEL.banner / DT) + 1);
        expect(world.phase).toBe("playing");
        expect(world.hero.barrier).toBe(2);
        world.phase = "over";
        press(world, "confirm");
        expect(world.hero.barrier).toBe(0);
    });

    it("burns everything in the beam's line, through to a husk, while fire is held", () => {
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
        world.hero.cooldown = 1;
        world.globs.push({ x: 150, y: world.hero.y + HERO.muzzleY - 1, vx: 0, vy: 0 });
        step(world, held({ fire: true }), DT);
        expect(world.enemies).toHaveLength(1);
        expect(world.enemies[0]?.x).toBeGreaterThan(200);
        expect(world.globs).toEqual([]);
        expect(world.bolts).toEqual([]);
        run(world, noInput(), Math.ceil(BEAM.time / DT));
        expect(world.hero.special).toBeNull();
    });

    it("launches a limited number of homing rockets, only with something to hit", () => {
        const world = playing();
        bystander(world);
        world.hero.special = { kind: "rockets", left: 2, cooldown: 0, firing: false };
        run(world, held({ fire: true }), 30);
        expect(world.rockets).toEqual([]);
        expect(world.hero.special?.left).toBe(2);
        world.enemies.push(enemyAt("carapace", 200, 20), enemyAt("carapace", 214, 20));
        run(world, held({ fire: true }), Math.ceil((ROCKET.cooldown * 2) / DT));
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
        world.bolts.push({ x: 140, y: 63, vx: 300, vy: 0 });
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
        world.bolts.push({ x: 120, y: 66, vx: 300, vy: 0 });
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
        world.bolts.push({ x: boss.x + 10, y: boss.y + 10, vx: 0, vy: 0 });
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
        world.bolts.push({ x: boss.x + 10, y: boss.y + 10, vx: 0, vy: 0 });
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

describe("the world's cues", () => {
    /** Steps once with `input`; returns the cues of that step alone. */
    function heard(world: World, input: Input = noInput()): Cue[] {
        takeCues(world);
        step(world, input, DT);
        return takeCues(world);
    }

    /** A bolt standing on `enemy`, so the next step strikes it. */
    function boltOn(world: World, enemy: { x: number; y: number }): void {
        world.bolts.push({ x: enemy.x, y: enemy.y, vx: 0, vy: 0 });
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

    it("sounds a rocket as it leaves and as it bursts", () => {
        const world = playing();
        bystander(world);
        world.hero.special = { kind: "rockets", left: 1, cooldown: 0, firing: false };
        world.enemies.push(enemyAt("carapace", 200, 20));
        expect(heard(world, held({ fire: true }))).toContain("rocket");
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
        step(world, held({ fire: true }), DT);
        expect(beaming(world)).toBe(true);
        step(world, noInput(), DT);
        expect(beaming(world)).toBe(false);
        step(world, held({ fire: true }), DT);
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
        world.bolts.push({ x: boss.x + 10, y: boss.y + 10, vx: 0, vy: 0 });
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
