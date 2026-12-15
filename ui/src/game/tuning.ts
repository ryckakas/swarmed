/**
 * Every number of the game, in one place, so balancing it is editing this file alone.
 *
 * Sizes and places are in logical pixels of the 320×180 screen, times in seconds, speeds in
 * pixels a second and angles in radians. Chances are between 0 and 1.
 */

/** The game's logical screen: the canvas's backing store, scaled up by CSS. */
export const SCREEN = { width: 320, height: 180 } as const;

/** The mascot strip's logical size. */
export const MASCOT = { width: 160, height: 24 } as const;

/** The fixed-step frame loop: 60 updates a second, and the most steps one frame runs. */
export const LOOP = { step: 1 / 60, maxSteps: 8 } as const;

/**
 * How often a running game is saved (`run.ts`), in seconds of play: quitting in the middle of play
 * loses at most this much. It is saved whenever it stops running, too.
 */
export const RUN = { saveEvery: 2 } as const;

/**
 * The band at the top holding the score, pips and best, and what is on now. Nothing plays under
 * it. The raised shield, a speed boost, the barrier and rapid fire show as their power-up's picture
 * with their bar, or rapid fire's count, `iconGap` after it. The barrier's, after the weapon's
 * tier, is a segment for each hit it can take, `barrierBar` wide and `barrierGap` apart; rapid
 * fire's, after the speed boost's, is its stacks written as X1 to X5. The shield's and the speed
 * boost's bars are `timerBar` long, short enough to leave rapid fire its room before the best.
 * Words beside a picture are written `top - iconY` under its top, and a bar `timerY - iconY` under
 * it, in this band and in the stock row (`STOCK_ROW`) alike.
 */
export const HUD = {
    height: 10,
    top: 2,
    side: 2,
    digits: 6,
    pipsX: 54,
    pipGap: 6,
    tierX: 88,
    tierBar: 2,
    tierGap: 1,
    tierLow: 3,
    barrierX: 101,
    barrierBar: 3,
    barrierGap: 1,
    barWidth: 120,
    barHeight: 3,
    barTop: 12,
    shieldX: 200,
    boostX: 226,
    rapidX: 252,
    timerBar: 12,
    timerY: 4,
    iconY: 1,
    iconGap: 2,
} as const;

/**
 * The stock row at the bottom left: what the hero keeps to use when the player chooses, drawn over
 * play. Each slot has its own x and is drawn only while something is in it: the medkits and the
 * spare shields as their power-up's picture beside their count, X1 to X3, and the super weapon
 * kept as its picture beside a bar of what is left of it. Its pictures stand at `iconY`.
 */
export const STOCK_ROW = { medkitsX: 2, shieldsX: 22, superX: 42, iconY: 170 } as const;

/** Where the screens put their words and pictures, and how big their titles are. */
export const LAYOUT = {
    titleY: 28,
    titleScale: 4,
    taglineY: 52,
    parade: { heroX: 96, heroY: 76, swarmX: 180, swarmY: 80, swarmGap: 18 },
    startY: 98,
    keysY: 108,
    lineGap: 9,
    bestY: 166,
    headingY: 62,
    headingScale: 3,
    subheadingY: 92,
    pausedKeysY: 106,
    answerY: 110,
    victoryScale: 2,
    flameX: 2,
    flameY: 11,
    flameWidth: 3,
    flameLength: 2,
    shieldPad: 3,
    stripPad: 4,
    burstSize: 2,
    tellDash: 3,
    tellGap: 3,
    arcStep: 8,
    arcJitter: 3,
} as const;

/**
 * How fast things flicker: the hero's blink when struck, the jet flame, the skitters' legs, and a
 * disk's two frames as it spins.
 */
export const ANIMATION = { blink: 10, flicker: 20, legs: 8, spin: 12 } as const;

