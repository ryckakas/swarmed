/**
 * Draws a world and its screens into a 2D context at the game's logical size.
 *
 * Drawing only reads the world: everything that moves is moved by `step`, so a paused world draws
 * the same picture every time and the stars stand still with it. The game has its own night sky
 * whatever the app's theme, as a game screen does; the mascot strip (`intro.ts`) is clear instead,
 * and sits on the app's own background.
 */

import { type Align, GLYPH, writeText } from "./font";
import { random, seeded } from "./rng";
import { type Art, PALETTE, type SpriteName } from "./sprites";
import { scoreText, TEXT } from "./text";
import { ANIMATION, BURST, HERO, HUD, LAYOUT, SCREEN, STARS, WAVE } from "./tuning";
import type { Burst, BurstKind, Enemy, Hero, World } from "./types";
import { TOP_TIER } from "./weapons";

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
    flame: PALETTE.o ?? "#ff8800",
    bar: PALETTE.s ?? "#888888",
} as const;

const BURST_COLOURS: Readonly<Record<BurstKind, readonly string[]>> = {
    swarm: [COLOUR.text, PALETTE.l ?? COLOUR.text, PALETTE.m ?? COLOUR.text],
    acid: [COLOUR.text, PALETTE.G ?? COLOUR.text, PALETTE.D ?? COLOUR.text],
    hero: [COLOUR.text, COLOUR.danger, COLOUR.flame],
    boss: [COLOUR.text, COLOUR.accent, PALETTE.l ?? COLOUR.text, PALETTE.G ?? COLOUR.text],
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

/** Draws `world` as it stands: its scene, the HUD and the screen over it. */
export function drawWorld(context: CanvasRenderingContext2D, world: World, art: Art): void {
    drawSky(context, world.time);
    if (world.phase === "title") {
        drawTitle(context, world, art);
        return;
    }
    drawScene(context, world, art);
    drawHud(context, world, art);
    drawScreen(context, world);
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
    for (const pickup of world.pickups) {
        blit(context, art.plain[pickup.kind], pickup.x, pickup.y);
    }
    for (const enemy of world.enemies) {
        const name = enemySprite(enemy);
        blit(context, (enemy.flash > 0 ? art.white : art.plain)[name], enemy.x, enemy.y);
    }
    if (world.boss) {
        const sheet = world.boss.flash > 0 ? art.white : art.plain;
        blit(context, sheet.broodMother, world.boss.x, world.boss.y);
    }
    for (const glob of world.globs) {
        blit(context, art.plain.glob, glob.x, glob.y);
    }
    for (const bolt of world.bolts) {
        blit(context, art.plain.bolt, bolt.x, bolt.y);
    }
    drawHero(context, world.hero, world.time, art);
    for (const burst of world.bursts) {
        drawBurst(context, burst);
    }
}

/** The sprite an enemy shows now: skitters run on two frames. */
function enemySprite(enemy: Enemy): SpriteName {
    if (enemy.kind !== "skitter") {
        return enemy.kind;
    }
    return Math.floor(enemy.age * ANIMATION.legs) % 2 === 0 ? "skitterA" : "skitterB";
}

/** Draws the hero, blinking while untouchable, with its jet flame, shot flash and shield. */
export function drawHero(context: CanvasRenderingContext2D, hero: Hero, time: number, art: Art) {
    const blinkedOut = Math.floor(hero.invulnerable * ANIMATION.blink) % 2 === 1;
    if (hero.invulnerable > 0 && blinkedOut) {
        return;
    }
    drawFlame(context, hero.x, hero.y, time);
    blit(context, art.plain.hero, hero.x, hero.y);
    if (hero.flash > 0) {
        drawMuzzle(context, hero.x, hero.y);
    }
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
    const reach = progress * (burst.kind === "boss" ? BURST.bossReach : BURST.reach);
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
    drawTier(context, world.hero.tier);
    write(context, hudMiddle(world), SCREEN.width / 2, top, COLOUR.muted, "centre");
    const best = `${TEXT.best} ${scoreText(world.best)}`;
    write(context, best, SCREEN.width - HUD.side, top, COLOUR.muted, "right");
    if (world.boss) {
        drawBossBar(context, world.boss.hp / world.boss.maxHp);
    }
}

function drawTier(context: CanvasRenderingContext2D, tier: number): void {
    for (let bar = 0; bar < TOP_TIER; bar += 1) {
        context.fillStyle = bar < tier ? COLOUR.accent : COLOUR.bar;
        const height = HUD.tierLow + bar;
        context.fillRect(
            HUD.tierX + bar * (HUD.tierBar + HUD.tierGap),
            HUD.height - HUD.top - height,
            HUD.tierBar,
            height,
        );
    }
}

/** What the HUD's middle says: the boss's name, or the sector and wave. */
export function hudMiddle(world: World): string {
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

function drawScreen(context: CanvasRenderingContext2D, world: World): void {
    if (world.paused) {
        dim(context);
        strip(context, LAYOUT.subheadingY);
        heading(context, TEXT.paused, COLOUR.text);
        subheading(context, TEXT.resume, COLOUR.accent);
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

/** Where the tally's last line starts. */
function tallyEnd(): number {
    return LAYOUT.subheadingY + LAYOUT.lineGap * 3;
}

/**
 * A dark band across the screen behind a heading and its lines down to the one at `lastLineY`,
 * so a still scene behind them does not draw through the words.
 */
function strip(context: CanvasRenderingContext2D, lastLineY: number): void {
    const top = LAYOUT.headingY - LAYOUT.stripPad;
    const bottom = lastLineY + GLYPH.height + LAYOUT.stripPad;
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

function drawTitle(context: CanvasRenderingContext2D, world: World, art: Art): void {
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
    const keys = [TEXT.move, TEXT.fire, TEXT.pause];
    for (const [index, line] of keys.entries()) {
        write(context, line, middle, LAYOUT.keysY + index * LAYOUT.lineGap, COLOUR.muted, "centre");
    }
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
