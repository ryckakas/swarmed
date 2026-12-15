/**
 * Draws a world and its screens into a 2D context at the game's logical size.
 *
 * Drawing only reads the world: everything that moves is moved by `step`, so a paused world draws
 * the same picture every time and the stars stand still with it. The game has its own night sky
 * whatever the app's theme, as a game screen does; the mascot strip (`intro.ts`) is clear instead,
 * and sits on the app's own background.
 *
 * Each of the swarm is drawn in its resilience rank's colours (`sprites.ts`). Mists are drawn over
 * the swarm, hiding it, and under everything else: husks and power-ups show through them, as the
 * swarm passes behind a husk. A dart about to come (a stinger telling, the Brood Mother winding up
 * a charge) draws a dashed red line along its way, over any mist, so the hero sees where.
 *
 * The HUD's band at the top shows what is on now: the raised shield and a speed boost as their
 * power-up's picture beside a bar of what is left of them, the barrier as its picture beside a
 * segment for each hit it can still take, and rapid fire as its picture beside its stacks, X1 to
 * X5. The stock row at the bottom left shows what is kept for the player to use when they choose,
 * each slot only while something is in it: the medkits and the spare shields as their picture
 * beside their count, X1 to X3, and the super weapon as its picture beside a bar of what is left
 * of it. It is drawn over play and under the screens, so a pause or the end dims it with the rest.
 *
 * The raised shield is a box all round the hero; the barrier is a blue plate bowed out before its
 * nose, a segment for each hit left, losing its ends first and its middle last. Both blink with the
 * hero after a hit, and a hit on the barrier bursts blue from the plate where a hit on the hero
 * bursts red from the hero.
 *
 * Each gun has a colour of its own (`GUN_COLOURS`), and a gun with modes one for each mode, amber
 * for the disk launcher's bounce and sky blue for its pierce: the held gun is drawn, coloured and
 * named as its mode when it has one, as the gun itself when not (`lookOf`). The weapon tier's bars
 * in the HUD take the held gun's colour, and for a moment after a switch, a new gun or a new mode
 * (`hero.named`) the HUD's middle names it, BOUNCE DISK or PIERCE DISK for the disk launcher, in
 * place of the sector and wave or the boss's name. The trooper is drawn holding the gun it holds,
 * the disk launcher with its mode's disk loaded, each bolt as its kind, each disk in its mode's
 * colours, spinning on two frames by the world's time, a pulse's line as cyan with a white core
 * that thins as it fades, and an arc as violet lightning, jagged afresh as time goes on (from a
 * hash of the world's time, since drawing draws nothing from the generator).
 *
 * The paused screen lists every key, as the title does, from the one list of them (`keyLines`), so
 * a player who opens a saved run, or starts again after the end, still finds them: fire and
 * secondary fire share a line, as do the shield and the medkit, switching guns and a gun's mode,
 * and pausing and restarting. The last line says whether the sound is on, and that M turns it off
 * and on.
 *
 * While R asks whether to restart (`restartAsked`), its question takes the place of the paused or
 * victory screen: are you sure, as the run so far will be lost, and the keys that answer it.
 */

import { barrierFront } from "./combat";
import { rankOf, sizeOf, telling } from "./enemies";
import { type Align, GLYPH, writeText } from "./font";
import { pressEdge } from "./hazards";
import { specialShare } from "./pickups";
import { random, seeded } from "./rng";
import { type Art, PALETTE, type SpriteName, sheetOf } from "./sprites";
import { beamBox, beaming } from "./supers";
import { scoreText, stacksText, TEXT } from "./text";
import {
    ANIMATION,
    BARRIER,
    BEAM,
    BOSS,
    BURST,
    HERO,
    HUD,
    LAYOUT,
    PICKUP,
    PRESS,
    SCREEN,
    STARS,
    STOCK_ROW,
    WAVE,
} from "./tuning";
import type {
    Burst,
    BurstKind,
    Disk,
    Enemy,
    GunMode,
    Hero,
    Husk,
    Place,
    Trace,
    WeaponKind,
    World,
} from "./types";
import { modeOf, TOP_TIER } from "./weapons";

const COLOUR = {
    night: "#06070f",
    band: "#11142b",
    dim: "rgba(6, 7, 15, 0.62)",
    strip: "rgba(6, 7, 15, 0.92)",
    star: "#5b6b82",
    brightStar: "#b8c4d6",
    text: PALETTE.w ?? "#ffffff",
    muted: "#8a94b0",
    accent: PALETTE.y ?? "#ffff00",
    danger: PALETTE.r ?? "#ff0000",
    shield: PALETTE.t ?? "#00ffff",
    barrier: PALETTE.b ?? "#4fc3f7",
    flame: PALETTE.o ?? "#ff8800",
    bar: PALETTE.s ?? "#888888",
    speed: PALETTE.b ?? "#4fc3f7",
    rapid: PALETTE.o ?? "#ff9a3c",
    pulse: PALETTE.t ?? "#00ffff",
    arc: PALETTE.l ?? "#d68ae6",
    press: "#1b2036",
    pressEdge: "#2c3352",
} as const;