/**
 * The hero: size, speed (times `boost` under a speed power-up), health pips and how long a hit
 * leaves it untouchable. It flies across the whole screen, but for what the press takes.
 */
export const HERO = {
    width: 16,
    height: 16,
    speed: 100,
    boost: 1.6,
    trail: 6,
    startX: 24,
    pips: 5,
    invulnerable: 1.2,
    muzzleX: 15,
    muzzleY: 7,
    flash: 0.06,
} as const;

/** The blaster's shots: its bolts. */
export const BOLT = { width: 6, height: 2, damage: 1 } as const;

/**
 * How far a shot that flies until it leaves the screen may fly: further than any way across it,
 * and finite, so a saved run holds it.
 */
export const FAR = SCREEN.width * 2;

/** One shot of a volley: its height off the muzzle and its angle. */
export interface Shot {
    readonly dy: number;
    readonly angle: number;
}

/** A volley's tier: the time between volleys, the shots' speed and the shots of one volley. */
export interface Tier {
    readonly cooldown: number;
    readonly speed: number;
    readonly shots: readonly Shot[];
}

/** The pulse laser's tier: the time between pulses and each line's height off the muzzle. */
export interface PulseTier {
    readonly cooldown: number;
    readonly lines: readonly number[];
}

/** The ripple gun's tier: the time between volleys and where in its weave each ripple starts. */
export interface RippleTier {
    readonly cooldown: number;
    readonly phases: readonly number[];
}

/** The arc caster's tier: the time between arcs and how often an arc leaps on. */
export interface ArcTier {
    readonly cooldown: number;
    readonly leaps: number;
}

/** The disk launcher's tier: the time between disks and how often a bounce disk bounces on. */
export interface DiskTier {
    readonly cooldown: number;
    readonly bounces: number;
}

/** A gun's four tiers, 1 to 4. Every gun reads the hero's one tier through its own. */
export type Tiers<T> = readonly [T, T, T, T];

/** The blaster, the gun every run starts with: single bolt, twin bolts, 3-way, 5-way faster. */
export const BLASTER = {
    tiers: [
        { cooldown: 0.2, speed: 260, shots: [{ dy: 0, angle: 0 }] },
        {
            cooldown: 0.2,
            speed: 260,
            shots: [
                { dy: -3, angle: 0 },
                { dy: 3, angle: 0 },
            ],
        },
        {
            cooldown: 0.2,
            speed: 260,
            shots: [
                { dy: 0, angle: -0.2 },
                { dy: 0, angle: 0 },
                { dy: 0, angle: 0.2 },
            ],
        },
        {
            cooldown: 0.15,
            speed: 300,
            shots: [
                { dy: 0, angle: -0.32 },
                { dy: 0, angle: -0.16 },
                { dy: 0, angle: 0 },
                { dy: 0, angle: 0.16 },
                { dy: 0, angle: 0.32 },
            ],
        },
    ],
} as const;

/**
 * The slug gun: slow, heavy slugs of `damage`. A slug that kills flies on with the damage the kill
 * left; it stops at anything it does not kill, the boss and a husk. Single, twin, then a 3-way
 * spread, quicker at the top tier.
 */
export const SLUG_GUN = {
    width: 6,
    height: 4,
    damage: 8,
    tiers: [
        { cooldown: 0.8, speed: 170, shots: [{ dy: 0, angle: 0 }] },
        {
            cooldown: 0.8,
            speed: 180,
            shots: [
                { dy: -3, angle: 0 },
                { dy: 3, angle: 0 },
            ],
        },
        {
            cooldown: 0.7,
            speed: 190,
            shots: [
                { dy: 0, angle: -0.08 },
                { dy: 0, angle: 0 },
                { dy: 0, angle: 0.08 },
            ],
        },
        {
            cooldown: 0.6,
            speed: 200,
            shots: [
                { dy: 0, angle: -0.1 },
                { dy: 0, angle: 0 },
                { dy: 0, angle: 0.1 },
            ],
        },
    ],
} as const;

