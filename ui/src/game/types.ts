/**
 * The game's data: everything a run is, as plain objects with no methods and no DOM.
 *
 * A world copies and compares as plain data (the generator's state is a number in it), so the
 * tests can play a run through, copy it, step it and compare.
 */

import type { Rng } from "./rng";

/** Where a run is: the title before a first start, a level's banner, play, its end. */
export type Phase = "title" | "banner" | "playing" | "over" | "victory";

/**
 * The swarm's kinds, apart from the boss: mites and skitters are its many, spitters and carapaces
 * its few, and stingers (from level 3) and hatchers (from level 4) come in later levels.
 */
export type EnemyKind = "mite" | "skitter" | "spitter" | "carapace" | "stinger" | "hatcher";

/** How an enemy's height moves as it comes: straight on, or along a sine wave. */
export type Path = "straight" | "sine";

/** A super weapon: the beam lasts a while, the rockets a number of shots. */
export type SuperKind = "beam" | "rockets";

/**
 * What a power-up gives: the plain ones, or a super weapon. The shield is timed; the barrier lasts
 * until broken; rapid fire, the attack speed, stacks and is not timed, lasting until hits take it.
 */
export type PickupKind = "heal" | "weapon" | "shield" | "barrier" | "speed" | "rapid" | SuperKind;

/** What the boss is doing: a charge is wound up first, so the hero sees it coming. */
export type BossMode = "enter" | "idle" | "windup" | "charge" | "back";

/** A thing on screen, by its top left corner. */
export interface Place {
    x: number;
    y: number;
}

/** A shot: the hero's bolts and rockets, and the swarm's acid globs. */
export interface Shot extends Place {
    vx: number;
    vy: number;
}

/**
 * The super weapon the hero holds: `left` is seconds for the beam and rockets for the rockets,
 * `cooldown` the time to the beam's next burn or the next rocket, and `firing` whether the beam
 * burns now, for drawing it.
 */
export interface Special {
    kind: SuperKind;
    left: number;
    cooldown: number;
    firing: boolean;
}

/**
 * The player's trooper. `shield` is the seconds the timed shield has left, `barrier` the hits the
 * barrier in front of it can still take (0 for none), `rapid` the stacks of rapid fire taken (0 to
 * `RAPID.most`), and `invulnerable` the seconds it blinks, untouchable, after a hit.
 */
export interface Hero extends Place {
    pips: number;
    tier: number;
    cooldown: number;
    invulnerable: number;
    shield: number;
    barrier: number;
    rapid: number;
    boost: number;
    flash: number;
    special: Special | null;
}

/** One of the swarm, of resilience `rank` (0 to `RANK.top`), which its colour shows. */
export interface Enemy extends Place {
    kind: EnemyKind;
    rank: number;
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
    rank: number;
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

/** The press of a boss fight: a wall from the left edge, moving back and forth out to `reach`. */
export interface Press {
    time: number;
    reach: number;
}

/** How big a husk or a mist is. */
export type Bulk = "small" | "large";

/** A husk: an obstacle drifting left that nothing breaks. */
export interface Husk extends Place {
    size: Bulk;
}

/** A mist: a bank of fog drifting left, hiding the swarm in it. */
export interface Mist extends Place {
    size: Bulk;
}

/** A power-up drifting left. */
export interface Pickup extends Place {
    kind: PickupKind;
}

/** What a burst of pixels is the end of, which picks its colours. */
export type BurstKind = "swarm" | "acid" | "hero" | "barrier" | "boss" | "blast" | "spark";

/** A burst of pixels where something died or was hit. */
export interface Burst extends Place {
    kind: BurstKind;
    age: number;
    life: number;
}

/**
 * A sound the rules ask for, named for what happened: the hero's weapons (`fire`, `rocket`,
 * `blast`), the swarm struck and killed (`hit`; `pop` for the small, `splat` for a spitter,
 * `crunch` for the big), what the swarm does (`spit`, `tell` as a stinger lines up, `hatch`), the
 * Brood Mother (`roar` as she comes, `thud` when struck, `windup` before a charge, `fall`), the
 * hero hurt (`hurt`; `clang` on the barrier, `shatter` as it breaks), power-ups (`drop` as one
 * appears, `pickup`, `power` for a super weapon), and the run (`sector`, `over`, `victory`,
 * `pause`, `resume`).
 */
export type Cue =
    | "fire"
    | "rocket"
    | "blast"
    | "hit"
    | "pop"
    | "splat"
    | "crunch"
    | "spit"
    | "tell"
    | "hatch"
    | "roar"
    | "thud"
    | "windup"
    | "fall"
    | "hurt"
    | "clang"
    | "shatter"
    | "drop"
    | "pickup"
    | "power"
    | "sector"
    | "over"
    | "victory"
    | "pause"
    | "resume";

/** What a step of the swarm or the boss sends out: acid globs, and more of the swarm. */
export interface Deeds {
    globs: Shot[];
    brood: Spawn[];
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
    rockets: Shot[];
    globs: Shot[];
    enemies: Enemy[];
    queue: Spawn[];
    boss: Boss | null;
    press: Press | null;
    husks: Husk[];
    mists: Mist[];
    pickups: Pickup[];
    bursts: Burst[];
    lastKill: Place | null;
    rng: Rng;
    /**
     * The sounds asked for since the game last took them (`takeCues`), in order. Only what is
     * heard: nothing in the rules reads them, and a saved run leaves them out.
     */
    cues: Cue[];
}
