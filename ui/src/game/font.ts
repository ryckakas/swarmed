/**
 * The game's 3×5 bitmap font, as rows of `#`, and drawing text with it.
 *
 * Only capitals, digits and the few signs the screens use are drawn; `text.ts` holds every word
 * the screens write, and a test holds the two together. Glyphs are 3 wide, but for M and W: in
 * three columns they read as H, which made the title say "SHARMED", so they take five. Each
 * colour used is baked once into a strip of glyphs, one cell each, then text is copied from the
 * strip, scaled up without smoothing.
 */

/** A glyph's height, the widest one's width (a strip's cell) and the gap after each. */
export const GLYPH = { height: 5, cell: 5, gap: 1 } as const;

/** Every glyph, by its character. */
export const FONT: Readonly<Record<string, readonly string[]>> = {
    A: [".#.", "#.#", "###", "#.#", "#.#"],
    B: ["##.", "#.#", "##.", "#.#", "##."],
    C: [".##", "#..", "#..", "#..", ".##"],
    D: ["##.", "#.#", "#.#", "#.#", "##."],
    E: ["###", "#..", "##.", "#..", "###"],
    F: ["###", "#..", "##.", "#..", "#.."],
    G: [".##", "#..", "#.#", "#.#", ".##"],
    H: ["#.#", "#.#", "###", "#.#", "#.#"],
    I: ["###", ".#.", ".#.", ".#.", "###"],
    J: ["..#", "..#", "..#", "#.#", ".#."],
    K: ["#.#", "#.#", "##.", "#.#", "#.#"],
    L: ["#..", "#..", "#..", "#..", "###"],
    M: ["#...#", "##.##", "#.#.#", "#...#", "#...#"],
    N: ["##.", "#.#", "#.#", "#.#", "#.#"],
    O: [".#.", "#.#", "#.#", "#.#", ".#."],
    P: ["##.", "#.#", "##.", "#..", "#.."],
    Q: [".#.", "#.#", "#.#", "###", ".##"],
    R: ["##.", "#.#", "##.", "#.#", "#.#"],
    S: [".##", "#..", ".#.", "..#", "##."],
    T: ["###", ".#.", ".#.", ".#.", ".#."],
    U: ["#.#", "#.#", "#.#", "#.#", "###"],
    V: ["#.#", "#.#", "#.#", "#.#", ".#."],
    W: ["#...#", "#...#", "#.#.#", "#.#.#", ".#.#."],
    X: ["#.#", "#.#", ".#.", "#.#", "#.#"],
    Y: ["#.#", "#.#", ".#.", ".#.", ".#."],
    Z: ["###", "..#", ".#.", "#..", "###"],
    "0": ["###", "#.#", "#.#", "#.#", "###"],
    "1": [".#.", "##.", ".#.", ".#.", "###"],
    "2": ["##.", "..#", ".#.", "#..", "###"],
    "3": ["##.", "..#", ".#.", "..#", "##."],
    "4": ["#.#", "#.#", "###", "..#", "..#"],
    "5": ["###", "#..", "##.", "..#", "##."],
    "6": [".##", "#..", "###", "#.#", "###"],
    "7": ["###", "..#", ".#.", ".#.", ".#."],
    "8": ["###", "#.#", "###", "#.#", "###"],
    "9": ["###", "#.#", "###", "..#", "##."],
    " ": ["...", "...", "...", "...", "..."],
    ":": ["...", ".#.", "...", ".#.", "..."],
    ".": ["...", "...", "...", "...", ".#."],
    ",": ["...", "...", "...", ".#.", "#.."],
    "-": ["...", "...", "###", "...", "..."],
    "!": [".#.", ".#.", ".#.", "...", ".#."],
    "?": ["##.", "..#", ".#.", "...", ".#."],
    "'": [".#.", ".#.", "...", "...", "..."],
    "/": ["..#", "..#", ".#.", "#..", "#.."],
    "+": ["...", ".#.", "###", ".#.", "..."],
};

const CHARACTERS = Object.keys(FONT);

/** Whether the font draws `character`. */
export function hasGlyph(character: string): boolean {
    return Object.hasOwn(FONT, character);
}

/** How wide `character`'s glyph is, in font pixels; 0 for one the font does not draw. */
export function glyphWidth(character: string): number {
    return hasGlyph(character) ? (FONT[character]?.[0]?.length ?? 0) : 0;
}

/** How wide `text` is at `scale`, without the gap after its last glyph. */
export function textWidth(text: string, scale: number): number {
    const widths = Array.from(text, (character) => glyphWidth(character) + GLYPH.gap);
    const total = widths.reduce((sum, width) => sum + width, 0);
    return Math.max(0, total - GLYPH.gap) * scale;
}

const strips = new Map<string, HTMLCanvasElement>();

/** Every glyph in `colour`, side by side in the order of `FONT`, baked on first use. */
function stripIn(colour: string): HTMLCanvasElement {
    const kept = strips.get(colour);
    if (kept) {
        return kept;
    }
    const canvas = document.createElement("canvas");
    canvas.width = CHARACTERS.length * GLYPH.cell;
    canvas.height = GLYPH.height;
    const context = canvas.getContext("2d");
    if (context) {
        context.fillStyle = colour;
        for (const [index, character] of CHARACTERS.entries()) {
            paintGlyph(context, FONT[character] ?? [], index * GLYPH.cell);
        }
    }
    strips.set(colour, canvas);
    return canvas;
}

function paintGlyph(context: CanvasRenderingContext2D, rows: readonly string[], left: number) {
    for (const [y, row] of rows.entries()) {
        for (let x = 0; x < row.length; x += 1) {
            if (row.charAt(x) === "#") {
                context.fillRect(left + x, y, 1, 1);
            }
        }
    }
}

/** How text is placed: its left edge, middle or right edge at `x`. */
export type Align = "left" | "centre" | "right";

/** Writes `text` at (`x`, `y`), its top at `y`, in `colour` at a whole `scale`. */
export function writeText(
    context: CanvasRenderingContext2D,
    text: string,
    place: { x: number; y: number; colour: string; scale?: number; align?: Align },
): void {
    const scale = place.scale ?? 1;
    const width = textWidth(text, scale);
    const offset = { left: 0, centre: width / 2, right: width }[place.align ?? "left"];
    const strip = stripIn(place.colour);
    let left = Math.round(place.x - offset);
    for (const character of text) {
        const glyph = CHARACTERS.indexOf(character);
        const width = glyphWidth(character);
        if (glyph >= 0) {
            context.drawImage(
                strip,
                glyph * GLYPH.cell,
                0,
                width,
                GLYPH.height,
                left,
                Math.round(place.y),
                width * scale,
                GLYPH.height * scale,
            );
        }
        left += (width + GLYPH.gap) * scale;
    }
}