/**
 * The pulse laser: each pulse is lines drawn at once from the muzzle to the right edge, or to the
 * first husk in their way, `height` tall as the beam's box is, striking everything in each for
 * `damage`. It leaves acid alone. What it struck along shows for `life`.
 */
export const PULSE_LASER = {
    height: 2,
    damage: 1,
    life: 0.1,
    tiers: [
        { cooldown: 0.25, lines: [0] },
        { cooldown: 0.25, lines: [-3, 3] },
        { cooldown: 0.25, lines: [-5, 0, 5] },
        { cooldown: 0.2, lines: [-5, 0, 5] },
    ],
} as const;

/**
 * The flak cannon: a shell that bursts once it has flown its `fuse`, or on touching the swarm, the
 * boss or a husk, into `count` shards flying out all round, each fading after its `range`. The
 * shards strike whatever they reach, the one the shell burst on too, so a direct hit on one of the
 * tough lands the shell and most of the shards. It is a short-range gun of high damage, by the
 * user's choice: a shell reaches about `fuse` and a shard's `range` from the muzzle, under half the
 * screen, so its damage is paid for by the risk of closing in on the swarm.
 */
export const FLAK_CANNON = {
    shell: { width: 4, height: 4, damage: 2, fuse: 80 },
    shard: { width: 2, height: 2, damage: 2, speed: 200, range: 40, count: 8 },
    tiers: [
        { cooldown: 0.6, speed: 200, shots: [{ dy: 0, angle: 0 }] },
        {
            cooldown: 0.6,
            speed: 200,
            shots: [
                { dy: -4, angle: 0 },
                { dy: 4, angle: 0 },
            ],
        },
        {
            cooldown: 0.55,
            speed: 200,
            shots: [
                { dy: 0, angle: -0.15 },
                { dy: 0, angle: 0 },
                { dy: 0, angle: 0.15 },
            ],
        },
        {
            cooldown: 0.45,
            speed: 200,
            shots: [
                { dy: 0, angle: -0.15 },
                { dy: 0, angle: 0 },
                { dy: 0, angle: 0.15 },
            ],
        },
    ],
} as const;

/**
 * The ripple gun: ripples flying straight on at `speed`, each weaving `amplitude` either side of
 * the muzzle's line, `weave` radians a second, from its own place in the weave (`phases`).
 */
export const RIPPLE_GUN = {
    width: 4,
    height: 3,
    damage: 1,
    speed: 240,
    amplitude: 12,
    weave: 14,
    tiers: [
        { cooldown: 0.2, phases: [0] },
        { cooldown: 0.2, phases: [0, Math.PI] },
        { cooldown: 0.2, phases: [0, (2 * Math.PI) / 3, (4 * Math.PI) / 3] },
        { cooldown: 0.15, phases: [0, Math.PI / 2, Math.PI, (3 * Math.PI) / 2] },
    ],
} as const;

/**
 * The arc caster: lightning that strikes the nearest of the swarm or the boss ahead of the muzzle
 * within `reach`, then leaps on as often as its tier gives, each time to the nearest not yet struck
 * within `leap` of the last, striking each for `damage`. It fires only with something in its reach.
 * What it struck along shows for `life`.
 */
export const ARC_CASTER = {
    reach: 146,
    leap: 40,
    damage: 1,
    life: 0.1,
    tiers: [
        { cooldown: 0.3, leaps: 2 },
        { cooldown: 0.3, leaps: 3 },
        { cooldown: 0.3, leaps: 4 },
        { cooldown: 0.25, leaps: 6 },
    ],
} as const;

