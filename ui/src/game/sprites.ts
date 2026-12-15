/**
 * The game's pixel art, as rows of characters and one palette, baked to canvases once.
 *
 * Each character of a row is one pixel, named in `PALETTE`; `.` is clear. Art in code means no
 * image files and nothing the window's policy could refuse. The Brood Mother, the husks and the
 * mists are too large or too many to draw by hand pixel by pixel, so `broodMother()`, `husk()` and
 * `mist()` paint them from shapes into the same rows, and outline the first two as the others are;
 * a mist has no outline, only a dithered rim. The places in their shapes are art, as the rows are,
 * so they stay here and not in `tuning.ts`, which holds what plays.
 *
 * A unit's resilience rank is its colour: rank 0 shows its kind's own, and each rank up repaints
 * its body (`BODY`), keeping each pixel's lightness, in the rank's colour (`RANK_COLOURS`): blue,
 * gold, red, then magenta. Outlines, eyes and teeth keep theirs, so every kind still reads as
 * itself. Each rank is baked once, as a sheet of its own.
 *
 * The trooper is drawn once for each gun it may hold, the rest of it the same (`armed`), so the
 * gun in its hands shows which it holds; the disk launcher once for each of its modes, with that
 * mode's disk loaded, amber to bounce and sky blue to pierce. Each gun has its power-up's picture,
 * named as the gun, and each kind of bolt its own sprite, named as the kind. A disk in flight has
 * two of its mode's, drawn in turn so it spins: a round amber disk, turning its glints, to bounce,
 * and a sky blue star of four blades, turning between a cross and a saltire, to pierce.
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
    a: "#e8a33c",
    A: "#9c5d1a",
    f: "#2b3354",
    F: "#3b4570",
};

/** The palette characters a rank repaints: a unit's body, never its outline, eyes or teeth. */
export const BODY = "mlpGDcCaA";

/** A rank's colour: the hue (degrees) and saturation (0 to 1) its body is repainted in. */
export interface RankColour {
    readonly hue: number;
    readonly saturation: number;
}

/**
 * Each resilience rank's colour, from rank 0, the kinds' own: blue, gold, red, then magenta. None
 * is grey, which is the husks' alone, so an obstacle never reads as one of the swarm.
 */
export const RANK_COLOURS: readonly (RankColour | null)[] = [
    null,
    { hue: 210, saturation: 0.72 },
    { hue: 44, saturation: 0.92 },
    { hue: 356, saturation: 0.8 },
    { hue: 318, saturation: 0.85 },
];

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

/**
 * The trooper holding another gun: the blaster's rows 6 to 10 with `gun` in place of columns 9 to
 * 15, the rifle, so only the gun changes.
 */
function armed(gun: Sprite): Sprite {
    return HERO.map((row, y) => {
        const part = gun[y - 6];
        return part === undefined ? row : row.slice(0, 9) + part;
    });
}

/** The slug gun: a thick barrel, a copper band at its breech. */
const HERO_SLUG_GUN = armed(["ggkkkkk", "gkCsssk", "kkCsssk", "gkCsssk", "ggkkkkk"]);

/** The pulse laser: a slim barrel ending in a ringed emitter, cyan and white. */
const HERO_PULSE_LASER = armed(["ggk..k.", "gkkkktk", "kssstwk", "gkkkktk", "ggk..k."]);

/** The flak cannon: a short barrel flaring into a wide red mouth. */
const HERO_FLAK_CANNON = armed(["ggk.kkk", "gkkkrrk", "ksssrkk", "gkkkrrk", "ggk.kkk"]);

/** The ripple gun: two green prongs, a gap between them. */
const HERO_RIPPLE_GUN = armed(["ggkkkk.", "gkGGGGk", "kskkkk.", "gkGGGGk", "ggkkkk."]);

/** The arc caster: a rod tipped with a violet orb. */
const HERO_ARC_CASTER = armed(["ggk.kk.", "gkkkllk", "ksskwlk", "gkkkllk", "ggk.kk."]);

/**
 * The disk launcher, loaded to bounce: a short grey launcher, an amber disk standing taller than
 * its barrel at the front, a white hub in its middle.
 */
const HERO_DISK_BOUNCE = armed(["ggk.kak", "gkkkaAa", "ksssawa", "gkkkAAa", "ggk.kak"]);

/** The disk launcher, loaded to pierce: the same, its disk sky blue. */
const HERO_DISK_PIERCE = armed(["ggk.kbk", "gkkkbFb", "ksssbwb", "gkkkFFb", "ggk.kbk"]);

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

const MITE_A: Sprite = ["..gg..", ".kllk.", "kwmmlk", ".kmmk.", "..kk.."];

const MITE_B: Sprite = ["......", ".kllk.", "kwmmlk", ".kmmk.", "..gg.."];

