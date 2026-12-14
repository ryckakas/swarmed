/**
 * The game in progress, kept on this machine in `localStorage` under `swarmed.game.run`, so a run
 * outlasts quitting or reloading Swarmed and comes back where it was, paused.
 *
 * Saved is `{ version, world }` as JSON, leaving the best out: that is `best.ts`'s, and a run
 * restored takes it from there. The sounds asked for and not yet played are left out too: a run
 * comes back silent. So is whether R is asking to restart: a run comes back with no question open,
 * and the saved shape is as it was without it, so no version reads it. A run on the title or over is not one to come back to: saving it
 * clears what was kept, and reading one gives nothing. The victory screen is kept, since the player
 * carries on from it.
 *
 * What a version cannot read costs only itself. Reading goes through `readRun`, which checks the
 * version and every field the game relies on: a save that is corrupt, of another shape or of
 * another version reads as nothing, and the game starts at its title. Version 2 added the new
 * kinds, ranks, super weapons, the speed boost, husks, mists and the press, so a run saved before
 * them is let go; version 3 added the barrier, and a run saved before it is let go the same way.
 * Version 4 added rapid fire: a run of version 3, which a release wrote, had none, so it is read on
 * as a run without any rather than let go. Version 5 added the guns: the gun held, the arsenal and
 * how long the HUD still names a gun, every bolt's kind, damage, range and weave, and the traces of
 * pulses and arcs. A run of version 4 had the blaster alone, so it is read on as one holding the
 * blaster alone, its bolts all the blaster's and no traces. Version 6 added the stock, the medkits
 * and spare shields the hero keeps: a run of version 5 is read on with none kept, its super weapon
 * held, if any, now kept until fired. `UPGRADES` brings an older run on a version at a time, so a
 * run of version 3 is read on through 4 and 5 to 6. A Swarmed that knows an older version lets a
 * newer run go rather than drop what it cannot read. Storage may be missing or refuse (a private
 * window, a full disk): every access is in a try, as `best.ts`'s are, and the run then lives on
 * only in memory.
 */

import { loadBest, saveBest } from "./best";
import type {
    Bolt,
    BoltKind,
    Boss,
    BossMode,
    Bulk,
    Burst,
    BurstKind,
    Enemy,
    EnemyKind,
    GunKind,
    Hero,
    Husk,
    Mist,
    Path,
    Phase,
    Pickup,
    PickupKind,
    Place,
    Press,
    Shot,
    Spawn,
    Special,
    SuperKind,
    Trace,
    TraceKind,
    WeaponKind,
    World,
} from "./types";
import { BOLTS } from "./weapons";
import { pause } from "./world";

const KEY = "swarmed.game.run";
/**
 * The saved run's shape. Change the shape of `World` (or of anything in it), raise the version: a
 * save of the old shape is then ignored rather than read wrong, unless `UPGRADES` brings it to the
 * new shape, for a change that leaves nothing to guess.
 */
const VERSION = 6;

/**
 * The older versions still read, each with what brings its saved world to the next version's
 * shape; applied one after another up to the current version, the world is then checked as one of
 * the current version is. Version 3 had no rapid fire; version 4 had the blaster alone, and its
 * bolts were all the blaster's; version 5 kept no medkits or spare shields.
 */
const UPGRADES: Readonly<Record<number, (world: Record<string, unknown>) => unknown>> = {
    3: (world) => withHero(world, { rapid: 0 }),
    4: (world) => ({
        ...withHero(world, { weapon: "blaster", arsenal: ["blaster"], named: 0 }),
        bolts: Array.isArray(world.bolts) ? world.bolts.map(blasterBolt) : world.bolts,
        traces: [],
    }),
    5: (world) => withHero(world, { medkits: 0, spareShields: 0 }),
};

/** `world` with `fields` set on its hero, when it has one to set them on. */
function withHero(world: Record<string, unknown>, fields: object): Record<string, unknown> {
    return isObject(world.hero) ? { ...world, hero: { ...world.hero, ...fields } } : world;
}

/** A bolt of a version before the guns, as the blaster's bolt it was. */
function blasterBolt(bolt: unknown): unknown {
    const { damage, range } = BOLTS.bolt;
    return isObject(bolt) ? { ...bolt, kind: "bolt", damage, range, phase: 0 } : bolt;
}