/**
 * The disk launcher, the one gun only a beaten Brood Mother drops: at `drop`, while the hero does
 * not hold it and none drifts on screen, and never from a kill or a cleared wave. It fires one disk
 * of `width`×`height` from the muzzle, in one of two modes, F switching between them.
 *
 * - `bounce`: a disk flying at `speed` strikes the first it touches for `damage`, then bounces on
 *   to the nearest it has not struck within `reach` of the one struck, and again, its tier's
 *   `bounces` times in all. With none in reach it flies on, keeping its bounces, and strikes the
 *   next new one it touches.
 * - `pierce`: a slower disk flies straight through everything in its line, striking each it
 *   touches for `damage`, more than a bounce's, at once and again every `tick` while it still
 *   touches, so what it stays in longest takes the most. At this `speed` and `tick` only the
 *   Brood Mother is struck more than once: the swarm comes on toward the disk, so even a carapace
 *   or a hatcher holds it under a tick (`disks.ts`). A slower disk or a shorter tick would strike
 *   them twice.
 *
 * Every strike of either is at full damage, never less.
 */
export const DISK_LAUNCHER = {
    width: 6,
    height: 6,
    drop: 0.5,
    bounce: { damage: 5, speed: 280, reach: 110 },
    pierce: { damage: 7, speed: 140, tick: 0.15 },
    tiers: [
        { cooldown: 0.9, bounces: 5 },
        { cooldown: 0.9, bounces: 7 },
        { cooldown: 0.8, bounces: 9 },
        { cooldown: 0.7, bounces: 11 },
    ],
} as const;

/**
 * The guns besides the blaster, which drop as power-ups: from level `from`, while a gun is left
 * that is neither held nor drifting on screen, a drop is a gun at `share`, about one a level; the
 * disk launcher is not one of them (`DISK_LAUNCHER.drop`). A gun taken up, or switched to, or a
 * gun's mode switched to, is named in the HUD for `nameTime` seconds.
 */
export const ARMS = { from: 2, share: 1 / 6, nameTime: 1.5 } as const;

/*
 * Every kind of the swarm has a `group`, the most of it that enter together, and a `drop`, what a
 * kill of it multiplies the level's drop chance by: the many drop seldom, the tough more often.
 */

/**
 * Mite: the swarm's least, tiny, buzzing in clouds and homing a little; gone on what it touches.
 */
export const MITE = {
    width: 6,
    height: 5,
    hp: 1,
    points: 5,
    speed: 62,
    homing: 8,
    sineAmplitude: 5,
    sineSpeed: 7,
    group: 12,
    drop: 0.3,
} as const;

/** Skitter: small, fast, homes a little on the hero's height. */
export const SKITTER = {
    width: 8,
    height: 8,
    hp: 1,
    points: 10,
    speed: 70,
    homing: 28,
    sineAmplitude: 14,
    sineSpeed: 3,
    group: 6,
    drop: 0.6,
} as const;

/** Spitter: flies in to a spot at the right, hovers on a sine path and spits acid. */
export const SPITTER = {
    width: 12,
    height: 10,
    hp: 2,
    points: 25,
    speed: 45,
    hoverMin: 0.62,
    hoverMax: 0.86,
    sineAmplitude: 22,
    sineSpeed: 1.6,
    spitEvery: 2.4,
    group: 4,
    drop: 1.5,
} as const;

/** Carapace: slow and armoured, from level 2. */
export const CARAPACE = {
    width: 16,
    height: 14,
    hp: 6,
    points: 60,
    speed: 20,
    sineAmplitude: 8,
    sineSpeed: 1,
    group: 3,
    drop: 2.5,
} as const;

/**
 * Stinger, from level 3: flies in to a spot at the right, lines up on the hero's height for `aim`
 * seconds (and up to `aimJitter` more), holds still for the last `tell` of it, then darts across
 * the whole screen; gone on what it touches.
 */
export const STINGER = {
    width: 12,
    height: 8,
    hp: 3,
    points: 40,
    speed: 60,
    hoverMin: 0.7,
    hoverMax: 0.92,
    aim: 1.4,
    aimJitter: 0.6,
    tell: 0.45,
    track: 40,
    dashSpeed: 230,
    group: 3,
    drop: 1.5,
} as const;