const STINGER: Sprite = [
    "......gg.gg.",
    ".......ggg..",
    "...kkkkkkkk.",
    "..kraaAaAaAk",
    "wwkaaaAaAaAk",
    "..kkaaAaAaAk",
    "...kkkkkkkk.",
    "....k.k.k...",
];

const HATCHER: Sprite = [
    "....kkkkkk....",
    "..kkmmmmmmkk..",
    ".kmmllmmmmmmk.",
    ".kmlllmmGmmmk.",
    "kmmllmmGGGmmmk",
    "kmmlmmmmGmmGmk",
    "kmGmmmmmmmGGGk",
    "kGGGmmGmmmmGmk",
    "kmGmmGGGmmmmmk",
    "kmmmmmGmmmGmmk",
    ".kmmmmmmmGGGk.",
    ".kpmmmmmmmGpk.",
    "..kkppmmppkk..",
    "....kkkkkk....",
];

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

/** A slug: copper, lit above, its nose white hot. */
const SLUG: Sprite = ["aCCCw.", "CCCCww", "AAAAww", "AAAAw."];

/** A flak shell: a red ball with a glint. */
const SHELL: Sprite = [".rr.", "rwyr", "ryrr", ".rr."];

/** A shard of a burst shell. */
const SHARD: Sprite = ["wy", "yo"];

/** A ripple: a bright green dash, white at its head, with no dark rim as acid has. */
const RIPPLE: Sprite = ["GGw.", "GGww", "GGw."];

const ROCKET: Sprite = [".gggr.", "ogggrr", ".gggr."];

/** A bounce disk: round and amber, a white hub, its glints on one diagonal. */
const DISK_BOUNCE_A: Sprite = [".yaaA.", "yaaaAA", "aawwaa", "aawwaa", "AAaaay", ".Aaay."];

/** A bounce disk a quarter turned: its glints on the other diagonal. */
const DISK_BOUNCE_B: Sprite = [".Aaay.", "AAaaay", "aawwaa", "aawwaa", "yaaaAA", ".yaaA."];

/** A pierce disk: four sky blue blades about a white hub, as a cross, their tips cyan. */
const DISK_PIERCE_A: Sprite = ["..tb..", "..bb..", "tbwwbb", "bbwwbt", "..bb..", "..bt.."];

/** A pierce disk an eighth turned: its blades as a saltire. */
const DISK_PIERCE_B: Sprite = ["tb..bt", "bb..bb", "..ww..", "..ww..", "bb..bb", "tb..bt"];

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

/** The barrier: its plate as the hero wears it, three segments bowed out, one for each hit. */
const BARRIER: Sprite = [
    ".kkkkkk.",
    "kssbwssk",
    "kssssssk",
    "ksssbwsk",
    "ksssbwsk",
    "kssssssk",
    "kssbwssk",
    ".kkkkkk.",
];

const SPEED: Sprite = [
    ".kkkkkk.",
    "kwoowook",
    "kowoowok",
    "koowoowk",
    "koowoowk",
    "kowoowok",
    "kwoowook",
    ".kkkkkk.",
];

/** Rapid fire: bolts as the volley's, in a staggered stream, one close behind another. */
const RAPID: Sprite = [
    ".kkkkkk.",
    "koywfffk",
    "kfffoywk",
    "koywfffk",
    "kfffoywk",
    "koywfffk",
    "kfffoywk",
    ".kkkkkk.",
];

/** The slug gun: a slug, copper with a grey nose. */
const SLUG_GUN: Sprite = [
    ".kkkkkk.",
    "kffffffk",
    "kfCCCgfk",
    "kCCCCggk",
    "kAAAAggk",
    "kfAAAgfk",
    "kffffffk",
    ".kkkkkk.",
];

/** The pulse laser: three cyan lines, white where they start. */
const PULSE_LASER: Sprite = [
    ".kkkkkk.",
    "kwwttttk",
    "kffffffk",
    "kwwttttk",
    "kffffffk",
    "kwwttttk",
    "kffffffk",
    ".kkkkkk.",
];

/** The flak cannon: a shell bursting, red and yellow round a white core. */
const FLAK_CANNON: Sprite = [
    ".kkkkkk.",
    "kyfrrfyk",
    "kfyrryfk",
    "krrwwrrk",
    "krrwwrrk",
    "kfyrryfk",
    "kyfrrfyk",
    ".kkkkkk.",
];

/** The ripple gun: two green waves weaving about each other. */
const RIPPLE_GUN: Sprite = [
    ".kkkkkk.",
    "kffffffk",
    "kGfDfGfk",
    "kfGfGfGk",
    "kDfGfDfk",
    "kffffffk",
    "kffffffk",
    ".kkkkkk.",
];

