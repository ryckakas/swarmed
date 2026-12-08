import { describe, expect, it } from "vitest";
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
    ROCKET,
    SCREEN,
    SKITTER,
    SPITTER,
    STINGER,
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
            rocket: ROCKET,
            heal: PICKUP,
            weapon: PICKUP,
            shield: PICKUP,
            barrier: PICKUP,
            speed: PICKUP,
            rapid: PICKUP,
            beam: PICKUP,
            rockets: PICKUP,
        } as const;
        for (const [name, size] of Object.entries(expected)) {
            const sprite = SPRITES[name as keyof typeof expected];
            expect(sizeOfSprite(sprite), name).toEqual({ width: size.width, height: size.height });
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
        ].join("");
        const missing = Array.from(new Set(written)).filter((character) => !hasGlyph(character));
        expect(missing).toEqual([]);
    });

    it("fits every line on the screen it is written on", () => {
        for (const text of Object.values(TEXT)) {
            expect(textWidth(text, 1), text).toBeLessThanOrEqual(SCREEN.width);
        }
        expect(textWidth(TEXT.title, LAYOUT.titleScale)).toBeLessThanOrEqual(SCREEN.width);
        for (const heading of [TEXT.paused, TEXT.over, `${TEXT.sector} 99`]) {
            expect(textWidth(heading, LAYOUT.headingScale), heading).toBeLessThanOrEqual(
                SCREEN.width,
            );
        }
        expect(textWidth(TEXT.victory, LAYOUT.victoryScale)).toBeLessThanOrEqual(SCREEN.width);
        expect(MASCOT.width).toBeLessThan(SCREEN.width);
    });
});

describe("layout", () => {
    it("fits the title's lines of keys, the sound's last, above its best", () => {
        const keys = [TEXT.move, TEXT.fire, TEXT.pause, TEXT.soundOff];
        const lastEnd = LAYOUT.keysY + (keys.length - 1) * LAYOUT.lineGap + GLYPH.height;
        expect(lastEnd).toBeLessThan(LAYOUT.bestY);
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
        for (const middle of [`${TEXT.sector} 99 ${TEXT.wave} 4/4`, TEXT.boss]) {
            const left = Math.round(SCREEN.width / 2 - textWidth(middle, 1) / 2);
            expect(barrierEnd, middle).toBeLessThan(left);
        }
    });

    it("fits the super weapon, the speed boost and rapid fire between the middle's words and the best", () => {
        const middle = `${TEXT.sector} 99 ${TEXT.wave} 4/4`;
        const middleEnd =
            Math.round(SCREEN.width / 2 - textWidth(middle, 1) / 2) + textWidth(middle, 1);
        const timerEnd = (x: number) => x + PICKUP.width + HUD.iconGap + HUD.timerBar;
        const stacks = stacksText(RAPID.most);
        const rapidEnd = HUD.rapidX + PICKUP.width + HUD.iconGap + textWidth(stacks, 1);
        const best = `${TEXT.best} ${scoreText(999999)}`;
        const bestStart = SCREEN.width - HUD.side - textWidth(best, 1);
        expect(middleEnd).toBeLessThan(HUD.superX);
        expect(timerEnd(HUD.superX)).toBeLessThan(HUD.boostX);
        expect(timerEnd(HUD.boostX)).toBeLessThan(HUD.rapidX);
        expect(rapidEnd + GLYPH.cell).toBeLessThan(bestStart);
    });
});