/**
 * Hatcher, from level 4: an egg sac drifting slowly across, hatching `hatch` mites every
 * `hatchEvery` seconds once on screen and bursting into `burst` more when killed.
 */
export const HATCHER = {
    width: 14,
    height: 14,
    hp: 8,
    points: 80,
    speed: 14,
    sineAmplitude: 10,
    sineSpeed: 0.8,
    hatchEvery: 3.2,
    hatch: 2,
    burst: 4,
    spread: 6,
    group: 2,
    drop: 2.5,
} as const;

/**
 * Husks, from level 3: the empty shells of old hives, drifting slowly across. Nothing breaks them:
 * they stop bolts, rockets, the beam and acid alike, and touching one costs a pip. A wave of level
 * `from` brings one, and one more every other wave and every level on, up to `most`, the first
 * `lead` past the right edge and each next `gap` further, so they come in one by one.
 */
export const HUSK = {
    from: 3,
    most: 4,
    speed: 16,
    lead: 40,
    gap: 90,
    largeShare: 0.4,
    margin: 4,
    small: { width: 12, height: 10 },
    large: { width: 20, height: 16 },
} as const;

/**
 * Resilience: a unit of rank `r` has its kind's health and `hpGrowth` of it more per rank, rounded.
 * A level's units are of rank `level − 1`, up to `top`, and from a level's second wave a share of
 * each wave, `promotePerWave` more each wave, comes one rank up. The rank is the unit's colour
 * (`sprites.ts`), the boss's too.
 */
export const RANK = { top: 4, hpGrowth: 0.5, promotePerWave: 0.12 } as const;

/** The acid globs the swarm spits. */
export const GLOB = { width: 4, height: 4, speed: 80 } as const;

/** How long a struck enemy shows white. */
export const FLASH = 0.08;

/** The Brood Mother, the boss that ends each level. */
export const BOSS = {
    width: 48,
    height: 40,
    hpPerLevel: 120,
    pointsPerLevel: 1000,
    enterSpeed: 30,
    restX: 260,
    bobAmplitude: 40,
    bobSpeed: 0.9,
    attackEvery: 1.8,
    fans: [5, 7, 9],
    fanSpread: 1.2,
    brood: 3,
    broodSpacing: 12,
    chargeFrom: 2,
    windup: 0.6,
    windupReach: 10,
    aimSpeed: 110,
    chargeSpeed: 150,
    chargePerLevel: 0.15,
    chargeMost: 1.9,
    chargeTo: 0,
    returnSpeed: 90,
    angerAt: [0.66, 0.33],
    anger: [1, 1.4, 1.8],
} as const;

/**
 * Power-ups: drop chances, drift, what each gives and how often each drops.
 *
 * A kill drops one at `dropChance` times its kind's `drop` on level 1, `dropFalloff` of that each
 * level on, never under `dropLeast`: generous on the first levels and scarcer after. A cleared wave
 * drops one for sure on level 1, `clearFalloff` less likely each level on, never under
 * `clearLeast`. `weights` share out what drops, and add up to 1, so each is its kind's share: rapid
 * fire the most, a quarter of all, then heal and weapon, and the barrier, speed and the super
 * weapons the least. Rapid fire's quarter comes on top of the rest: the chances are a third higher
 * than the other kinds alone need, so each of them drops about as often as it would without rapid
 * fire, and from level 4 on more often, where the swarm is hardest. Guns are not weighted: from
 * level 2 a share of drops are guns, before the weights are read (`ARMS`).
 *
 * Heal and shield are not used as they are taken but kept (`STOCK`): a medkit used heals `heal`
 * pips, and a spare shield raised blocks every hit for `shield` seconds. A speed boost lasts
 * `boost` seconds. Weapon at the top tier, Barrier while it is whole, Rapid fire at the most, and
 * a heal or a shield with three kept score `maxedPoints` instead of giving anything; a super
 * weapon or a speed boost taken again only fills it.
 */
