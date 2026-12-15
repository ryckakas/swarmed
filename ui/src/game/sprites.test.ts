import { describe, expect, it } from "vitest";
import { band, keyLines } from "./draw";
import { FONT, GLYPH, hasGlyph, textWidth } from "./font";
import {
    BODY,
    CLEAR,
    PALETTE,
    RANK_COLOURS,
    rankPalette,
    recolour,
    SPRITES,
    sizeOfSprite,
} from "./sprites";
import { NUMBER_CHARACTERS, scoreText, stacksText, TEXT } from "./text";
import {
    BARRIER,
    BOLT,
    BOSS,
    CARAPACE,
    DISK_LAUNCHER,
    FLAK_CANNON,
    GLOB,
    HATCHER,
    HERO,
    HUD,
    HUSK,
    LAYOUT,
    MASCOT,
    MIST,
    MITE,
    PICKUP,
    RANK,
    RAPID,
    RIPPLE_GUN,
    ROCKET,
    SCREEN,
    SKITTER,
    SLUG_GUN,
    SPITTER,
    STINGER,
    STOCK,
    STOCK_ROW,
} from "./tuning";
import { TOP_TIER } from "./weapons";

describe("sprites", () => {
    it("have rows of one length, in palette characters only", () => {
        for (const [name, rows] of Object.entries(SPRITES)) {
            const width = rows[0]?.length ?? 0;
            expect(width, name).toBeGreaterThan(0);
            for (const row of rows) {
                expect(row.length, name).toBe(width);
                const strangers = Array.from(row).filter(
                    (pixel) => pixel !== CLEAR && !Object.hasOwn(PALETTE, pixel),
                );
                expect(strangers, name).toEqual([]);
            }
        }
    });

    it("are the sizes the game plays them at", () => {
        const expected = {
            hero: HERO,
            heroSlugGun: HERO,
            heroPulseLaser: HERO,
            heroFlakCannon: HERO,
            heroRippleGun: HERO,
            heroArcCaster: HERO,
            heroDiskBounce: HERO,
            heroDiskPierce: HERO,
            miteA: MITE,
            miteB: MITE,
            skitterA: SKITTER,
            skitterB: SKITTER,
            spitter: SPITTER,
            carapace: CARAPACE,
            stinger: STINGER,
            hatcher: HATCHER,
            broodMother: BOSS,
            huskSmall: HUSK.small,
            huskLarge: HUSK.large,
            mistSmall: MIST.small,
            mistLarge: MIST.large,
            glob: GLOB,
            bolt: BOLT,
            slug: SLUG_GUN,
            shell: FLAK_CANNON.shell,
            shard: FLAK_CANNON.shard,
            ripple: RIPPLE_GUN,
            rocket: ROCKET,
            diskBounceA: DISK_LAUNCHER,
            diskBounceB: DISK_LAUNCHER,
            diskPierceA: DISK_LAUNCHER,
            diskPierceB: DISK_LAUNCHER,
            heal: PICKUP,
            weapon: PICKUP,
            shield: PICKUP,
            barrier: PICKUP,
            speed: PICKUP,
            rapid: PICKUP,
            slugGun: PICKUP,
            pulseLaser: PICKUP,
            flakCannon: PICKUP,
            rippleGun: PICKUP,
            arcCaster: PICKUP,
            diskLauncher: PICKUP,
            beam: PICKUP,
            rockets: PICKUP,
        } as const;
        for (const [name, size] of Object.entries(expected)) {
            const sprite = SPRITES[name as keyof typeof expected];
            expect(sizeOfSprite(sprite), name).toEqual({ width: size.width, height: size.height });
        }
        expect(Object.keys(expected).sort()).toEqual(
            Object.keys(SPRITES)
                .sort()
                .filter((name) => !name.startsWith("pip")),
        );
    });
});

/** Where `sprite` differs from the trooper with the blaster, as [x, y]. */
function changedFromHero(sprite: readonly string[]): (readonly [number, number])[] {
    return sprite.flatMap((row, y) =>
        Array.from(row).flatMap((pixel, x) =>
            pixel === SPRITES.hero[y]?.[x] ? [] : [[x, y] as const],
        ),
    );
}

describe("the trooper's guns", () => {
    it("draw the trooper with each gun alike but for the gun, in rows 6 to 10 from column 9", () => {
        const armed = [
            SPRITES.heroSlugGun,
            SPRITES.heroPulseLaser,
            SPRITES.heroFlakCannon,
            SPRITES.heroRippleGun,
            SPRITES.heroArcCaster,
            SPRITES.heroDiskBounce,
            SPRITES.heroDiskPierce,
        ];
        for (const [at, sprite] of armed.entries()) {
            const changed = changedFromHero(sprite);
            expect(changed.length, String(at)).toBeGreaterThan(0);
            const strays = changed.filter(([x, y]) => x < 9 || y < 6 || y > 10);
            expect(strays, String(at)).toEqual([]);
        }
    });
});