/** The run kept, paused, with the best from `best.ts`; null when there is none to restore. */
export function loadRun(): World | null {
    let world: World | null;
    try {
        const text = globalThis.localStorage.getItem(KEY);
        world = text === null ? null : readRun(JSON.parse(text));
    } catch {
        return null;
    }
    if (!world) {
        return null;
    }
    pause(world);
    // A run saved during play may have outscored the best, which is kept only when play stops.
    const best = loadBest();
    if (world.score > best) {
        saveBest(world.score);
    }
    world.best = Math.max(best, world.score);
    return world;
}

/**
 * Keeps `world` as the run in progress, without its best. A world on the title or over has no run
 * to keep, so this clears what was kept instead. A refusal is let go: the run is only not kept.
 */
export function saveRun(world: World): void {
    if (world.phase === "title" || world.phase === "over") {
        clearRun();
        return;
    }
    const { best: _best, cues: _cues, restartAsked: _asked, ...kept } = world;
    try {
        globalThis.localStorage.setItem(KEY, JSON.stringify({ version: VERSION, world: kept }));
    } catch {
        // No storage, or full: the run lives on only in this app run.
    }
}

/** Forgets the run kept, if any. */
export function clearRun(): void {
    try {
        globalThis.localStorage.removeItem(KEY);
    } catch {
        // No storage: there is nothing kept to forget.
    }
}

/**
 * The run in `value`, as `saveRun` wrote it now or in a version `UPGRADES` brings on, with its own
 * score as its best until the kept one is added, no sounds to play and no question open; null for
 * anything else: another version, a field missing or of the wrong type, a hero whose guns do not
 * hold together, or a run on the title or over.
 */
export function readRun(value: unknown): World | null {
    const world = isObject(value) ? currentWorld(value) : null;
    if (!(isSaved(world) && armed(world.hero))) {
        return null;
    }
    return { ...world, best: world.score, cues: [], restartAsked: false };
}

/** Whether a hero's arsenal holds the blaster and the gun in hand, and each gun once. */
function armed(hero: Hero): boolean {
    const { arsenal, weapon } = hero;
    return (
        arsenal.includes("blaster") &&
        arsenal.includes(weapon) &&
        new Set(arsenal).size === arsenal.length
    );
}

/**
 * The world kept in `saved`, brought on a version at a time to the current shape; null for a
 * version not read.
 */
function currentWorld(saved: Record<string, unknown>): unknown {
    const version = saved.version;
    if (typeof version !== "number" || !Number.isInteger(version) || version > VERSION) {
        return null;
    }
    let world = saved.world;
    for (let at = version; at < VERSION; at += 1) {
        const upgrade = UPGRADES[at];
        if (!(upgrade && isObject(world))) {
            return null;
        }
        world = upgrade(world);
    }
    return world;
}

/** Whether a value passes. */
type Check = (value: unknown) => boolean;

/** A check for each field of `T`: the compiler holds the checks to the type, field by field. */
type Shape<T> = { readonly [K in keyof T]-?: Check };

function isObject(value: unknown): value is Record<string, unknown> {
    return typeof value === "object" && value !== null && !Array.isArray(value);
}

const isNumber: Check = (value) => typeof value === "number" && Number.isFinite(value);
const isBoolean: Check = (value) => typeof value === "boolean";
const isCount: Check = (value) => Number.isInteger(value) && Number(value) >= 0;
const isOrdinal: Check = (value) => Number.isInteger(value) && Number(value) >= 1;
const isUint32: Check = (value) => isCount(value) && Number(value) < 2 ** 32;

/** One of the names in `names`, which holds every member of the union `T`. */
function oneOf<T extends string>(names: Record<T, true>): Check {
    return (value) => typeof value === "string" && Object.hasOwn(names, value);
}

/** An object with every field of `shape`, each passing its check. */
function record<T>(shape: Shape<T>): Check {
    const fields: [string, Check][] = Object.entries(shape);
    return (value) => isObject(value) && fields.every(([name, check]) => check(value[name]));
}

function list(item: Check): Check {
    return (value) => Array.isArray(value) && value.every(item);
}

function nullable(check: Check): Check {
    return (value) => value === null || check(value);
}

const PLACE: Shape<Place> = { x: isNumber, y: isNumber };

const SHOT: Shape<Shot> = { ...PLACE, vx: isNumber, vy: isNumber };

const isShot = record<Shot>(SHOT);

const isBolt = record<Bolt>({
    ...SHOT,
    kind: oneOf<BoltKind>({ bolt: true, slug: true, shell: true, shard: true, ripple: true }),
    damage: isNumber,
    range: isNumber,
    phase: isNumber,
});