export const PICKUP = {
    width: 8,
    height: 8,
    speed: 30,
    dropChance: 0.08,
    dropFalloff: 0.57,
    dropLeast: 0.011,
    clearFalloff: 0.1,
    clearLeast: 0.47,
    heal: 2,
    shield: 6,
    boost: 8,
    maxedPoints: 250,
    weights: {
        heal: 0.225,
        weapon: 0.21,
        shield: 0.075,
        barrier: 0.06,
        speed: 0.06,
        rapid: 0.25,
        beam: 0.06,
        rockets: 0.06,
    },
} as const;

/**
 * What the hero keeps to use when the player chooses: up to `medkits` medkits and `shields` spare
 * shields. Kept from level to level, as the super weapon is; a new run starts with none.
 */
export const STOCK = { medkits: 3, shields: 3 } as const;

/**
 * Rapid fire, the attack speed, a power-up that stacks: each stack fires the volley `perStack`
 * more often, up to `most` stacks, so at the most it comes twice as often. It quickens every gun
 * alike. It is not timed and is kept from level to level; a hit that costs a pip takes a stack
 * before it takes a weapon tier (`hurt` in `combat.ts`). One taken at the most scores instead. It
 * paces the guns alone: the super weapons keep their own pace.
 */
export const RAPID = { most: 5, perStack: 0.2 } as const;

/**
 * The barrier, a power-up that lasts until broken: a plate in front of the hero that takes `hits`
 * hits in its place. A hit costs it one and nothing else, and leaves the hero blinking as any hit
 * does. It is drawn as a segment for each hit left, `segment` tall and `segmentGap` apart, `depth`
 * wide and `gap` past the hero's right edge, the ends set back by `curve` so it bows out, clear of
 * the shield's box (`LAYOUT.shieldPad`).
 */
export const BARRIER = { hits: 3, gap: 5, depth: 2, segment: 4, segmentGap: 1, curve: 1 } as const;

/**
 * The beam, a super weapon of `time` seconds, kept until fired: while secondary fire is held it
 * takes the gun's place and burns everything in its line to the right edge, `damage` every `tick`,
 * acid globs too. Its seconds drain only while it burns.
 */
export const BEAM = { time: 7, tick: 0.05, damage: 1, height: 3 } as const;

/**
 * The rockets, a super weapon of `count` shots, kept until fired: while secondary fire is held one
 * leaves every `cooldown`, beside the gun's shots while fire is held too, when there is something
 * to hit, homes on the nearest of the swarm and bursts on what it touches, hurting all within
 * `blast`.
 */
export const ROCKET = {
    count: 14,
    cooldown: 0.35,
    width: 6,
    height: 3,
    speed: 150,
    turn: 5,
    damage: 3,
    bossDamage: 8,
    blast: 18,
} as const;

/**
 * Mists, from level 4: banks of fog drifting across, which hide the swarm. Nothing in them is
 * harmed and nothing stops in them: the hero, the swarm and every shot pass through. But the swarm
 * is drawn under them, so what waits inside cannot be seen; husks, power-ups, the hero, shots,
 * bursts and the marks of a dart about to come show over them. They come as husks do: one a wave
 * at level `from`, one more every other wave and every level on, up to `most`, one behind another.
 */
export const MIST = {
    from: 4,
    most: 3,
    speed: 20,
    lead: 60,
    gap: 130,
    largeShare: 0.5,
    margin: 0,
    small: { width: 56, height: 36 },
    large: { width: 84, height: 52 },
} as const;

/**
 * The press, in boss fights from level `from`: a wall that comes in from the back (the left edge)
 * and keeps moving back and forth, every `period` seconds, out to `reach` of the screen's width
 * and `perLevel` more each level on, up to `most`. It pushes the hero before it, and the Brood
 * Mother's charge stops at it, so there is less room to dodge. `face` and `stripe` are its look.
 */
