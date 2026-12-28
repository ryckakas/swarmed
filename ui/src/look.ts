import type { CustomLayout, Layout, Settings, Style, Stylesheet, Theme } from "./api/types";
import {
    type Appearance,
    DEFAULT_LAYOUT,
    DEFAULT_PALETTE,
    DEFAULT_STYLE,
    PALETTES,
    STYLES,
} from "./appearance";

// The user's look: the theme, the palette, the icons and words, the layout with the user's own, the
// text size and the user's own stylesheet. The host says it, and a page in the phone app stands before
// the link to the host does. So the app keeps the look for the host's next page, as text that only
// pages write and read (`keptLook.ts`).
//
// - What a kept look says counts only until the host has said the same part itself: the settings, the
//   custom layout and the stylesheet, each by its own, whatever became of the other two. That there is
//   none counts as said, so what the user took away goes from the screen as well.
// - What the app keeps next is the host's word alone, once it has said all three. A start whose reads
//   fail half way leaves the kept look as it is, rather than put a mix in its place.
// - The kept look is a thing of its own in the store, and never put among the settings: those are
//   written back to the host as a whole when one of them changes.
// - Whoever draws by any of it asks here (`styleOf` and the others), and never the settings alone.
// - The page that reads a look may be older or newer than the one that wrote it, and the text has
//   lain on a disk. So it is read field by field, and nothing in it stops a page: what is not known
//   is the default.
// - Nothing else of the host's settings is in the text. It lies on the phone, where only what a page
//   is drawn with has any use.

/** The user's look, all of it. */
export interface Look extends Appearance {
    custom_layout: CustomLayout | null;
    /** What is applied of the user's own stylesheet; `null` where that was too long to be kept. */
    stylesheet: string | null;
}

/**
 * The most a look has as text, in UTF-16 units: as much as a piece of a body, so that the app reads
 * the message it goes in.
 */
export const LONGEST_LOOK = 256 * 1024;

/**
 * `look` as the app keeps it. One that is too long goes without the stylesheet, which is all that can
 * make it so: a custom layout has at most 20,000 bytes (`layouts.rs`).
 */
export function lookText(look: Look): string {
    const { theme, palette, style, layout, text_scale, custom_layout, stylesheet } = look;
    const named = { theme, palette, style, layout, text_scale, custom_layout };
    const text = JSON.stringify({ ...named, stylesheet });
    return text.length > LONGEST_LOOK ? JSON.stringify({ ...named, stylesheet: null }) : text;
}

const THEMES: readonly Theme[] = ["system", "dark", "light"];
const LAYOUTS: readonly Layout[] = ["classic", "senior", "custom"];
const NORMAL_SCALE = 100;

/** The look kept as `text`; `null` where that is no look at all. */
export function readLook(text: string): Look | null {
    const kept = parsed(text);
    if (kept === null) {
        return null;
    }
    const { text_scale, stylesheet } = kept;
    return {
        theme: known(THEMES, kept.theme, "system"),
        palette: known(
            PALETTES.map(([palette]) => palette),
            kept.palette,
            DEFAULT_PALETTE,
        ),
        style: known(
            STYLES.map(([style]) => style),
            kept.style,
            DEFAULT_STYLE,
        ),
        layout: known(LAYOUTS, kept.layout, DEFAULT_LAYOUT),
        text_scale: typeof text_scale === "number" ? text_scale : NORMAL_SCALE,
        custom_layout: customLayoutIn(kept.custom_layout),
        stylesheet: typeof stylesheet === "string" ? stylesheet : null,
    };
}

function known<T>(all: readonly T[], value: unknown, otherwise: T): T {
    return all.find((one) => one === value) ?? otherwise;
}

/** Its values are looked at one by one as it is drawn (`layoutCss`), as those from the host are. */
function customLayoutIn(value: unknown): CustomLayout | null {
    const base = isObject(value) ? value.base : null;
    return base === "classic" || base === "senior" ? (value as CustomLayout) : null;
}

function parsed(text: string): Record<string, unknown> | null {
    try {
        const value: unknown = JSON.parse(text);
        return isObject(value) ? value : null;
    } catch {
        return null;
    }
}

function isObject(value: unknown): value is Record<string, unknown> {
    return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** What a window holds of the user's look (`store.ts`). */
export interface LookHeld {
    settings: Settings | null;
    customLayout: CustomLayout | null;
    /** Whether the custom layout was read: there may be none. */
    layoutRead: boolean;
    stylesheet: Stylesheet | null;
    /** What the phone app kept, until the host has said all of it. */
    look: Look | null;
}

/** What the window is drawn in; `null` for the defaults, where nothing is known yet. */
export function appearanceOf({
    settings,
    look,
}: Pick<LookHeld, "settings" | "look">): Appearance | null {
    return settings ?? look;
}

/** The icons and words the user chose; `undefined` where that is not known yet. */
export function styleOf(held: Pick<LookHeld, "settings" | "look">): Style | undefined {
    return appearanceOf(held)?.style;
}

/** The user's custom layout, if there is one. */
export function customLayoutOf({ customLayout, layoutRead, look }: LookHeld): CustomLayout | null {
    return layoutRead ? customLayout : (customLayout ?? look?.custom_layout ?? null);
}

/** What the window applies of the user's own stylesheet. */
export function stylesheetOf({ stylesheet, look }: LookHeld): string {
    return stylesheet?.applied ?? look?.stylesheet ?? "";
}

/** Whether the host has said all of the look. */
export function hostSaidLook({ settings, layoutRead, stylesheet }: LookHeld): boolean {
    return settings !== null && layoutRead && stylesheet !== null;
}

/** Whether what the window is drawn in is the user's look, and no default stands for a part of it. */
export function lookIsKnown(held: LookHeld): boolean {
    return held.look !== null || hostSaidLook(held);
}

/** The look as the host said it, for the app to keep; `null` until it has said all of it. */
export function lookOf({ settings, customLayout, layoutRead, stylesheet }: LookHeld): Look | null {
    if (settings === null || !layoutRead || stylesheet === null) {
        return null;
    }
    const { theme, palette, style, layout, text_scale } = settings;
    return {
        theme,
        palette,
        style,
        layout,
        text_scale,
        custom_layout: customLayout,
        stylesheet: stylesheet.applied,
    };
}