/**
 * What the held gun is drawn, coloured and named as: a gun with modes as its mode, every other gun
 * as itself.
 */
type Look = Exclude<WeaponKind, "diskLauncher"> | GunMode;

/** Each gun's colour, and each mode's: its tier's bars in the HUD, and its name there. */
const GUN_COLOURS: Readonly<Record<Look, string>> = {
    blaster: COLOUR.accent,
    slugGun: PALETTE.C ?? COLOUR.accent,
    pulseLaser: PALETTE.t ?? COLOUR.accent,
    flakCannon: PALETTE.r ?? COLOUR.accent,
    rippleGun: PALETTE.G ?? COLOUR.accent,
    arcCaster: PALETTE.l ?? COLOUR.accent,
    bounce: PALETTE.a ?? COLOUR.accent,
    pierce: PALETTE.b ?? COLOUR.accent,
};

/** The trooper holding each gun, and the disk launcher loaded for each mode. */
const HEROES: Readonly<Record<Look, SpriteName>> = {
    blaster: "hero",
    slugGun: "heroSlugGun",
    pulseLaser: "heroPulseLaser",
    flakCannon: "heroFlakCannon",
    rippleGun: "heroRippleGun",
    arcCaster: "heroArcCaster",
    bounce: "heroDiskBounce",
    pierce: "heroDiskPierce",
};

/** The two frames of each mode's disk in flight, drawn in turn so it spins. */
const DISK_FRAMES: Readonly<Record<GunMode, readonly [SpriteName, SpriteName]>> = {
    bounce: ["diskBounceA", "diskBounceB"],
    pierce: ["diskPierceA", "diskPierceB"],
};

/**
 * What the gun `hero` holds is drawn as: its mode, for the disk launcher (its first, bounce, until
 * F is pressed), else the gun.
 */
function lookOf(hero: Hero): Look {
    const weapon = hero.weapon;
    return weapon === "diskLauncher" ? (modeOf(hero) ?? "bounce") : weapon;
}

/** How much of a trace's life it shows at its brightest and widest, before it thins. */
const TRACE_BRIGHT = 0.5;

const BURST_COLOURS: Readonly<Record<BurstKind, readonly string[]>> = {
    swarm: [COLOUR.text, PALETTE.l ?? COLOUR.text, PALETTE.m ?? COLOUR.text],
    acid: [COLOUR.text, PALETTE.G ?? COLOUR.text, PALETTE.D ?? COLOUR.text],
    hero: [COLOUR.text, COLOUR.danger, COLOUR.flame],
    barrier: [COLOUR.text, COLOUR.barrier, PALETTE.F ?? COLOUR.barrier],
    boss: [COLOUR.text, COLOUR.accent, PALETTE.l ?? COLOUR.text, PALETTE.G ?? COLOUR.text],
    blast: [COLOUR.text, COLOUR.accent, COLOUR.flame, COLOUR.danger],
    spark: [COLOUR.text, PALETTE.g ?? COLOUR.text],
};

/** How far each kind of burst flies out. */
const BURST_REACH: Readonly<Record<BurstKind, number>> = {
    swarm: BURST.reach,
    acid: BURST.reach,
    hero: BURST.reach,
    barrier: BURST.barrierReach,
    boss: BURST.bossReach,
    blast: BURST.blastReach,
    spark: BURST.sparkReach,
};

interface Star {
    x: number;
    y: number;
    speed: number;
    bright: boolean;
}

const STAR_FIELD: readonly Star[] = makeStars();

function makeStars(): Star[] {
    const rng = seeded(STARS.seed);
    return Array.from({ length: STARS.count }, () => ({
        x: random(rng) * SCREEN.width,
        y: HUD.height + random(rng) * (SCREEN.height - HUD.height),
        speed: STARS.slowest + random(rng) * (STARS.fastest - STARS.slowest),
        bright: random(rng) < STARS.bright,
    }));
}

/**
 * Draws `world` as it stands: its scene, the HUD and the screen over it, saying whether the sound
 * is `on` where the screen has its keys.
 */
export function drawWorld(
    context: CanvasRenderingContext2D,
    world: World,
    art: Art,
    sound: boolean,
): void {
    drawSky(context, world.time);
    if (world.phase === "title") {
        drawTitle(context, world, art, sound);
        return;
    }
    drawScene(context, world, art);
    drawHud(context, world, art);
    drawStock(context, world.hero, art);
    drawScreen(context, world, sound);
}

