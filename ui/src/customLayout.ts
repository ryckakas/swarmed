// The user's custom layout, turned into the stylesheet that draws it. Pure, so it can be tested.
//
// The core has checked every value before it gets here: numbers are within their ranges,
// colours are `#rrggbb`, a font's name holds nothing but letters, digits, spaces and hyphens.
// This file still writes only what it knows the form of, so that nothing else can reach the
// page by way of a layout.

import type {
    CustomLayout,
    Layout,
    LayoutColours,
    Settings,
    SidebarLevelName,
    StatusColourName,
} from "./api/types";

/** The layout whose stylesheet rules apply: for a custom layout, the one it starts from. */
export function drawnLayout(
    chosen: Pick<Settings, "layout"> | null,
    custom: CustomLayout | null,
): Exclude<Layout, "custom"> {
    const layout = chosen?.layout ?? "classic";
    if (layout !== "custom") {
        return layout;
    }
    return custom?.base ?? "classic";
}

/** The classic layout's steps of spacing, in pixels, which a custom layout scales. */
const SPACE_STEPS: [string, number][] = [
    ["1", 4],
    ["2", 8],
    ["3", 12],
    ["4", 16],
    ["6", 24],
    ["8", 40],
];

const UI_FONTS = '"Atkinson Hyperlegible Next Variable", system-ui, sans-serif';
const MONO_FONTS = '"Atkinson Hyperlegible Mono Variable", ui-monospace, monospace';

const HEX = /^#[0-9a-f]{6}$/i;
const FONT_NAME = /^[\p{L}\p{N} ._-]{1,60}$/u;

/** The sidebar's levels by the core's names, each with the name its tokens have in app.css. */
const LEVELS: [SidebarLevelName, string][] = [
    ["repository", "repository"],
    ["task", "task"],
    ["session", "session"],
    ["sub_agent", "sub-agent"],
];

/** What the status line's badges are coloured by, each read by app.css as `--status-<name>`. */
const STATUS_COLOURS: StatusColourName[] = [
    "colour",
    "background",
    "branch",
    "changes",
    "model",
    "context",
    "cost",
    "agent",
    "worktree",
    "duration",
    "tokens",
    "script_1",
    "script_2",
    "script_3",
    "script_4",
    "script_5",
];

/** How much of its own colour a tinted badge's background takes: what the core checks
 * (`TINT` in layouts.rs). */
const STATUS_TINT = "13%";

/** A size in pixels as the rem it is at the normal text size, so the text size setting scales it. */
function rem(pixels: number): string {
    return `${pixels / 16}rem`;
}

function numbered(value: number | undefined): value is number {
    return typeof value === "number" && Number.isFinite(value);
}

/** The declarations for the sizes, the spacing and the fonts. */
function measures(custom: CustomLayout): string[] {
    const lines: string[] = [];
    for (const step of ["xs", "sm", "md", "lg", "xl"] as const) {
        const pixels = custom.text?.[step];
        if (numbered(pixels)) {
            lines.push(`--text-${step}: ${rem(pixels)}`);
        }
    }
    if (numbered(custom.spacing)) {
        const factor = custom.spacing / 100;
        lines.push(
            ...SPACE_STEPS.map(
                ([name, pixels]) => `--space-${name}: ${Math.round(pixels * factor)}px`,
            ),
        );
    }
    if (numbered(custom.icons)) {
        lines.push(`--icon-zoom: ${custom.icons / 100}`, `--button-zoom: ${custom.icons / 100}`);
    }
    if (custom.status_line?.tinted === true) {
        lines.push(`--status-tint: ${STATUS_TINT}`);
    }
    lines.push(...heights(custom), ...fonts(custom), ...levelMeasures(custom));
    return lines;
}

function heights(custom: CustomLayout): string[] {
    const lines: string[] = [];
    if (numbered(custom.row_height)) {
        lines.push(`--row-min: ${custom.row_height}px`);
    }
    if (numbered(custom.control_height)) {
        lines.push(`--control-min: ${custom.control_height}px`);
    }
    if (numbered(custom.line_height)) {
        lines.push(`line-height: ${custom.line_height / 100}`);
    }
    return lines;
}

function fontName(value: unknown): value is string {
    return typeof value === "string" && FONT_NAME.test(value);
}

function fonts(custom: CustomLayout): string[] {
    const lines: string[] = [];
    if (fontName(custom.font)) {
        lines.push(`--font-ui: "${custom.font}", ${UI_FONTS}`);
    }
    if (fontName(custom.mono_font)) {
        lines.push(`--font-mono: "${custom.mono_font}", ${MONO_FONTS}`);
    }
    return lines;
}

