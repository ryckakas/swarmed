/**
 * The game in progress, kept on this machine in `localStorage` under `swarmed.game.run`, so a run
 * outlasts quitting or reloading Swarmed and comes back where it was, paused.
 *
 * Saved is `{ version, world }` as JSON, leaving the best out: that is `best.ts`'s, and a run
 * restored takes it from there. The sounds asked for and not yet played are left out too: a run
 * comes back silent. A run on the title or over is not one to come back to: saving it
 * clears what was kept, and reading one gives nothing. The victory screen is kept, since the player
 * carries on from it.
 *
 * What a version cannot read costs only itself. Reading goes through `readRun`, which checks the
 * version and every field the game relies on: a save that is corrupt, of another shape or of
 * another version reads as nothing, and the game starts at its title. Version 2 added the new
 * kinds, ranks, super weapons, the speed boost, husks, mists and the press, so a run saved before
 * them is let go; version 3 added the barrier, and a run saved before it is let go the same way.
 * Version 4 added rapid fire: a run of version 3, which a release wrote, had none, so it is read on
 * as a run without any (`UPGRADES`) rather than let go, while a Swarmed that knows only version 3
 * lets a run of version 4 go rather than drop its rapid fire. Storage may be missing or refuse (a
 * private window, a full disk): every access is in a try, as `best.ts`'s are, and the run then
 * lives on only in memory.
 */

import { loadBest, saveBest } from "./best";
import type {
    Boss,
    BossMode,
    Bulk,
    Burst,
    BurstKind,
    Enemy,
    EnemyKind,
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
    World,
} from "./types";
import { pause } from "./world";

const KEY = "swarmed.game.run";
/**
 * The saved run's shape. Change the shape of `World` (or of anything in it), raise the version: a
 * save of the old shape is then ignored rather than read wrong, unless `UPGRADES` brings it to the
 * new shape, for a change that leaves nothing to guess.
 */
const VERSION = 4;

/**
 * The older versions still read, each with what brings its saved world to the current shape, which
 * is then checked as one of the current version is. Version 3 had no rapid fire.
 */
const UPGRADES: Readonly<Record<number, (world: Record<string, unknown>) => unknown>> = {
    3: (world) => (isObject(world.hero) ? { ...world, hero: { ...world.hero, rapid: 0 } } : world),
};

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
    const { best: _best, cues: _cues, ...kept } = world;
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
 * score as its best until the kept one is added, and no sounds to play; null for anything else:
 * another version, a field missing or of the wrong type, or a run on the title or over.
 */
export function readRun(value: unknown): World | null {
    const world = isObject(value) ? currentWorld(value) : null;
    if (!isSaved(world)) {
        return null;
    }
    return { ...world, best: world.score, cues: [] };
}

/** The world kept in `saved`, brought to the current shape; null for a version not read. */
function currentWorld(saved: Record<string, unknown>): unknown {
    if (saved.version === VERSION) {
        return saved.world;
    }
    const upgrade = typeof saved.version === "number" ? UPGRADES[saved.version] : undefined;
    return upgrade && isObject(saved.world) ? upgrade(saved.world) : null;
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

const isShot = record<Shot>({ ...PLACE, vx: isNumber, vy: isNumber });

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
    tier: isOrdinal,
    cooldown: isNumber,
    invulnerable: isNumber,
    shield: isNumber,
    barrier: isCount,
    rapid: isCount,
    boost: isNumber,
    flash: isNumber,
    special: nullable(isSpecial),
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

/** A saved world: every field but the best and the cues, which are not saved. */
type Saved = Omit<World, "best" | "cues">;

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
    bolts: list(isShot),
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
    lastKill: nullable(record<Place>(PLACE)),
    rng: record<World["rng"]>({ state: isUint32 }),
});

function isSaved(value: unknown): value is Saved {
    return SAVED(value);
}