function drawSky(context: CanvasRenderingContext2D, time: number): void {
    context.fillStyle = COLOUR.night;
    context.fillRect(0, 0, SCREEN.width, SCREEN.height);
    for (const star of STAR_FIELD) {
        const x = wrap(star.x - time * star.speed, SCREEN.width);
        context.fillStyle = star.bright ? COLOUR.brightStar : COLOUR.star;
        context.fillRect(Math.floor(x), Math.floor(star.y), 1, 1);
    }
}

function drawScene(context: CanvasRenderingContext2D, world: World, art: Art): void {
    drawPress(context, world);
    for (const enemy of world.enemies) {
        const sheet = enemy.flash > 0 ? art.white : sheetOf(art, enemy.rank);
        blit(context, sheet[enemySprite(enemy)], enemy.x, enemy.y);
    }
    if (world.boss) {
        const sheet = world.boss.flash > 0 ? art.white : sheetOf(art, rankOf(world.level));
        blit(context, sheet.broodMother, world.boss.x, world.boss.y);
    }
    // Over the swarm, which they hide; under all the hero must see, husks and power-ups too.
    for (const mist of world.mists) {
        blit(context, art.plain[mist.size === "large" ? "mistLarge" : "mistSmall"], mist.x, mist.y);
    }
    for (const husk of world.husks) {
        blit(context, art.plain[huskSprite(husk)], husk.x, husk.y);
    }
    for (const pickup of world.pickups) {
        blit(context, art.plain[pickup.kind], pickup.x, pickup.y);
    }
    drawTells(context, world);
    drawShots(context, world, art);
    drawTraces(context, world);
    drawBeam(context, world);
    drawHero(context, world.hero, world.time, art);
    for (const burst of world.bursts) {
        drawBurst(context, burst);
    }
}

function drawShots(context: CanvasRenderingContext2D, world: World, art: Art): void {
    for (const glob of world.globs) {
        blit(context, art.plain.glob, glob.x, glob.y);
    }
    for (const bolt of world.bolts) {
        blit(context, art.plain[bolt.kind], bolt.x, bolt.y);
    }
    for (const disk of world.disks) {
        blit(context, art.plain[diskSprite(disk, world.time)], disk.x, disk.y);
    }
    for (const rocket of world.rockets) {
        blit(context, art.plain.rocket, rocket.x, rocket.y);
    }
}

/** The frame a disk shows now: its mode's two, in turn by the world's time, so it spins. */
function diskSprite(disk: Disk, time: number): SpriteName {
    const [first, second] = DISK_FRAMES[disk.mode];
    return Math.floor(time * ANIMATION.spin) % 2 === 0 ? first : second;
}

function huskSprite(husk: Husk): SpriteName {
    return husk.size === "large" ? "huskLarge" : "huskSmall";
}

/** The sprite an enemy shows now: skitters run and mites beat their wings, on two frames. */
function enemySprite(enemy: Enemy): SpriteName {
    const first = Math.floor(enemy.age * ANIMATION.legs) % 2 === 0;
    switch (enemy.kind) {
        case "skitter":
            return first ? "skitterA" : "skitterB";
        case "mite":
            return first ? "miteA" : "miteB";
        default:
            return enemy.kind;
    }
}

/** The press: a dark wall from the left edge to its face, the face striped in warning colours. */
function drawPress(context: CanvasRenderingContext2D, world: World): void {
    const edge = Math.round(pressEdge(world.press));
    if (edge <= 0) {
        return;
    }
    const height = SCREEN.height - HUD.height;
    context.fillStyle = COLOUR.press;
    context.fillRect(0, HUD.height, edge, height);
    const face = Math.min(edge, PRESS.face);
    for (let y = HUD.height; y < SCREEN.height; y += PRESS.stripe) {
        const odd = Math.floor((y - HUD.height) / PRESS.stripe) % 2 === 1;
        context.fillStyle = odd ? COLOUR.pressEdge : COLOUR.accent;
        context.fillRect(edge - face, y, face, Math.min(PRESS.stripe, SCREEN.height - y));
    }
}

/** A dashed red line along the way of each dart about to come: a stinger's, the boss's charge. */
function drawTells(context: CanvasRenderingContext2D, world: World): void {
    for (const enemy of world.enemies.filter(telling)) {
        const size = sizeOf(enemy.kind);
        dashes(context, 0, enemy.x, enemy.y + size.height / 2);
    }
    const boss = world.boss;
    if (boss?.mode === "windup") {
        dashes(context, pressEdge(world.press), boss.x, boss.y + BOSS.height / 2);
    }
}

