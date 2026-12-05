/**
 * The game's pixel art, as rows of characters and one palette, baked to canvases once.
 *
 * Each character of a row is one pixel, named in `PALETTE`; `.` is clear. Art in code means no
 * image files and nothing the window's policy could refuse. The Brood Mother is too large to draw
 * by hand pixel by pixel, so `broodMother()` paints her from shapes into the same rows, then
 * outlines her as the others are. The places in her shapes are art, as the rows are, so they
 * stay here and not in `tuning.ts`, which holds what plays.
 *
 * All the art is original: a trooper with a jet pack, and a swarm in the app's brood words.
 */

/** The colours, by the character that names them. `.` is clear and has none. */
export const PALETTE: Readonly<Record<string, string>> = {
    k: "#0b0d1a",
    w: "#f4f6fb",
    g: "#b8c4d6",
    s: "#5b6b82",
    b: "#4fc3f7",
    o: "#ff9a3c",
    y: "#ffe066",
    r: "#e04848",
    p: "#4a2160",
    m: "#9a44b0",
    l: "#d68ae6",
    G: "#8be04e",
    D: "#3f7d2a",
    t: "#5ce1e6",
    c: "#7a4e34",
    C: "#c78b5a",
};

/** The character for a clear pixel. */
export const CLEAR = ".";

/** A picture: rows of palette characters, all of one length. */
export type Sprite = readonly string[];

const HERO: Sprite = [
    "......kkkk......",
    ".....kggggk.....",
    "....kggbbbbk....",
    "....kgbwbbbk....",
    "....kggggggk....",
    "..kkkkggggkk....",
    ".ksssk.kgggk....",
    ".ksssskgggkkkkkk",
    ".ksssskggksssssk",
    ".ksssskgggkkkkkk",
    ".kkkkk.kgggk....",
    "......kggkggk...",
    ".....kggk.kggk..",
    ".....kssk..kssk.",
    ".....kkkk..kkkk.",
    "................",
];

const SKITTER_A: Sprite = [
    "...kkk..",
    "..kmmmk.",
    ".kwmmlmk",
    "kkmmmmmk",
    "ykmmmmk.",
    ".kkmmk..",
    "k.k.k.k.",
    ".k.k.k.k",
];

const SKITTER_B: Sprite = [...SKITTER_A.slice(0, 6), ".k.k.k.k", "k.k.k.k."];

const SPITTER: Sprite = [
    "....kkkk....",
    "..kkGGGGkk..",
    ".kGGDGGDGGk.",
    "krkGGGGGGGk.",
    "kGGGGGGGGGGk",
    ".kmmmmmmmmk.",
    "kmmlmmmmlmmk",
    ".kmmmmmmmmk.",
    "k.k.k..k.k.k",
    ".k...k..k...",
];

const CARAPACE: Sprite = [
    "......kkkkk.....",
    "....kkcCCCckk...",
    "...kcCCcccCCck..",
    "..kcCcccccccCck.",
    ".kkcccCcccCcccck",
    "kyrkccccccccccck",
    "yykcCCCCCCCCCCck",
    "kyrkccccccccccck",
    ".kkcccCcccCcccck",
    "..kcCcccccccCck.",
    "...kcCCcccCCck..",
    "....kkcCCCckk...",
    "....k.k.k.k.k...",
    "...k.k.k.k.k....",
];

const GLOB: Sprite = [".GG.", "GwGG", "GGGD", ".DD."];

const BOLT: Sprite = ["oyyyyw", "oyyyyw"];

const HEAL: Sprite = [
    ".kkkkkk.",
    "kwwrrwwk",
    "kwwrrwwk",
    "krrrrrrk",
    "krrrrrrk",
    "kwwrrwwk",
    "kwwrrwwk",
    ".kkkkkk.",
];

const WEAPON: Sprite = [
    ".kkkkkk.",
    "kyybbbbk",
    "kbyybbbk",
    "kbbyybbk",
    "kbbyybbk",
    "kbyybbbk",
    "kyybbbbk",
    ".kkkkkk.",
];

const SHIELD: Sprite = [
    ".kkkkkk.",
    "kttwwttk",
    "ktwttttk",
    "kttttttk",
    "kttttttk",
    ".kttttk.",
    "..kttk..",
    "...kk...",
];

const PIP: Sprite = ["rr.rr", "rrrrr", ".rrr.", "..r.."];

const PIP_EMPTY: Sprite = PIP.map((row) => row.replaceAll("r", "s"));

/** Every sprite, by name. */
export const SPRITES = {
    hero: HERO,
    skitterA: SKITTER_A,
    skitterB: SKITTER_B,
    spitter: SPITTER,
    carapace: CARAPACE,
    broodMother: broodMother(),
    glob: GLOB,
    bolt: BOLT,
    heal: HEAL,
    weapon: WEAPON,
    shield: SHIELD,
    pip: PIP,
    pipEmpty: PIP_EMPTY,
} as const;

/** A sprite's name. */
export type SpriteName = keyof typeof SPRITES;

