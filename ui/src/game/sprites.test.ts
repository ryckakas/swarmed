import { describe, expect, it } from "vitest";
import { FONT, GLYPH, hasGlyph, textWidth } from "./font";
import { CLEAR, PALETTE, SPRITES, sizeOfSprite } from "./sprites";
import { NUMBER_CHARACTERS, scoreText, TEXT } from "./text";
import {
    BOLT,
    BOSS,
    CARAPACE,
    GLOB,
    HERO,
    LAYOUT,
    MASCOT,
    PICKUP,
    SCREEN,
    SKITTER,
    SPITTER,
} from "./tuning";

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
            skitterA: SKITTER,
            skitterB: SKITTER,
            spitter: SPITTER,
            carapace: CARAPACE,
            broodMother: BOSS,
            glob: GLOB,
            bolt: BOLT,
            heal: PICKUP,
            weapon: PICKUP,
            shield: PICKUP,
        } as const;
        for (const [name, size] of Object.entries(expected)) {
            const sprite = SPRITES[name as keyof typeof expected];
            expect(sizeOfSprite(sprite), name).toEqual({ width: size.width, height: size.height });
        }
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
        const written = [...Object.values(TEXT), NUMBER_CHARACTERS, scoreText(1234567)].join("");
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