/** A dashed line at height `y` from `from` to `to`, its dashes still on the ground. */
function dashes(context: CanvasRenderingContext2D, from: number, to: number, y: number): void {
    const step = LAYOUT.tellDash + LAYOUT.tellGap;
    context.fillStyle = COLOUR.danger;
    for (let x = Math.ceil(from / step) * step; x < to; x += step) {
        context.fillRect(x, Math.round(y), Math.min(LAYOUT.tellDash, to - x), 1);
    }
}

/** The beam, while it burns (`beaming`): a white core in red, flickering, to where it ends. */
function drawBeam(context: CanvasRenderingContext2D, world: World): void {
    if (!beaming(world)) {
        return;
    }
    const box = beamBox(world.hero, world.husks);
    const x = Math.round(box.x);
    const y = Math.round(box.y);
    const width = Math.round(box.width);
    const wide = Math.floor(world.time * ANIMATION.flicker) % 2 === 0;
    context.fillStyle = COLOUR.danger;
    context.fillRect(x, wide ? y - 1 : y, width, wide ? BEAM.height + 2 : BEAM.height);
    context.fillStyle = COLOUR.text;
    context.fillRect(x, y + Math.floor(BEAM.height / 2), width, 1);
}

/** The traces of pulses and arcs, each as its kind is drawn, while they last. */
function drawTraces(context: CanvasRenderingContext2D, world: World): void {
    for (const trace of world.traces) {
        if (trace.kind === "pulse") {
            drawPulse(context, trace);
        } else {
            drawArc(context, trace, world.time);
        }
    }
}

/**
 * A pulse's line: cyan round a white core, the pulse's two rows, at first; then only the cyan of
 * those two rows, thinner, as it fades.
 */
function drawPulse(context: CanvasRenderingContext2D, trace: Trace): void {
    const [from, to] = trace.points;
    if (!(from && to)) {
        return;
    }
    const x = Math.round(from.x);
    const y = Math.round(from.y);
    const width = Math.round(to.x) - x;
    if (trace.age < trace.life * TRACE_BRIGHT) {
        context.fillStyle = COLOUR.pulse;
        context.fillRect(x, y - 2, width, 4);
        context.fillStyle = COLOUR.text;
        context.fillRect(x, y - 1, width, 2);
        return;
    }
    context.fillStyle = COLOUR.pulse;
    context.fillRect(x, y - 1, width, 2);
}

/**
 * An arc's lightning: a jagged violet line through its points, kinked a little afresh every few
 * frames; white down its middle at first, glowing violet either side.
 */
function drawArc(context: CanvasRenderingContext2D, trace: Trace, time: number): void {
    const path = jagged(trace.points, Math.floor(time * ANIMATION.flicker));
    const bright = trace.age < trace.life * TRACE_BRIGHT;
    context.fillStyle = COLOUR.arc;
    for (const point of path) {
        context.fillRect(point.x, point.y - (bright ? 1 : 0), 1, bright ? 3 : 1);
    }
    if (bright) {
        context.fillStyle = COLOUR.text;
        for (const point of path) {
            context.fillRect(point.x, point.y, 1, 1);
        }
    }
}

/** The pixels of lightning through `points`, kinked as `seed` gives, the same for the same seed. */
function jagged(points: readonly Place[], seed: number): Place[] {
    const pixels: Place[] = [];
    for (let index = 1; index < points.length; index += 1) {
        const from = points[index - 1];
        const to = points[index];
        if (from && to) {
            pixels.push(...kinked(from, to, seed * 31 + index));
        }
    }
    return pixels;
}

/**
 * The pixels of a line from `from` to `to`, broken every `LAYOUT.arcStep` or so, each break moved
 * to one side or the other by up to `LAYOUT.arcJitter`, by a hash of `seed` and the break.
 */
function kinked(from: Place, to: Place, seed: number): Place[] {
    const dx = to.x - from.x;
    const dy = to.y - from.y;
    const length = Math.hypot(dx, dy);
    const pieces = Math.max(1, Math.round(length / LAYOUT.arcStep));
    const across = { x: -dy / (length || 1), y: dx / (length || 1) };
    const pixels: Place[] = [];
    let last = from;
    for (let piece = 1; piece <= pieces; piece += 1) {
        const kink = piece < pieces ? hash(seed * 17 + piece) * LAYOUT.arcJitter : 0;
        const share = piece / pieces;
        const next = {
            x: from.x + dx * share + across.x * kink,
            y: from.y + dy * share + across.y * kink,
        };
        pixels.push(...line(last, next));
        last = next;
    }
    return pixels;
}

/** A number between -1 and 1 from `n`, the same for the same `n`, scattered as noise is. */
function hash(n: number): number {
    const value = Math.sin(n * 12.9898) * 43758.5453;
    return (value - Math.floor(value)) * 2 - 1;
}

