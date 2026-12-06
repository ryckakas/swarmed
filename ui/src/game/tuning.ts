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

/** The band at the top holding the score, pips and best. Nothing plays under it. */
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
    barWidth: 120,
    barHeight: 3,
    barTop: 12,
} as const;

/** Where the screens put their words and pictures, and how big their titles are. */
export const LAYOUT = {
    titleY: 28,
    titleScale: 4,
    taglineY: 52,
    parade: { heroX: 96, heroY: 76, swarmX: 180, swarmY: 80, swarmGap: 18 },
    startY: 106,
    keysY: 124,
    lineGap: 9,
    bestY: 164,
    headingY: 62,
    headingScale: 3,
    subheadingY: 92,
    victoryScale: 2,
    flameX: 2,
    flameY: 11,
    flameWidth: 3,
    flameLength: 2,
    shieldPad: 3,
    stripPad: 4,
    burstSize: 2,
} as const;

/** How fast things flicker: the hero's blink when struck, the jet flame, the skitters' legs. */
export const ANIMATION = { blink: 10, flicker: 20, legs: 8 } as const;

/** The hero: size, speed, health pips and how long a hit leaves it untouchable. */
export const HERO = {
    width: 16,
    height: 16,
    speed: 100,
    startX: 24,
    zone: 0.6,
    pips: 5,
    invulnerable: 1.2,
    muzzleX: 15,
    muzzleY: 7,
    flash: 0.06,
} as const;

/** The hero's shots. */
export const BOLT = { width: 6, height: 2, damage: 1 } as const;

/** One shot of a weapon tier: its height off the muzzle and its angle. */
export interface Shot {
    readonly dy: number;
    readonly angle: number;
}

/** A weapon tier: the time between volleys, the shots' speed and the shots of one volley. */
export interface Tier {
    readonly cooldown: number;
    readonly speed: number;
    readonly shots: readonly Shot[];
}

/** Weapon tiers 1 to 4: single bolt, twin bolts, 3-way spread, 5-way faster spread. */
export const TIERS: readonly Tier[] = [
    { cooldown: 0.24, speed: 260, shots: [{ dy: 0, angle: 0 }] },
    {
        cooldown: 0.22,
        speed: 260,
        shots: [
            { dy: -3, angle: 0 },
            { dy: 3, angle: 0 },
        ],
    },
    {
        cooldown: 0.22,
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
];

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
    spitEvery: 2,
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
} as const;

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
    chargeFrom: 3,
    chargeSpeed: 170,
    chargeReach: 120,
    returnSpeed: 70,
    angerAt: [0.66, 0.33],
    anger: [1, 1.4, 1.8],
} as const;

/** Power-ups: drop chance, drift, and what each gives. */
export const PICKUP = {
    width: 8,
    height: 8,
    speed: 30,
    dropChance: 0.06,
    heal: 2,
    shield: 6,
    maxedPoints: 250,
    healWeight: 0.4,
    weaponWeight: 0.4,
} as const;

/** Waves: size by `base + perWave·wave + perLevel·(level−1)`, released in timed groups. */
export const WAVE = {
    perLevel: 4,
    base: 6,
    perWaveSize: 3,
    perLevelSize: 4,
    groupSize: 5,
    groupGap: 1.6,
    firstGap: 1,
    spacing: 14,
    vDepth: 10,
    vSpread: 12,
    sinePhase: 0.8,
    enterX: 8,
    margin: 8,
} as const;

/** The kind mix by level and wave: shares of a wave's size. */
export const MIX = {
    spitterBase: 0.12,
    spitterPerLevel: 0.04,
    spitterPerWave: 0.03,
    spitterMax: 0.4,
    carapaceFrom: 2,
    carapacePerLevel: 0.08,
    carapacePerWave: 0.02,
    carapaceMax: 0.3,
} as const;

/** Between levels: the banner's time, the pips it gives and the level whose boss wins. */
export const LEVEL = { banner: 2.2, heal: 2, victoryAfter: 3 } as const;

/** A kill's burst of pixels. */
export const BURST = { life: 0.35, bossLife: 0.8, pieces: 8, reach: 10, bossReach: 30 } as const;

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