/** The declarations for the size and weight of each level of the sidebar that sets them. */
function levelMeasures(custom: CustomLayout): string[] {
    const lines: string[] = [];
    for (const [name, token] of LEVELS) {
        const level = custom.sidebar?.[name];
        const size = level?.size;
        const weight = level?.weight;
        if (numbered(size)) {
            lines.push(`--sidebar-${token}-size: ${rem(size)}`);
        }
        if (numbered(weight) && Number.isInteger(weight)) {
            lines.push(`--sidebar-${token}-weight: ${weight}`);
        }
    }
    return lines;
}

/**
 * The declarations for the colours of one form of the app, each as the token of its name: the
 * palette's (`--dusk`, `--moss`), and the five that marks and highlights are named by
 * (`--green`, `--blue`, `--yellow`, `--red`, `--purple`), which app.css reads before the
 * palette's own, so that one value changes both.
 */
function colours(given: LayoutColours | undefined): string[] {
    return Object.entries(given ?? {})
        .filter(([name, value]) => /^[a-z]+$/.test(name) && hex(value))
        .map(([name, value]) => `--${name}: ${value}`);
}

function hex(value: unknown): value is string {
    return typeof value === "string" && HEX.test(value);
}

/** The declarations for the colours of the sidebar's levels in one form of the app. */
function levelColours(custom: CustomLayout, form: "dark" | "light"): string[] {
    const lines: string[] = [];
    for (const [name, token] of LEVELS) {
        const given = custom.sidebar?.[name]?.[form];
        for (const part of ["colour", "background"] as const) {
            const value = given?.[part];
            if (hex(value)) {
                lines.push(`--sidebar-${token}-${part}: ${value}`);
            }
        }
        if (name === "session") {
            lines.push(...sessionStates(given?.colour, given?.background));
        }
    }
    return lines;
}

/**
 * What a session's row is drawn on while it is pointed at, open or waiting, and what its
 * title is drawn in while unread, for a layout that gives sessions a background of their own.
 * The core checked the colour against that background alone, so these stay with the pair: the
 * background tinted a little with the colour, never the palette's own, which nothing checked
 * the colour against.
 */
function sessionStates(colour: unknown, background: unknown): string[] {
    if (!(hex(colour) && hex(background))) {
        return [];
    }
    const tinted = (share: number) => `color-mix(in srgb, ${colour} ${share}%, ${background})`;
    return [
        `--sidebar-session-pointed: ${tinted(6)}`,
        `--sidebar-session-open: ${tinted(12)}`,
        `--sidebar-session-unread: ${colour}`,
    ];
}

/** The declarations for the colours of the status line's badges in one form of the app. */
function statusColours(custom: CustomLayout, form: "dark" | "light"): string[] {
    const given = custom.status_line?.[form];
    return STATUS_COLOURS.flatMap((name) => {
        const value = given?.[name];
        return hex(value) ? [`--status-${name.replace("_", "-")}: ${value}`] : [];
    });
}

function rule(selector: string, lines: string[]): string {
    return lines.length === 0 ? "" : `${selector} { ${lines.join("; ")}; }\n`;
}

/**
 * The stylesheet of a custom layout. Its values sit on the body, under the root where the
 * palettes set theirs, and so take their place whichever palette is chosen. Dark colours apply
 * where the app is dark and light ones where it is light, as the palettes' own do.
 */
export function layoutCss(custom: CustomLayout): string {
    const body = ":root[data-custom] body";
    const dark = [
        ...colours(custom.dark),
        ...levelColours(custom, "dark"),
        ...statusColours(custom, "dark"),
    ];
    const light = [
        ...colours(custom.light),
        ...levelColours(custom, "light"),
        ...statusColours(custom, "light"),
    ];
    return [
        rule(body, measures(custom)),
        rule(':root[data-custom][data-theme="dark"] body', dark),
        rule(':root[data-custom][data-theme="light"] body', light),
        media("dark", rule(':root[data-custom]:not([data-theme="light"]) body', dark)),
        media("light", rule(':root[data-custom]:not([data-theme="dark"]) body', light)),
    ].join("");
}

function media(scheme: "dark" | "light", inner: string): string {
    return inner === "" ? "" : `@media (prefers-color-scheme: ${scheme}) { ${inner} }\n`;
}