/** The whole pixels of a straight line from `from` to `to`. */
function line(from: Place, to: Place): Place[] {
    const steps = Math.max(
        1,
        Math.round(Math.max(Math.abs(to.x - from.x), Math.abs(to.y - from.y))),
    );
    return Array.from({ length: steps + 1 }, (_, step) => ({
        x: Math.round(from.x + ((to.x - from.x) * step) / steps),
        y: Math.round(from.y + ((to.y - from.y) * step) / steps),
    }));
}

/**
 * Draws the hero, holding its gun, blinking while untouchable, with its jet flame, shot flash,
 * barrier and shield, and streaks behind it while it is boosted.
 */
export function drawHero(context: CanvasRenderingContext2D, hero: Hero, time: number, art: Art) {
    const blinkedOut = Math.floor(hero.invulnerable * ANIMATION.blink) % 2 === 1;
    if (hero.invulnerable > 0 && blinkedOut) {
        return;
    }
    if (hero.boost > 0) {
        drawTrail(context, hero, time);
    }
    drawFlame(context, hero.x, hero.y, time);
    blit(context, art.plain[HEROES[lookOf(hero)]], hero.x, hero.y);
    if (hero.flash > 0) {
        drawMuzzle(context, hero.x, hero.y);
    }
    drawBarrier(context, hero);
    if (hero.shield > 0) {
        const pad = LAYOUT.shieldPad;
        context.strokeStyle = COLOUR.shield;
        context.lineWidth = 1;
        context.strokeRect(
            Math.round(hero.x) - pad + 0.5,
            Math.round(hero.y) - pad + 0.5,
            HERO.width + pad * 2 - 1,
            HERO.height + pad * 2 - 1,
        );
    }
}

/**
 * The barrier's segments (by index, from the top) in the order they stand longest: the middle,
 * then outwards, the lower before the upper. With n hits left, the first n stand.
 */
const BARRIER_LAST: readonly number[] = Array.from(
    { length: BARRIER.hits },
    (_, index) => index,
).sort((a, b) => fromMiddle(a) - fromMiddle(b) || b - a);

function fromMiddle(segment: number): number {
    return Math.abs(segment - (BARRIER.hits - 1) / 2);
}

/**
 * The barrier's plate before the hero's nose: a segment for each hit it can still take, each with
 * a bright outer edge, the ends set back so the plate bows out. At the right edge it stays on
 * screen, over the hero's nose.
 */
function drawBarrier(context: CanvasRenderingContext2D, hero: Hero): void {
    const standing = BARRIER_LAST.slice(0, hero.barrier);
    const step = BARRIER.segment + BARRIER.segmentGap;
    const top =
        Math.round(hero.y) +
        Math.round((HERO.height - BARRIER.hits * step + BARRIER.segmentGap) / 2);
    const front = Math.round(barrierFront(hero));
    for (const segment of standing) {
        const end = segment === 0 || segment === BARRIER.hits - 1;
        const x = front - (end ? BARRIER.curve : 0);
        const y = top + segment * step;
        context.fillStyle = COLOUR.barrier;
        context.fillRect(x, y, BARRIER.depth, BARRIER.segment);
        context.fillStyle = COLOUR.text;
        context.fillRect(x + BARRIER.depth - 1, y, 1, BARRIER.segment);
    }
}

/** Speed streaks behind a boosted hero, flickering in length with `time`. */
function drawTrail(context: CanvasRenderingContext2D, hero: Hero, time: number): void {
    const length = HERO.trail + (Math.floor(time * ANIMATION.flicker) % 2) * 2;
    const left = Math.round(hero.x) - length - 1;
    const top = Math.round(hero.y);
    context.fillStyle = COLOUR.speed;
    for (const row of [3, 8, 12]) {
        context.fillRect(left, top + row, length, 1);
    }
}

/** The jet pack's flame under the hero at (`x`, `y`), flickering with `time`. */
export function drawFlame(context: CanvasRenderingContext2D, x: number, y: number, time: number) {
    const length = LAYOUT.flameLength + (Math.floor(time * ANIMATION.flicker) % 2);
    const left = Math.round(x) + LAYOUT.flameX;
    const top = Math.round(y) + LAYOUT.flameY;
    context.fillStyle = COLOUR.flame;
    context.fillRect(left, top, LAYOUT.flameWidth, length);
    context.fillStyle = COLOUR.accent;
    context.fillRect(left + 1, top, 1, length - 1);
}

/** The flash at the rifle's muzzle of a hero at (`x`, `y`). */
export function drawMuzzle(context: CanvasRenderingContext2D, x: number, y: number) {
    const left = Math.round(x) + HERO.muzzleX + 1;
    const top = Math.round(y) + HERO.muzzleY - 1;
    context.fillStyle = COLOUR.accent;
    context.fillRect(left, top, 2, 3);
    context.fillStyle = COLOUR.text;
    context.fillRect(left, top + 1, 1, 1);
}