/** The Brood Mother, 48×40, facing left: a head with eyes and mandibles before a great egg sac. */
export function broodMother(): Sprite {
    const width = 48;
    const height = 40;
    const grid = Array.from({ length: height }, () => Array.from({ length: width }, () => CLEAR));
    const paint = (x: number, y: number, colour: string) => {
        const row = grid[y];
        if (row && x >= 0 && x < width) {
            row[x] = colour;
        }
    };
    for (let y = 0; y < height; y += 1) {
        for (let x = 0; x < width; x += 1) {
            const colour = broodPixel(x, y);
            if (colour !== CLEAR) {
                paint(x, y, colour);
            }
        }
    }
    return outline(grid.map((row) => row.join("")));
}

/** The colour of the Brood Mother's pixel at (`x`, `y`), before her outline. */
function broodPixel(x: number, y: number): string {
    const sac = inEllipse(x, y, 31, 19.5, 15.5, 17.5);
    const head = inEllipse(x, y, 12, 19.5, 10.5, 10);
    if (isEye(x, y)) {
        return "r";
    }
    if (isMandible(x, y)) {
        return "y";
    }
    if (head) {
        return x < 4 && Math.abs(y - 19.5) < 1 ? "k" : headShade(x, y);
    }
    if (sac) {
        return sacShade(x, y);
    }
    return isLeg(x, y) ? "p" : CLEAR;
}

function headShade(x: number, y: number): string {
    return inEllipse(x, y, 10, 15.5, 6, 3) ? "m" : "p";
}

function sacShade(x: number, y: number): string {
    if (isEgg(x, y)) {
        return "G";
    }
    if ((x - 21) % 6 === 0) {
        return "p";
    }
    return inEllipse(x, y, 28, 11, 9, 5) ? "l" : "m";
}

function isEye(x: number, y: number): boolean {
    const eyes = [
        [5, 15],
        [5, 23],
        [9, 13],
        [9, 25],
    ] as const;
    return eyes.some(([ex, ey]) => (x === ex || x === ex + 1) && (y === ey || y === ey + 1));
}

function isMandible(x: number, y: number): boolean {
    const across = x >= 0 && x <= 3;
    return across && (y === 16 + Math.floor(x / 2) || y === 23 - Math.floor(x / 2));
}

function isEgg(x: number, y: number): boolean {
    const eggs = [
        [26, 24],
        [33, 28],
        [38, 20],
        [30, 17],
        [40, 29],
        [24, 30],
    ] as const;
    return eggs.some(([ex, ey]) => Math.abs(x - ex) + Math.abs(y - ey) <= 1);
}

function isLeg(x: number, y: number): boolean {
    const legs = [14, 20, 26];
    const far = Math.min(y, 39 - y);
    return far <= 6 && legs.some((leg) => x === leg - Math.floor(far / 2));
}

function inEllipse(x: number, y: number, cx: number, cy: number, rx: number, ry: number): boolean {
    const dx = (x + 0.5 - cx) / rx;
    const dy = (y + 0.5 - cy) / ry;
    return dx * dx + dy * dy <= 1;
}

/** `rows` with every clear pixel beside a coloured one turned to the outline colour. */
export function outline(rows: Sprite): Sprite {
    const at = (x: number, y: number) => rows[y]?.[x] ?? CLEAR;
    const beside = (x: number, y: number) =>
        [at(x - 1, y), at(x + 1, y), at(x, y - 1), at(x, y + 1)].some(
            (pixel) => pixel !== CLEAR && pixel !== "k",
        );
    return rows.map((row, y) =>
        Array.from(row, (pixel, x) => (pixel === CLEAR && beside(x, y) ? "k" : pixel)).join(""),
    );
}

/** A sprite's size. */
export function sizeOfSprite(sprite: Sprite): { width: number; height: number } {
    return { width: sprite[0]?.length ?? 0, height: sprite.length };
}

/**
 * Paints `sprite` into a new canvas, each pixel in its palette colour, or in `tint` for every
 * coloured pixel when given (a struck enemy's white flash).
 */
export function bake(sprite: Sprite, tint?: string): HTMLCanvasElement {
    const { width, height } = sizeOfSprite(sprite);
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext("2d");
    if (!context) {
        return canvas;
    }
    for (const [y, row] of sprite.entries()) {
        paintRow(context, row, y, tint);
    }
    return canvas;
}

function paintRow(
    context: CanvasRenderingContext2D,
    row: string,
    y: number,
    tint: string | undefined,
): void {
    for (let x = 0; x < row.length; x += 1) {
        const colour = PALETTE[row.charAt(x)];
        if (colour) {
            context.fillStyle = tint ?? colour;
            context.fillRect(x, y, 1, 1);
        }
    }
}

/** Every sprite baked, and a white copy of each for flashes. */
export interface Art {
    readonly plain: Readonly<Record<SpriteName, HTMLCanvasElement>>;
    readonly white: Readonly<Record<SpriteName, HTMLCanvasElement>>;
}

let baked: Art | null = null;

/** The art, baked on first use and kept for the app run. */
export function art(): Art {
    baked ??= {
        plain: bakeAll(),
        white: bakeAll(PALETTE.w),
    };
    return baked;
}

function bakeAll(tint?: string): Record<SpriteName, HTMLCanvasElement> {
    const names = Object.keys(SPRITES) as SpriteName[];
    return Object.fromEntries(names.map((name) => [name, bake(SPRITES[name], tint)])) as Record<
        SpriteName,
        HTMLCanvasElement
    >;
}