const GUNS: Record<GunKind, true> = {
    slugGun: true,
    pulseLaser: true,
    flakCannon: true,
    rippleGun: true,
    arcCaster: true,
};

const isWeaponKind = oneOf<WeaponKind>({ blaster: true, ...GUNS });

const isTrace = record<Trace>({
    kind: oneOf<TraceKind>({ pulse: true, arc: true }),
    points: list(record<Place>(PLACE)),
    age: isNumber,
    life: isNumber,
});

const isSuperKind = oneOf<SuperKind>({ beam: true, rockets: true });

const isSpecial = record<Special>({
    kind: isSuperKind,
    left: isNumber,
    cooldown: isNumber,
    firing: isBoolean,
});

const isHero = record<Hero>({
    ...PLACE,
    pips: isCount,
    weapon: isWeaponKind,
    arsenal: list(isWeaponKind),
    named: isNumber,
    tier: isOrdinal,
    cooldown: isNumber,
    invulnerable: isNumber,
    shield: isNumber,
    barrier: isCount,
    rapid: isCount,
    boost: isNumber,
    flash: isNumber,
    special: nullable(isSpecial),
    medkits: isCount,
    spareShields: isCount,
});

const isEnemyKind = oneOf<EnemyKind>({
    mite: true,
    skitter: true,
    spitter: true,
    carapace: true,
    stinger: true,
    hatcher: true,
});
const isPath = oneOf<Path>({ straight: true, sine: true });

const isEnemy = record<Enemy>({
    ...PLACE,
    kind: isEnemyKind,
    rank: isCount,
    baseY: isNumber,
    hp: isNumber,
    age: isNumber,
    phase: isNumber,
    path: isPath,
    timer: isNumber,
    hoverX: isNumber,
    flash: isNumber,
});

const isSpawn = record<Spawn>({
    ...PLACE,
    at: isNumber,
    kind: isEnemyKind,
    rank: isCount,
    path: isPath,
    phase: isNumber,
});

const isBoss = record<Boss>({
    ...PLACE,
    baseY: isNumber,
    hp: isNumber,
    maxHp: isNumber,
    mode: oneOf<BossMode>({ enter: true, idle: true, windup: true, charge: true, back: true }),
    timer: isNumber,
    attack: isNumber,
    bob: isNumber,
    flash: isNumber,
});

const isPress = record<Press>({ time: isNumber, reach: isNumber });

const isBulk = oneOf<Bulk>({ small: true, large: true });

const isHusk = record<Husk>({ ...PLACE, size: isBulk });

const isMist = record<Mist>({ ...PLACE, size: isBulk });

const isPickup = record<Pickup>({
    ...PLACE,
    kind: oneOf<PickupKind>({
        heal: true,
        weapon: true,
        shield: true,
        barrier: true,
        speed: true,
        rapid: true,
        beam: true,
        rockets: true,
        ...GUNS,
    }),
});

const isBurst = record<Burst>({
    ...PLACE,
    kind: oneOf<BurstKind>({
        swarm: true,
        acid: true,
        hero: true,
        barrier: true,
        boss: true,
        blast: true,
        spark: true,
    }),
    age: isNumber,
    life: isNumber,
});

/** The phases a run comes back in: the title and game over are not kept. */
const KEPT: Record<Exclude<Phase, "title" | "over">, true> = {
    banner: true,
    playing: true,
    victory: true,
};

/** A saved world: every field but the best, the cues and the question, which are not saved. */
type Saved = Omit<World, "best" | "cues" | "restartAsked">;

const SAVED = record<Saved>({
    phase: oneOf(KEPT),
    paused: isBoolean,
    time: isNumber,
    level: isOrdinal,
    wave: isCount,
    waveTime: isNumber,
    banner: isNumber,
    score: isCount,
    hero: isHero,
    bolts: list(isBolt),
    rockets: list(isShot),
    globs: list(isShot),
    enemies: list(isEnemy),
    queue: list(isSpawn),
    boss: nullable(isBoss),
    press: nullable(isPress),
    husks: list(isHusk),
    mists: list(isMist),
    pickups: list(isPickup),
    bursts: list(isBurst),
    traces: list(isTrace),
    lastKill: nullable(record<Place>(PLACE)),
    rng: record<World["rng"]>({ state: isUint32 }),
});

function isSaved(value: unknown): value is Saved {
    return SAVED(value);
}