/** A burst of pixels flying out from its middle, fading through its colours. */
export function drawBurst(context: CanvasRenderingContext2D, burst: Burst): void {
    const progress = burst.age / burst.life;
    const colours = BURST_COLOURS[burst.kind];
    const colour = colours[Math.floor(progress * colours.length)] ?? COLOUR.text;
    const reach = progress * BURST_REACH[burst.kind];
    const size = LAYOUT.burstSize;
    context.fillStyle = colour;
    for (let piece = 0; piece < BURST.pieces; piece += 1) {
        const angle = (piece / BURST.pieces) * Math.PI * 2;
        context.fillRect(
            Math.round(burst.x + Math.cos(angle) * reach - size / 2),
            Math.round(burst.y + Math.sin(angle) * reach - size / 2),
            size,
            size,
        );
    }
}

function drawHud(context: CanvasRenderingContext2D, world: World, art: Art): void {
    context.fillStyle = COLOUR.band;
    context.fillRect(0, 0, SCREEN.width, HUD.height);
    const top = HUD.top;
    write(context, `${TEXT.score} ${scoreText(world.score)}`, HUD.side, top, COLOUR.text);
    for (let pip = 0; pip < HERO.pips; pip += 1) {
        const image = pip < world.hero.pips ? art.plain.pip : art.plain.pipEmpty;
        blit(context, image, HUD.pipsX + pip * HUD.pipGap, top);
    }
    drawTier(context, world.hero.tier, GUN_COLOURS[lookOf(world.hero)]);
    if (world.hero.barrier > 0) {
        drawBarrierBar(context, art.plain.barrier, world.hero.barrier);
    }
    const naming = world.hero.named > 0;
    const middleColour = naming ? GUN_COLOURS[lookOf(world.hero)] : COLOUR.muted;
    write(context, hudMiddle(world), SCREEN.width / 2, top, middleColour, "centre");
    if (world.hero.shield > 0) {
        drawTimer(context, art.plain.shield, HUD.shieldX, world.hero.shield / PICKUP.shield);
    }
    if (world.hero.boost > 0) {
        drawTimer(context, art.plain.speed, HUD.boostX, world.hero.boost / PICKUP.boost);
    }
    if (world.hero.rapid > 0) {
        drawCount(context, art.plain.rapid, HUD.rapidX, world.hero.rapid, COLOUR.rapid);
    }
    const best = `${TEXT.best} ${scoreText(world.best)}`;
    write(context, best, SCREEN.width - HUD.side, top, COLOUR.muted, "right");
    if (world.boss) {
        drawBossBar(context, world.boss.hp / world.boss.maxHp);
    }
}

/**
 * The stock row at the bottom left: what the hero keeps for the player to use, each slot drawn
 * only while something is in it.
 */
function drawStock(context: CanvasRenderingContext2D, hero: Hero, art: Art): void {
    const y = STOCK_ROW.iconY;
    if (hero.medkits > 0) {
        drawCount(context, art.plain.heal, STOCK_ROW.medkitsX, hero.medkits, COLOUR.danger, y);
    }
    if (hero.spareShields > 0) {
        const shields = hero.spareShields;
        drawCount(context, art.plain.shield, STOCK_ROW.shieldsX, shields, COLOUR.shield, y);
    }
    const special = hero.special;
    if (special) {
        const share = specialShare(special.kind, special.left);
        drawTimer(context, art.plain[special.kind], STOCK_ROW.superX, share, y);
    }
}

/**
 * A power-up's picture at `x`, its top at `iconY` (the band's at the top unless given), beside a
 * bar of the `share` of it left.
 */
function drawTimer(
    context: CanvasRenderingContext2D,
    image: CanvasImageSource,
    x: number,
    share: number,
    iconY: number = HUD.iconY,
): void {
    blit(context, image, x, iconY);
    const left = x + PICKUP.width + HUD.iconGap;
    const y = iconY + HUD.timerY - HUD.iconY;
    context.fillStyle = COLOUR.bar;
    context.fillRect(left, y, HUD.timerBar, HUD.barHeight);
    context.fillStyle = COLOUR.accent;
    context.fillRect(left, y, Math.ceil(HUD.timerBar * share), HUD.barHeight);
}

/**
 * A power-up's picture at `x`, its top at `iconY` (the band's at the top unless given), beside how
 * many there are, X1 and on, in `colour`.
 */
function drawCount(
    context: CanvasRenderingContext2D,
    image: CanvasImageSource,
    x: number,
    count: number,
    colour: string,
    iconY: number = HUD.iconY,
): void {
    blit(context, image, x, iconY);
    const left = x + PICKUP.width + HUD.iconGap;
    write(context, stacksText(count), left, iconY + HUD.top - HUD.iconY, colour);
}

