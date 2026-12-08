import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { noInput } from "./input";
import { clearRun, loadRun, readRun, saveRun } from "./run";
import type { World } from "./types";
import { newWorld, press, step, takeCues } from "./world";

const KEY = "swarmed.game.run";
const BEST = "swarmed.game.best";

/** A storage of `kept`, as `localStorage` is. */
function storage(kept: Map<string, string>) {
    return {
        getItem: (key: string) => kept.get(key) ?? null,
        setItem: (key: string, value: string) => {
            kept.set(key, value);
        },
        removeItem: (key: string) => {
            kept.delete(key);
        },
    };
}

/** A world well into play: the first wave under way, enemies and shots about. */
function inPlay(): World {
    const world = newWorld(7, 0);
    press(world, "confirm");
    const input = { ...noInput(), fire: true };
    for (let frame = 0; frame < 60 * 6; frame += 1) {
        step(world, input, 1 / 60);
    }
    expect(world.phase).toBe("playing");
    expect(world.enemies.length + world.bolts.length).toBeGreaterThan(0);
    return world;
}

/** What `saveRun` kept, parsed. */
function savedIn(kept: Map<string, string>): { version: unknown; world: Record<string, unknown> } {
    return JSON.parse(kept.get(KEY) ?? "null");
}

describe("the run kept between app runs", () => {
    let kept: Map<string, string>;

    beforeEach(() => {
        kept = new Map();
        vi.stubGlobal("localStorage", storage(kept));
    });

    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("comes back as it was saved, paused and silent, and plays on the same", () => {
        const world = inPlay();
        expect(world.cues.length).toBeGreaterThan(0);
        saveRun(world);
        expect(savedIn(kept).world).not.toHaveProperty("cues");
        const back = loadRun();
        expect(back).not.toBeNull();
        expect(back?.paused).toBe(true);
        expect({ ...back, paused: false }).toEqual({ ...world, cues: [] });
        // The same world and the same keys give the same run: the generator came back too, and
        // the same sounds are asked for.
        takeCues(world);
        if (back) {
            back.paused = false;
            const input = { ...noInput(), up: true, fire: true };
            for (let frame = 0; frame < 120; frame += 1) {
                step(world, input, 1 / 60);
                step(back, input, 1 / 60);
            }
            expect(back).toEqual(world);
        }
    });

    it("keeps the victory screen, which the player carries on from", () => {
        const world = inPlay();
        world.phase = "victory";
        saveRun(world);
        expect(loadRun()?.phase).toBe("victory");
    });

    it("leaves the best out, and takes it from the best kept", () => {
        const world = inPlay();
        world.score = 300;
        world.best = 9000;
        saveRun(world);
        expect(savedIn(kept).world).not.toHaveProperty("best");
        expect(loadRun()?.best).toBe(300);
        kept.set(BEST, "800");
        expect(loadRun()?.best).toBe(800);
    });

    it("raises the best kept to a run saved during play that had beaten it", () => {
        const world = inPlay();
        world.score = 1200;
        kept.set(BEST, "800");
        saveRun(world);
        expect(loadRun()?.best).toBe(1200);
        expect(kept.get(BEST)).toBe("1200");
    });

    it("keeps nothing for a world on the title or over, and clears what was kept", () => {
        saveRun(inPlay());
        saveRun(newWorld(1, 0));
        expect(kept.has(KEY)).toBe(false);
        saveRun(inPlay());
        const over = inPlay();
        over.phase = "over";
        saveRun(over);
        expect(kept.has(KEY)).toBe(false);
        saveRun(inPlay());
        clearRun();
        expect(kept.has(KEY)).toBe(false);
    });

    it("reads nothing kept, or nothing it can read, as no run", () => {
        expect(loadRun()).toBeNull();
        for (const text of ["", "{", "null", "42", '"run"', "[]", "{}"]) {
            kept.set(KEY, text);
            expect(loadRun(), text).toBeNull();
        }
    });

    it("reads another version, a field missing or of the wrong type, or the title or over as null", () => {
        saveRun(inPlay());
        const saved = savedIn(kept);
        const world = saved.world;
        expect(readRun(saved)).not.toBeNull();
        const hero = world.hero as Record<string, unknown>;
        const broken: unknown[] = [
            { ...saved, version: 1 },
            { ...saved, version: 2 },
            { ...saved, version: 5 },
            { ...saved, version: "4" },
            { ...saved, version: 3, world: null },
            { world },
            { ...saved, world: null },
            { ...saved, world: [] },
            { ...saved, world: { ...world, phase: "title" } },
            { ...saved, world: { ...world, phase: "over" } },
            { ...saved, world: { ...world, phase: "sideways" } },
            { ...saved, world: { ...world, score: "12" } },
            { ...saved, world: { ...world, level: 0 } },
            { ...saved, world: { ...world, time: Number.NaN } },
            { ...saved, world: { ...world, rng: { state: -1 } } },
            { ...saved, world: { ...world, rng: undefined } },
            { ...saved, world: { ...world, enemies: [{ x: 1, y: 2 }] } },
            { ...saved, world: { ...world, bolts: {} } },
            { ...saved, world: { ...world, boss: { x: 1 } } },
            { ...saved, world: { ...world, hero: { ...hero, pips: undefined } } },
            { ...saved, world: { ...world, hero: { ...hero, tier: 1.5 } } },
            { ...saved, world: { ...world, hero: { ...hero, barrier: undefined } } },
            { ...saved, world: { ...world, hero: { ...hero, barrier: -1 } } },
            { ...saved, world: { ...world, hero: { ...hero, rapid: undefined } } },
            { ...saved, world: { ...world, hero: { ...hero, rapid: 1.5 } } },
            { ...saved, world: { ...world, pickups: [{ x: 1, y: 2, kind: "wall" }] } },
            { ...saved, world: { ...world, hero: { ...hero, special: { kind: "laser" } } } },
            { ...saved, world: { ...world, husks: [{ x: 1, y: 2, size: "huge" }] } },
            { ...saved, world: { ...world, press: { time: 1 } } },
        ];
        for (const value of broken) {
            expect(readRun(value), JSON.stringify(value).slice(0, 80)).toBeNull();
        }
        const { lastKill: _lastKill, ...missing } = world;
        expect(readRun({ ...saved, world: missing })).toBeNull();
    });

    it("keeps the barrier", () => {
        const world = inPlay();
        world.hero.barrier = 2;
        world.pickups.push({ kind: "barrier", x: 200, y: 40 });
        saveRun(world);
        expect(savedIn(kept).version).toBe(4);
        const back = loadRun();
        expect(back?.hero.barrier).toBe(2);
        expect(back?.pickups.at(-1)?.kind).toBe("barrier");
    });

    it("keeps rapid fire, and reads a run kept before it as one without", () => {
        const world = inPlay();
        world.hero.rapid = 3;
        world.pickups.push({ kind: "rapid", x: 200, y: 40 });
        saveRun(world);
        const back = loadRun();
        expect(back?.hero.rapid).toBe(3);
        expect(back?.pickups.at(-1)?.kind).toBe("rapid");
        // A run of version 3, the last before rapid fire, as 0.4.23 wrote it: its hero has none,
        // and plays on so.
        const { rapid: _rapid, ...before } = world.hero;
        const old = { version: 3, world: { ...savedIn(kept).world, hero: before, pickups: [] } };
        kept.set(KEY, JSON.stringify(old));
        const upgraded = loadRun();
        expect(upgraded?.hero.rapid).toBe(0);
        expect({ ...upgraded?.hero, rapid: 3 }).toEqual(world.hero);
        expect(readRun({ ...old, world: { ...old.world, hero: null } })).toBeNull();
    });

    it("never throws without storage, or with storage that refuses", () => {
        const refusing = {
            getItem: () => {
                throw new Error("denied");
            },
            setItem: () => {
                throw new Error("full");
            },
            removeItem: () => {
                throw new Error("denied");
            },
        };
        for (const store of [refusing, undefined]) {
            vi.stubGlobal("localStorage", store);
            expect(loadRun()).toBeNull();
            expect(() => saveRun(inPlay())).not.toThrow();
            expect(() => saveRun(newWorld(1, 0))).not.toThrow();
            expect(() => clearRun()).not.toThrow();
        }
    });
});