describe("rank colours", () => {
    it("are one for each rank, the first the kinds' own", () => {
        expect(RANK_COLOURS).toHaveLength(RANK.top + 1);
        expect(RANK_COLOURS[0]).toBeNull();
        expect(rankPalette(0)).toBe(PALETTE);
    });

    it("repaint only a body, each rank in colours of its own", () => {
        const palettes = RANK_COLOURS.map((_, rank) => rankPalette(rank));
        for (const name of Object.keys(PALETTE)) {
            const colours = new Set(palettes.map((palette) => palette[name]));
            expect(colours.size, name).toBe(BODY.includes(name) ? palettes.length : 1);
        }
    });

    it("keep a colour's lightness in the rank's hue", () => {
        expect(recolour("#ffffff", { hue: 0, saturation: 1 })).toBe("#ffffff");
        expect(recolour("#000000", { hue: 120, saturation: 1 })).toBe("#000000");
        expect(recolour("#808080", { hue: 0, saturation: 1 })).toBe("#ff0101");
        expect(recolour("#ff0000", { hue: 120, saturation: 1 })).toBe("#00ff00");
        expect(recolour("#ff0000", { hue: 240, saturation: 0 })).toBe("#808080");
    });
});

describe("font", () => {
    it("has glyphs 5 high, 3 wide or a cell wide, in # and . only", () => {
        for (const [character, rows] of Object.entries(FONT)) {
            expect(rows, character).toHaveLength(GLYPH.height);
            const width = rows[0]?.length ?? 0;
            expect([3, GLYPH.cell], character).toContain(width);
            for (const row of rows) {
                expect(row, character).toMatch(new RegExp(`^[#.]{${width}}$`));
            }
        }
        expect(textWidth("MW", 1)).toBe(GLYPH.cell * 2 + GLYPH.gap);
        expect(textWidth("AB", 2)).toBe((3 * 2 + GLYPH.gap) * 2);
    });

    it("has every glyph the screens write", () => {
        const written = [
            ...Object.values(TEXT),
            NUMBER_CHARACTERS,
            scoreText(1234567),
            stacksText(RAPID.most),
            stacksText(STOCK.medkits),
            ...keyLines(true),
        ].join("");
        const missing = Array.from(new Set(written)).filter((character) => !hasGlyph(character));
        expect(missing).toEqual([]);
    });

    it("fits every line on the screen it is written on", () => {
        for (const text of [...Object.values(TEXT), ...keyLines(false)]) {
            expect(textWidth(text, 1), text).toBeLessThanOrEqual(SCREEN.width);
        }
        expect(textWidth(TEXT.title, LAYOUT.titleScale)).toBeLessThanOrEqual(SCREEN.width);
        for (const heading of [TEXT.paused, TEXT.over, TEXT.restartAsk, `${TEXT.sector} 99`]) {
            expect(textWidth(heading, LAYOUT.headingScale), heading).toBeLessThanOrEqual(
                SCREEN.width,
            );
        }
        expect(textWidth(TEXT.victory, LAYOUT.victoryScale)).toBeLessThanOrEqual(SCREEN.width);
        expect(MASCOT.width).toBeLessThan(SCREEN.width);
    });
});

