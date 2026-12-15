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
 * A gun the hero may hold, all of them sharing its one tier and its rapid fire: the blaster every
 * run starts with, and the guns found on the way, the disk launcher only from a beaten Brood
 * Mother.
 */
export type WeaponKind =
    | "blaster"
    | "slugGun"
    | "pulseLaser"
    | "flakCannon"
    | "rippleGun"
    | "arcCaster"
    | "diskLauncher";

/** A gun found on the way, which drops as a power-up: every one but the blaster. */
export type GunKind = Exclude<WeaponKind, "blaster">;

/**
 * A mode of a gun that has more than one, which F switches between: the disk launcher's, whose
 * disk bounces on from what it strikes or pierces through everything in its line.
 */
export type GunMode = "bounce" | "pierce";

/**
 * What a power-up gives: the plain ones, a super weapon, or a gun. Heal and shield are kept, not
 * used, as a medkit and a spare shield for the player to use when they choose; a super weapon is
 * kept too, until fired with secondary fire. The barrier lasts until broken; rapid fire, the attack
 * speed, stacks and is not timed, lasting until hits take it; a gun is never lost.
 */
export type PickupKind =
    | "heal"
    | "weapon"
    | "shield"
    | "barrier"
    | "speed"
    | "rapid"
    | SuperKind
    | GunKind;

/** What the boss is doing: a charge is wound up first, so the hero sees it coming. */
export type BossMode = "enter" | "idle" | "windup" | "charge" | "back";

/** A thing on screen, by its top left corner. */
export interface Place {
    x: number;
    y: number;
}

/** A shot: the hero's bolts, disks and rockets, and the swarm's acid globs. */
export interface Shot extends Place {
    vx: number;
    vy: number;
}

/**
 * What a bolt of the hero's guns is: the blaster's bolt, the slug gun's slug, the flak cannon's
 * shell and the shards it bursts into, and the ripple gun's ripple.
 */
export type BoltKind = "bolt" | "slug" | "shell" | "shard" | "ripple";

/**
 * A shot of the hero's guns in flight. `damage` is what it has left to deal (a slug spends it on
 * what it kills), `range` the pixels it may fly on before it fades or, a shell, bursts, and `phase`
 * a ripple's place in its weave, in radians (0 for the rest).
 */
export interface Bolt extends Shot {
    kind: BoltKind;
    damage: number;
    range: number;
    phase: number;
}

/**
 * One of the swarm, or the boss, a pierce disk touches, by its id (`Target` in `combat.ts`), and
 * `wait`, the seconds until the disk strikes it again while it still touches.
 */
export interface Contact {
    id: number;
    wait: number;
}

/**
 * A bounce disk in flight. `hits` is the strikes it has left (one more than its tier's bounces
 * when launched), `struck` the ids of all it has struck, never struck again, and `target` the id
 * of the one it steers for, or null while it flies straight on.
 */
export interface BounceDisk extends Shot {
    mode: "bounce";
    hits: number;
    struck: number[];
    target: number | null;
}

/** A pierce disk in flight, and what it is touching (`contacts`), each struck again in time. */
export interface PierceDisk extends Shot {
    mode: "pierce";
    contacts: Contact[];
}

/** A disk of the disk launcher in flight, of the mode it was launched in (`disks.ts`). */
export type Disk = BounceDisk | PierceDisk;

/** What a gun that strikes at once leaves to be seen: a pulse laser's line, an arc's lightning. */
export type TraceKind = "pulse" | "arc";

/**
 * The line a pulse or an arc struck along, through `points`, shown until its `age` reaches its
 * `life`. Only drawn: nothing in the rules reads it back.
 */
export interface Trace {
    kind: TraceKind;
    points: Place[];
    age: number;
    life: number;
}

/**
 * The super weapon the hero keeps: `left` is seconds for the beam and rockets for the rockets, and
 * drains only while it is fired; `cooldown` is the time to the beam's next burn or the next rocket,
 * and `firing` whether secondary fire is held on the beam, so it burns now, for drawing it.
 */
export interface Special {
    kind: SuperKind;
    left: number;
    cooldown: number;
    firing: boolean;
}