export const PRESS = {
    from: 3,
    reach: 0.3,
    perLevel: 0.05,
    most: 0.45,
    period: 6,
    face: 3,
    stripe: 4,
} as const;

/**
 * Waves: size by `base + perWaveSize·wave + perLevelSize·(level−1)`, released in timed groups.
 * The first levels ease in: a wave is `ease` smaller for each level it comes before `easeUntil`,
 * and from that level on the formula alone holds.
 */
export const WAVE = {
    perLevel: 4,
    base: 12,
    perWaveSize: 5,
    perLevelSize: 6,
    ease: 2,
    easeUntil: 3,
    groupGap: 1.1,
    firstGap: 1,
    spacing: 14,
    vDepth: 10,
    vSpread: 12,
    sinePhase: 0.8,
    cloudDepth: 36,
    cloudHeight: 44,
    enterX: 8,
    margin: 8,
} as const;

/**
 * A tough kind's share of a wave: from level `from`, growing by level and by wave, up to `most`.
 */
export interface Share {
    readonly from: number;
    readonly base: number;
    readonly perLevel: number;
    readonly perWave: number;
    readonly most: number;
}

/**
 * The kind mix by level and wave. The tough kinds take their shares of a wave's size; the many,
 * mites and skitters, take the rest, `mites` of it mites. Quantity over quality: the tough kinds
 * together never take more than two in five. Spitters, whose acid is what hurts most, start few
 * and grow fast level on level: none in level 1's first wave, and from level 3 as many as ever.
 */
export const MIX = {
    mites: 0.45,
    spitter: { from: 1, base: 0.04, perLevel: 0.04, perWave: 0.02, most: 0.14 },
    carapace: { from: 2, base: 0.05, perLevel: 0.02, perWave: 0.01, most: 0.1 },
    stinger: { from: 3, base: 0.05, perLevel: 0.02, perWave: 0.01, most: 0.08 },
    hatcher: { from: 4, base: 0.03, perLevel: 0.01, perWave: 0.01, most: 0.06 },
} as const satisfies { mites: number } & Record<string, number | Share>;

/**
 * Between levels: the banner's time and the level whose boss wins. Each level starts with full
 * pips.
 */
export const LEVEL = { banner: 2.2, victoryAfter: 3 } as const;

/**
 * A kill's burst of pixels, a boss's, a rocket's, a shot's spark on a husk and a hit on the
 * barrier.
 */
export const BURST = {
    life: 0.35,
    barrierLife: 0.3,
    bossLife: 0.8,
    blastLife: 0.45,
    sparkLife: 0.15,
    pieces: 8,
    reach: 10,
    bossReach: 30,
    blastReach: ROCKET.blast,
    sparkReach: 3,
    barrierReach: 7,
} as const;

/**
 * The game's sound as it is played (`audio.ts`): how loud, as a share of full scale; the most
 * sounds at once, past which a new one is let go; how long the beam's hum takes to fade in and out;
 * and how many seconds of silence before the sound rests, costing nothing until the next.
 */
export const SOUND = { volume: 0.5, voices: 16, fade: 0.03, rest: 4 } as const;

/** The scrolling stars behind the play. */
export const STARS = { count: 48, slowest: 6, fastest: 30, seed: 635, bright: 0.25 } as const;

/** The mascot intro: its length and timeline. */
export const INTRO = {
    length: 2.4,
    /** The trooper stands in the middle of the strip, so the mascot is centred where shown. */
    heroX: (MASCOT.width - HERO.width) / 2,
    heroY: 4,
    enterX: 164,
    skitterY: 7,
    skitterSpeed: 60,
    boltSpeed: 180,
    spawns: [0, 0.35, 0.7],
    fireDelay: 0.5,
    muzzleFlash: 0.08,
    burst: 0.3,
} as const;