describe("layout", () => {
    it("fits the title's six lines of keys, the sound's last, above its best, the start above them", () => {
        const keys = keyLines(false);
        expect(keys).toHaveLength(6);
        expect(keys.at(-1)).toBe(TEXT.soundOff);
        const lastEnd = LAYOUT.keysY + (keys.length - 1) * LAYOUT.lineGap + GLYPH.height;
        expect(lastEnd).toBeLessThan(LAYOUT.bestY);
        expect(LAYOUT.startY + GLYPH.height).toBeLessThan(LAYOUT.keysY);
        expect(LAYOUT.parade.heroY + HERO.height).toBeLessThan(LAYOUT.startY);
    });

    it("fits the paused screen's lines of keys under its heading and how to go on, in its band, on screen", () => {
        const keys = keyLines(true);
        expect(keys).toEqual([
            TEXT.move,
            `${TEXT.fire}  ${TEXT.secondary}`,
            `${TEXT.shield}  ${TEXT.medkit}`,
            `${TEXT.switch}  ${TEXT.mode}`,
            `${TEXT.pause}  ${TEXT.restart}`,
            TEXT.soundOn,
        ]);
        const headingEnd = LAYOUT.headingY + GLYPH.height * LAYOUT.headingScale;
        const lastY = LAYOUT.pausedKeysY + (keys.length - 1) * LAYOUT.lineGap;
        const { top, bottom } = band(lastY);
        expect(headingEnd).toBeLessThan(LAYOUT.subheadingY);
        expect(LAYOUT.subheadingY + GLYPH.height).toBeLessThan(LAYOUT.pausedKeysY);
        expect(top).toBeGreaterThanOrEqual(HUD.height);
        expect(top).toBeLessThan(LAYOUT.headingY);
        expect(lastY + GLYPH.height).toBeLessThan(bottom);
        expect(bottom).toBeLessThanOrEqual(SCREEN.height);
    });

    it("fits the restart question under its heading, its answer under it, in its band", () => {
        const headingEnd = LAYOUT.headingY + GLYPH.height * LAYOUT.headingScale;
        const { top, bottom } = band(LAYOUT.answerY);
        expect(headingEnd).toBeLessThan(LAYOUT.subheadingY);
        expect(LAYOUT.subheadingY + GLYPH.height).toBeLessThan(LAYOUT.answerY);
        expect(top).toBeGreaterThanOrEqual(HUD.height);
        expect(bottom).toBeLessThanOrEqual(SCREEN.height);
    });

    it("draws the barrier's plate clear of the shield's box, a pixel between them", () => {
        // The box's right line is `shieldPad - 1` past the hero; the plate's ends start after it.
        expect(BARRIER.gap - BARRIER.curve).toBeGreaterThan(LAYOUT.shieldPad);
    });

    it("leaves the barrier's place in the HUD clear, between the tier and the middle's words", () => {
        const tierEnd = HUD.tierX + TOP_TIER * (HUD.tierBar + HUD.tierGap) - HUD.tierGap;
        const step = HUD.barrierBar + HUD.barrierGap;
        const first = HUD.barrierX + PICKUP.width + HUD.iconGap;
        const barrierEnd = first + BARRIER.hits * step - HUD.barrierGap;
        expect(HUD.barrierX).toBeGreaterThan(tierEnd);
        const guns = [
            TEXT.blaster,
            TEXT.slugGun,
            TEXT.pulseLaser,
            TEXT.flakCannon,
            TEXT.rippleGun,
            TEXT.arcCaster,
            TEXT.bounce,
            TEXT.pierce,
        ];
        for (const middle of [`${TEXT.sector} 99 ${TEXT.wave} 4/4`, TEXT.boss, ...guns]) {
            const left = Math.round(SCREEN.width / 2 - textWidth(middle, 1) / 2);
            expect(barrierEnd, middle).toBeLessThan(left);
            const right = left + textWidth(middle, 1);
            expect(right, middle).toBeLessThan(HUD.shieldX);
        }
    });

    it("fits the raised shield, the speed boost and rapid fire between the middle's words and the best", () => {
        const middle = `${TEXT.sector} 99 ${TEXT.wave} 4/4`;
        const middleEnd =
            Math.round(SCREEN.width / 2 - textWidth(middle, 1) / 2) + textWidth(middle, 1);
        const timerEnd = (x: number) => x + PICKUP.width + HUD.iconGap + HUD.timerBar;
        const stacks = stacksText(RAPID.most);
        const rapidEnd = HUD.rapidX + PICKUP.width + HUD.iconGap + textWidth(stacks, 1);
        const best = `${TEXT.best} ${scoreText(999999)}`;
        const bestStart = SCREEN.width - HUD.side - textWidth(best, 1);
        expect(middleEnd).toBeLessThan(HUD.shieldX);
        expect(timerEnd(HUD.shieldX)).toBeLessThan(HUD.boostX);
        expect(timerEnd(HUD.boostX)).toBeLessThan(HUD.rapidX);
        expect(rapidEnd + GLYPH.cell).toBeLessThan(bestStart);
    });

    it("fits the stock row on screen under the HUD, its slots apart with three of each kept", () => {
        const countEnd = (x: number, most: number) =>
            x + PICKUP.width + HUD.iconGap + textWidth(stacksText(most), 1);
        const superEnd = STOCK_ROW.superX + PICKUP.width + HUD.iconGap + HUD.timerBar;
        const wordsY = STOCK_ROW.iconY + HUD.top - HUD.iconY;
        const barY = STOCK_ROW.iconY + HUD.timerY - HUD.iconY;
        expect(STOCK_ROW.iconY).toBeGreaterThan(HUD.height);
        expect(STOCK_ROW.iconY + PICKUP.height).toBeLessThanOrEqual(SCREEN.height);
        expect(wordsY + GLYPH.height).toBeLessThanOrEqual(STOCK_ROW.iconY + PICKUP.height);
        expect(barY + HUD.barHeight).toBeLessThanOrEqual(STOCK_ROW.iconY + PICKUP.height);
        expect(STOCK_ROW.medkitsX).toBeGreaterThanOrEqual(0);
        expect(countEnd(STOCK_ROW.medkitsX, STOCK.medkits)).toBeLessThan(STOCK_ROW.shieldsX);
        expect(countEnd(STOCK_ROW.shieldsX, STOCK.shields)).toBeLessThan(STOCK_ROW.superX);
        expect(superEnd).toBeLessThan(SCREEN.width);
    });
});