/** The arc caster: a violet bolt of lightning. */
const ARC_CASTER: Sprite = [
    ".kkkkkk.",
    "kfffllfk",
    "kffllffk",
    "kflwwlfk",
    "kfffllfk",
    "kffllffk",
    "kfllfffk",
    ".kkkkkk.",
];

/** The disk launcher: a disk, half amber and half sky blue for its two modes, a white hub. */
const DISK_LAUNCHER: Sprite = [
    ".kkkkkk.",
    "kfaabbfk",
    "kaaabbbk",
    "kaawwbbk",
    "kAawwbFk",
    "kAAabFFk",
    "kfAAFFfk",
    ".kkkkkk.",
];

const BEAM: Sprite = [
    ".kkkkkk.",
    "kssssssk",
    "kssssssk",
    "krrrrrrk",
    "kwwwwwwk",
    "krrrrrrk",
    "kssssssk",
    ".kkkkkk.",
];

const ROCKETS: Sprite = [
    ".kkkkkk.",
    "kssssssk",
    "kssssssk",
    "ksgggrsk",
    "kogggrrk",
    "ksgggrsk",
    "kssssssk",
    ".kkkkkk.",
];

const PIP: Sprite = ["rr.rr", "rrrrr", ".rrr.", "..r.."];

const PIP_EMPTY: Sprite = PIP.map((row) => row.replaceAll("r", "s"));

/**
 * A mist's puffs (`mist()`), declared before the sprites are painted: centre and radii, as shares
 * of its width and height.
 */
const PUFFS = [
    [0.28, 0.6, 0.28, 0.38],
    [0.52, 0.42, 0.32, 0.4],
    [0.76, 0.6, 0.24, 0.36],
] as const;

/** Where a mist's dithered rim begins, by depth into its nearest puff. */
const MIST_RIM = 0.72;

