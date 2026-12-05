/**
 * A seeded pseudo-random generator (mulberry32), kept as plain data in the world.
 *
 * The same seed gives the same run, which is what lets the tests play a game through and compare,
 * and the state is one number, so a world copies and compares as plain data.
 */

/** The generator's state: one 32-bit number, moved on by each draw. */
export interface Rng {
    state: number;
}

/** A generator seeded with `seed`. */
export function seeded(seed: number): Rng {
    return { state: seed >>> 0 };
}

/** The next number in [0, 1). */
export function random(rng: Rng): number {
    rng.state = (rng.state + 0x6d2b79f5) >>> 0;
    let t = rng.state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}

/** A number in [low, high). */
export function between(rng: Rng, low: number, high: number): number {
    return low + random(rng) * (high - low);
}

/** One of `items`, or the first when the draw lands past the end. */
export function pick<T>(rng: Rng, items: readonly [T, ...T[]]): T {
    return items[Math.floor(random(rng) * items.length)] ?? items[0];
}