/** The barrier's picture in the HUD, beside a segment for each hit it takes, `hits` of them lit. */
function drawBarrierBar(
    context: CanvasRenderingContext2D,
    image: CanvasImageSource,
    hits: number,
): void {
    blit(context, image, HUD.barrierX, HUD.iconY);
    const first = HUD.barrierX + PICKUP.width + HUD.iconGap;
    for (let segment = 0; segment < BARRIER.hits; segment += 1) {
        context.fillStyle = segment < hits ? COLOUR.barrier : COLOUR.bar;
        const x = first + segment * (HUD.barrierBar + HUD.barrierGap);
        context.fillRect(x, HUD.timerY, HUD.barrierBar, HUD.barHeight);
    }
}

/** The weapon tier's bars, as many lit in the held gun's `colour` as the tier. */
function drawTier(context: CanvasRenderingContext2D, tier: number, colour: string): void {
    for (let bar = 0; bar < TOP_TIER; bar += 1) {
        context.fillStyle = bar < tier ? colour : COLOUR.bar;
        const height = HUD.tierLow + bar;
        context.fillRect(
            HUD.tierX + bar * (HUD.tierBar + HUD.tierGap),
            HUD.height - HUD.top - height,
            HUD.tierBar,
            height,
        );
    }
}

/**
 * What the HUD's middle says: for a moment after a switch, a new gun or a new mode, the gun's name,
 * or its mode's for a gun with modes; else the boss's name, or the sector and wave.
 */
export function hudMiddle(world: World): string {
    if (world.hero.named > 0) {
        return TEXT[lookOf(world.hero)];
    }
    if (world.boss) {
        return TEXT.boss;
    }
    const wave = Math.min(world.wave + 1, WAVE.perLevel);
    return `${TEXT.sector} ${world.level} ${TEXT.wave} ${wave}/${WAVE.perLevel}`;
}

function drawBossBar(context: CanvasRenderingContext2D, share: number): void {
    const left = (SCREEN.width - HUD.barWidth) / 2;
    context.fillStyle = COLOUR.bar;
    context.fillRect(left, HUD.barTop, HUD.barWidth, HUD.barHeight);
    context.fillStyle = COLOUR.danger;
    context.fillRect(left, HUD.barTop, Math.ceil(HUD.barWidth * Math.max(0, share)), HUD.barHeight);
}

function drawScreen(context: CanvasRenderingContext2D, world: World, sound: boolean): void {
    if (world.restartAsked) {
        drawQuestion(context);
        return;
    }
    if (world.paused) {
        const keys = keyLines(sound);
        dim(context);
        strip(context, lineY(LAYOUT.pausedKeysY, keys.length - 1));
        heading(context, TEXT.paused, COLOUR.text);
        subheading(context, TEXT.resume, COLOUR.accent);
        drawKeys(context, keys, LAYOUT.pausedKeysY);
        return;
    }
    switch (world.phase) {
        case "banner":
            heading(context, `${TEXT.sector} ${world.level}`, COLOUR.accent);
            subheading(context, TEXT.tagline, COLOUR.muted);
            return;
        case "over":
            dim(context);
            strip(context, tallyEnd());
            heading(context, TEXT.over, COLOUR.danger);
            drawTally(context, world, TEXT.again);
            return;
        case "victory":
            dim(context);
            strip(context, tallyEnd());
            heading(context, TEXT.victory, COLOUR.accent, LAYOUT.victoryScale);
            drawTally(context, world, TEXT.carryOn);
            return;
        default:
            return;
    }
}

/** The question R asks before a new run: whether the player is sure, and the keys that answer. */
function drawQuestion(context: CanvasRenderingContext2D): void {
    dim(context);
    strip(context, LAYOUT.answerY);
    heading(context, TEXT.restartAsk, COLOUR.danger);
    subheading(context, TEXT.sure, COLOUR.text);
    write(context, TEXT.answer, SCREEN.width / 2, LAYOUT.answerY, COLOUR.accent, "centre");
}

/** Where the tally's last line starts. */
function tallyEnd(): number {
    return LAYOUT.subheadingY + LAYOUT.lineGap * 3;
}

/** Where the line at `index` starts, of lines one under another from `top`. */
function lineY(top: number, index: number): number {
    return top + index * LAYOUT.lineGap;
}

/** The top and bottom of the band (`strip`) behind a heading and its lines down to `lastLineY`. */
export function band(lastLineY: number): { top: number; bottom: number } {
    return {
        top: LAYOUT.headingY - LAYOUT.stripPad,
        bottom: lastLineY + GLYPH.height + LAYOUT.stripPad,
    };
}

/**
 * A dark band across the screen behind a heading and its lines down to the one at `lastLineY`,
 * so a still scene behind them does not draw through the words.
 */