/** Every sprite, by name. */
export const SPRITES = {
    hero: HERO,
    heroSlugGun: HERO_SLUG_GUN,
    heroPulseLaser: HERO_PULSE_LASER,
    heroFlakCannon: HERO_FLAK_CANNON,
    heroRippleGun: HERO_RIPPLE_GUN,
    heroArcCaster: HERO_ARC_CASTER,
    heroDiskBounce: HERO_DISK_BOUNCE,
    heroDiskPierce: HERO_DISK_PIERCE,
    miteA: MITE_A,
    miteB: MITE_B,
    skitterA: SKITTER_A,
    skitterB: SKITTER_B,
    spitter: SPITTER,
    carapace: CARAPACE,
    stinger: STINGER,
    hatcher: HATCHER,
    broodMother: broodMother(),
    huskSmall: husk(12, 10),
    huskLarge: husk(20, 16),
    mistSmall: mist(56, 36),
    mistLarge: mist(84, 52),
    glob: GLOB,
    bolt: BOLT,
    slug: SLUG,
    shell: SHELL,
    shard: SHARD,
    ripple: RIPPLE,
    rocket: ROCKET,
    diskBounceA: DISK_BOUNCE_A,
    diskBounceB: DISK_BOUNCE_B,
    diskPierceA: DISK_PIERCE_A,
    diskPierceB: DISK_PIERCE_B,
    heal: HEAL,
    weapon: WEAPON,
    shield: SHIELD,
    barrier: BARRIER,
    speed: SPEED,
    rapid: RAPID,
    slugGun: SLUG_GUN,
    pulseLaser: PULSE_LASER,
    flakCannon: FLAK_CANNON,
    rippleGun: RIPPLE_GUN,
    arcCaster: ARC_CASTER,
    diskLauncher: DISK_LAUNCHER,
    beam: BEAM,
    rockets: ROCKETS,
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

/**
 * A husk, `width`×`height`: a lumpy grey shell, lit from the top left, pitted with the dark
 * cells of the hive it was.
 */
export function husk(width: number, height: number): Sprite {
    const rows = Array.from({ length: height }, (_, y) =>
        Array.from({ length: width }, (_, x) => huskPixel(x, y, width, height)).join(""),
    );
    return outline(rows);
}

function huskPixel(x: number, y: number, width: number, height: number): string {
    const rx = width / 2 - 1;
    const ry = height / 2 - 1;
    const dx = (x + 0.5 - width / 2) / rx;
    const dy = (y + 0.5 - height / 2) / ry;
    // Lumps: the edge comes in by up to a seventh, three times round.
    const edge = 1 - (Math.sin(3 * Math.atan2(dy, dx) + 1) + 1) / 14;
    if (dx * dx + dy * dy > edge * edge) {
        return CLEAR;
    }
    const row = Math.floor(y / 4);
    if (y % 4 >= 2 && (x + (row % 2) * 3) % 6 < 2) {
        return "k";
    }
    return dx + dy < -0.6 ? "g" : "s";
}

/**
 * A mist, `width`×`height`: three overlapping puffs of fog, each lit on its rounded top, the rim
 * dithered so it thins out at the edge rather than ending in a line.
 */
export function mist(width: number, height: number): Sprite {
    return Array.from({ length: height }, (_, y) =>
        Array.from({ length: width }, (_, x) => mistPixel(x, y, width, height)).join(""),
    );
}

function mistPixel(x: number, y: number, width: number, height: number): string {
    const depth = mistDepth(x, y, width, height);
    if (depth > 1) {
        return CLEAR;
    }
    if (depth > MIST_RIM) {
        return (x + y) % 2 === 0 ? "f" : CLEAR;
    }
    // Lit along its top: the body's edge is a little way above.
    const above = mistDepth(x, y - Math.round(height * 0.18), width, height);
    return above > MIST_RIM ? "F" : "f";
}

/** How deep (`x`, `y`) is in a mist's nearest puff: 0 at a puff's centre, 1 at its edge. */
function mistDepth(x: number, y: number, width: number, height: number): number {
    const u = (x + 0.5) / width;
    const v = (y + 0.5) / height;
    return Math.min(
        ...PUFFS.map(([cx, cy, rx, ry]) => ((u - cx) / rx) ** 2 + ((v - cy) / ry) ** 2),
    );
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

/** The palette of rank `rank`: its body repainted in the rank's colour, the rest as it is. */
export function rankPalette(rank: number): Readonly<Record<string, string>> {
    const colour = RANK_COLOURS[rank] ?? null;
    if (!colour) {
        return PALETTE;
    }
    return Object.fromEntries(
        Object.entries(PALETTE).map(([name, hex]) => [
            name,
            BODY.includes(name) ? recolour(hex, colour) : hex,
        ]),
    );
}

/** `hex` (`#rrggbb`) with its lightness kept, in the hue and saturation of `colour`. */
export function recolour(hex: string, colour: RankColour): string {
    const [r, g, b] = [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16) / 255);
    const lightness = (Math.max(r ?? 0, g ?? 0, b ?? 0) + Math.min(r ?? 0, g ?? 0, b ?? 0)) / 2;
    const reach = colour.saturation * Math.min(lightness, 1 - lightness);
    const channel = (n: number) => {
        const k = (n + colour.hue / 30) % 12;
        const value = lightness - reach * Math.max(-1, Math.min(k - 3, 9 - k, 1));
        return Math.round(value * 255)
            .toString(16)
            .padStart(2, "0");
    };
    return `#${channel(0)}${channel(8)}${channel(4)}`;
}

/** Every palette character in white, for a struck enemy's flash. */
const WHITE: Readonly<Record<string, string>> = Object.fromEntries(
    Object.keys(PALETTE).map((name) => [name, PALETTE.w ?? "#ffffff"]),
);

/** Paints `sprite` into a new canvas, each pixel in its colour in `palette`. */
export function bake(
    sprite: Sprite,
    palette: Readonly<Record<string, string>> = PALETTE,
): HTMLCanvasElement {
    const { width, height } = sizeOfSprite(sprite);
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext("2d");
    if (!context) {
        return canvas;
    }
    for (const [y, row] of sprite.entries()) {
        paintRow(context, row, y, palette);
    }
    return canvas;
}

function paintRow(
    context: CanvasRenderingContext2D,
    row: string,
    y: number,
    palette: Readonly<Record<string, string>>,
): void {
    for (let x = 0; x < row.length; x += 1) {
        const colour = palette[row.charAt(x)];
        if (colour) {
            context.fillStyle = colour;
            context.fillRect(x, y, 1, 1);
        }
    }
}

/** Every sprite baked once. */
export type Sheet = Readonly<Record<SpriteName, HTMLCanvasElement>>;

/** Every sprite baked: as drawn, in white for flashes, and in each rank's colours. */
export interface Art {
    readonly plain: Sheet;
    readonly white: Sheet;
    /** By rank, from 0: `ranks[0]` is `plain`. */
    readonly ranks: readonly Sheet[];
}

let baked: Art | null = null;

/** The art, baked on first use and kept for the app run. */
export function art(): Art {
    if (!baked) {
        const plain = bakeAll(PALETTE);
        const ranks = RANK_COLOURS.map((colour, rank) =>
            colour ? bakeAll(rankPalette(rank)) : plain,
        );
        baked = { plain, white: bakeAll(WHITE), ranks };
    }
    return baked;
}

/** The sheet a unit of `rank` is drawn from. */
export function sheetOf(pictures: Art, rank: number): Sheet {
    return pictures.ranks[rank] ?? pictures.plain;
}

function bakeAll(palette: Readonly<Record<string, string>>): Sheet {
    const names = Object.keys(SPRITES) as SpriteName[];
    return Object.fromEntries(names.map((name) => [name, bake(SPRITES[name], palette)])) as Sheet;
}
