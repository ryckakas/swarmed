/**
 * The game's data: everything a run is, as plain objects with no methods and no DOM.
 *
 * A world copies and compares as plain data (the generator's state is a number in it), so the
 * tests can play a run through, copy it, step it and compare.
 */

import type { Rng } from "./rng";

/** Where a run is: the title before a first start, a level's banner, play, its end. */
export type Phase = "title" | "banner" | "playing" | "over" | "victory";

/** The swarm's kinds, apart from the boss. */
export type EnemyKind = "skitter" | "spitter" | "carapace";

/** How an enemy's height moves as it comes: straight on, or along a sine wave. */
export type Path = "straight" | "sine";

/** What a power-up gives. */
export type PickupKind = "heal" | "weapon" | "shield";

/** What the boss is doing. */
export type BossMode = "enter" | "idle" | "charge" | "back";

/** A thing on screen, by its top left corner. */
export interface Place {
    x: number;
    y: number;
}

/** A shot: the hero's bolts and the swarm's acid globs. */
export interface Shot extends Place {
    vx: number;
    vy: number;
}

/** The player's trooper. */
export interface Hero extends Place {
    pips: number;
    tier: number;
    cooldown: number;
    invulnerable: number;
    shield: number;
    flash: number;
}

/** One of the swarm. */
export interface Enemy extends Place {
    kind: EnemyKind;
    baseY: number;
    hp: number;
    age: number;
    phase: number;
    path: Path;
    timer: number;
    hoverX: number;
    flash: number;
}

/** An enemy waiting to enter, at `at` seconds into its wave. */
export interface Spawn extends Place {
    at: number;
    kind: EnemyKind;
    path: Path;
    phase: number;
}

/** The Brood Mother. */
export interface Boss extends Place {
    baseY: number;
    hp: number;
    maxHp: number;
    mode: BossMode;
    timer: number;
    attack: number;
    bob: number;
    flash: number;
}

/** A power-up drifting left. */
export interface Pickup extends Place {
    kind: PickupKind;
}

/** What a burst of pixels is the end of, which picks its colours. */
export type BurstKind = "swarm" | "acid" | "hero" | "boss";

/** A burst of pixels where something died or was hit. */
export interface Burst extends Place {
    kind: BurstKind;
    age: number;
    life: number;
}

/** One run of the game, and the screen it is on. */
export interface World {
    phase: Phase;
    paused: boolean;
    time: number;
    level: number;
    wave: number;
    waveTime: number;
    banner: number;
    score: number;
    best: number;
    hero: Hero;
    bolts: Shot[];
    globs: Shot[];
    enemies: Enemy[];
    queue: Spawn[];
    boss: Boss | null;
    pickups: Pickup[];
    bursts: Burst[];
    lastKill: Place | null;
    rng: Rng;
}