function strip(context: CanvasRenderingContext2D, lastLineY: number): void {
    const { top, bottom } = band(lastLineY);
    context.fillStyle = COLOUR.strip;
    context.fillRect(0, top, SCREEN.width, bottom - top);
    context.fillStyle = COLOUR.band;
    context.fillRect(0, top, SCREEN.width, 1);
    context.fillRect(0, bottom - 1, SCREEN.width, 1);
}

function drawTally(context: CanvasRenderingContext2D, world: World, next: string): void {
    const middle = SCREEN.width / 2;
    const y = LAYOUT.subheadingY;
    write(context, `${TEXT.score} ${scoreText(world.score)}`, middle, y, COLOUR.text, "centre");
    if (world.score > 0 && world.score >= world.best) {
        write(context, TEXT.newBest, middle, y + LAYOUT.lineGap, COLOUR.accent, "centre");
    }
    write(context, next, middle, tallyEnd(), COLOUR.accent, "centre");
}

/**
 * The lines of keys the title and the paused screen list, in this order: fire and secondary fire
 * share a line, as do the shield and the medkit, switching guns and a gun's mode, and pausing and
 * restarting. The sound's is last: whether it is on, and that M turns it off and on.
 */
export function keyLines(sound: boolean): readonly string[] {
    return [
        TEXT.move,
        `${TEXT.fire}  ${TEXT.secondary}`,
        `${TEXT.shield}  ${TEXT.medkit}`,
        `${TEXT.switch}  ${TEXT.mode}`,
        `${TEXT.pause}  ${TEXT.restart}`,
        sound ? TEXT.soundOn : TEXT.soundOff,
    ];
}

/** Writes the lines of keys `keys`, muted and centred, one under another from `top`. */
function drawKeys(context: CanvasRenderingContext2D, keys: readonly string[], top: number): void {
    for (const [index, line] of keys.entries()) {
        write(context, line, SCREEN.width / 2, lineY(top, index), COLOUR.muted, "centre");
    }
}

function drawTitle(context: CanvasRenderingContext2D, world: World, art: Art, sound: boolean) {
    const middle = SCREEN.width / 2;
    writeText(context, TEXT.title, {
        x: middle,
        y: LAYOUT.titleY,
        colour: COLOUR.accent,
        scale: LAYOUT.titleScale,
        align: "centre",
    });
    write(context, TEXT.tagline, middle, LAYOUT.taglineY, COLOUR.muted, "centre");
    drawParade(context, art);
    write(context, TEXT.start, middle, LAYOUT.startY, COLOUR.text, "centre");
    drawKeys(context, keyLines(sound), LAYOUT.keysY);
    const best = `${TEXT.best} ${scoreText(world.best)}`;
    write(context, best, middle, LAYOUT.bestY, COLOUR.muted, "centre");
}

/** The title's still picture: the hero firing at three skitters. */
function drawParade(context: CanvasRenderingContext2D, art: Art): void {
    const { heroX, heroY, swarmX, swarmY, swarmGap } = LAYOUT.parade;
    drawFlame(context, heroX, heroY, 0);
    blit(context, art.plain.hero, heroX, heroY);
    drawMuzzle(context, heroX, heroY);
    blit(context, art.plain.bolt, heroX + HERO.width + swarmGap, heroY + HERO.muzzleY - 1);
    const names: SpriteName[] = ["skitterA", "spitter", "skitterB"];
    for (const [index, name] of names.entries()) {
        blit(context, art.plain[name], swarmX + index * swarmGap, swarmY);
    }
}

function dim(context: CanvasRenderingContext2D): void {
    context.fillStyle = COLOUR.dim;
    context.fillRect(0, HUD.height, SCREEN.width, SCREEN.height - HUD.height);
}

function heading(
    context: CanvasRenderingContext2D,
    text: string,
    colour: string,
    scale: number = LAYOUT.headingScale,
): void {
    writeText(context, text, {
        x: SCREEN.width / 2,
        y: LAYOUT.headingY,
        colour,
        scale,
        align: "centre",
    });
}

function subheading(context: CanvasRenderingContext2D, text: string, colour: string): void {
    write(context, text, SCREEN.width / 2, LAYOUT.subheadingY, colour, "centre");
}

function write(
    context: CanvasRenderingContext2D,
    text: string,
    x: number,
    y: number,
    colour: string,
    align: Align = "left",
): void {
    writeText(context, text, { x, y, colour, align });
}

/** Draws a baked sprite at a whole-pixel place. */
export function blit(
    context: CanvasRenderingContext2D,
    image: CanvasImageSource,
    x: number,
    y: number,
) {
    context.drawImage(image, Math.round(x), Math.round(y));
}

function wrap(value: number, size: number): number {
    return ((value % size) + size) % size;
}