/**
 * The player's trooper. `weapon` is the gun it holds, `arsenal` every gun it has, in the order Q
 * and E go through them, `modes` the mode chosen for each gun with modes (one never chosen is in
 * its first), and `named` the seconds the HUD still names the gun or mode just taken up. `tier` and
 * `rapid` are every gun's: the tier (1 to 4) each reads through its own tiers, and the stacks of
 * rapid fire taken (0 to `RAPID.most`). `shield` is the seconds the raised shield has left,
 * `barrier` the hits the barrier in front of it can still take (0 for none), and `invulnerable` the
 * seconds it blinks, untouchable, after a hit. `medkits` and `spareShields` are what it keeps to
 * use when the player chooses (0 to `STOCK.medkits` and `STOCK.shields`), named apart from
 * `shield`, the seconds of the one raised, so the two are never mixed up; `special` is the super
 * weapon kept.
 */
export interface Hero extends Place {
    pips: number;
    weapon: WeaponKind;
    arsenal: WeaponKind[];
    modes: Partial<Record<WeaponKind, GunMode>>;
    named: number;
    tier: number;
    cooldown: number;
    invulnerable: number;
    shield: number;
    barrier: number;
    rapid: number;
    boost: number;
    flash: number;
    special: Special | null;
    medkits: number;
    spareShields: number;
}

/**
 * One of the swarm, of resilience `rank` (0 to `RANK.top`), which its colour shows. `id` is its own
 * number in the run, from 1 and never given twice (`enlist` in `combat.ts`), so a gun tells it from
 * the rest by it, from one step to the next and in a saved run.
 */
export interface Enemy extends Place {
    id: number;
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
 * A sound the rules ask for, named for what happened: the hero's guns firing (`fire` for the
 * blaster, `slug`, `pulse`, `lob` for a flak shell, `ripple`, `zap` for an arc, `disk` for the
 * disk launcher), a flak shell bursting (`flak`), a bounce disk bouncing on (`ricochet`), switching
 * guns or a gun's mode (`switch`), the super weapons (`rocket`, `blast`), the swarm
 * struck and killed (`hit`; `pop` for the small, `splat` for a spitter, `crunch` for the big), what
 * the swarm does (`spit`, `tell` as a stinger lines up, `hatch`), the Brood Mother (`roar` as she
 * comes, `thud` when struck, `windup` before a charge, `fall`), the hero hurt (`hurt`; `clang` on
 * the barrier, `shatter` as it breaks), power-ups (`drop` as one appears, `pickup` as one is taken
 * or a medkit used, `power` for a super weapon or a gun taken, or a spare shield raised), and the
 * run (`sector`, `over`, `victory`, `pause`, `resume`).
 */
export type Cue =
    | "fire"
    | "slug"
    | "pulse"
    | "lob"
    | "flak"
    | "ripple"
    | "zap"
    | "disk"
    | "ricochet"
    | "switch"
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
    /**
     * Whether R asked to start a new run and the player is being asked whether they are sure: a
     * flag over a paused banner or play, or the victory screen. A saved run leaves it out, so a
     * run comes back paused with no question open.
     */
    restartAsked: boolean;
    time: number;
    level: number;
    wave: number;
    waveTime: number;
    banner: number;
    score: number;
    best: number;
    hero: Hero;
    bolts: Bolt[];
    disks: Disk[];
    rockets: Shot[];
    globs: Shot[];
    enemies: Enemy[];
    /**
     * How many of the swarm have entered this run, so the id of the last to enter: the next is
     * given one more (`enlist` in `combat.ts`). A new run starts it at 0.
     */
    enlisted: number;
    queue: Spawn[];
    boss: Boss | null;
    press: Press | null;
    husks: Husk[];
    mists: Mist[];
    pickups: Pickup[];
    bursts: Burst[];
    traces: Trace[];
    lastKill: Place | null;
    rng: Rng;
    /**
     * The sounds asked for since the game last took them (`takeCues`), in order. Only what is
     * heard: nothing in the rules reads them, and a saved run leaves them out.
     */
    cues: Cue[];
}
