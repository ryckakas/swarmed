import { describe, expect, it } from "vitest";
import type { CustomLayout, Settings, Stylesheet } from "./api/types";
import { layoutCss } from "./customLayout";
import {
    appearanceOf,
    customLayoutOf,
    hostSaidLook,
    LONGEST_LOOK,
    type Look,
    type LookHeld,
    lookIsKnown,
    lookOf,
    lookText,
    readLook,
    styleOf,
    stylesheetOf,
} from "./look";

const CUSTOM: CustomLayout = { base: "senior", spacing: 110, dark: { dusk: "#101418" } };
const LOOK: Look = {
    theme: "dark",
    palette: "plum",
    style: "plain",
    layout: "custom",
    text_scale: 130,
    custom_layout: CUSTOM,
    stylesheet: 'body { content: "🌹" }\n',
};
const DEFAULTS: Look = {
    theme: "system",
    palette: "swarm",
    style: "colony",
    layout: "classic",
    text_scale: 100,
    custom_layout: null,
    stylesheet: null,
};

describe("a look as text", () => {
    it("is read as it was written, each part of it", () => {
        expect(readLook(lookText(LOOK))).toEqual(LOOK);
        const others: Partial<Look>[] = [
            { theme: "light" },
            { theme: "system" },
            { palette: "forest" },
            { style: "swarm" },
            { style: "colony" },
            { layout: "senior" },
            { layout: "classic" },
            { text_scale: 80 },
            { custom_layout: null },
            { stylesheet: "" },
        ];
        for (const other of others) {
            expect(readLook(lookText({ ...LOOK, ...other }))).toEqual({ ...LOOK, ...other });
        }
    });

    it("holds the named parts, and nothing else of what it was made from", () => {
        const settings = { ...LOOK, editor: "vim", remote_access: true } as Look;
        expect(Object.keys(JSON.parse(lookText(settings)))).toEqual(Object.keys(DEFAULTS));
    });

    it("goes without the stylesheet where that makes it too long, and is never cut", () => {
        const css = "a{}".repeat(LONGEST_LOOK / 3);
        const text = lookText({ ...LOOK, stylesheet: css });
        expect(text.length).toBeLessThan(LONGEST_LOOK);
        expect(readLook(text)).toEqual({ ...LOOK, stylesheet: null });
        const room = LONGEST_LOOK - lookText({ ...LOOK, stylesheet: "" }).length;
        const most = lookText({ ...LOOK, stylesheet: "a".repeat(room) });
        expect(most).toHaveLength(LONGEST_LOOK);
        expect(readLook(most)?.stylesheet).toHaveLength(room);
        expect(readLook(lookText({ ...LOOK, stylesheet: "a".repeat(room + 1) }))?.stylesheet).toBe(
            null,
        );
    });

    it.each(["", "{", "null", "7", '"dark"', "[]", '[{"theme":"dark"}]', '{"theme":"dark"'])(
        "is none at all where it is no object: %s",
        (text) => {
            expect(readLook(text)).toBeNull();
        },
    );

    it("has the default for each part that is missing or that nobody knows", () => {
        expect(readLook("{}")).toEqual(DEFAULTS);
        const strange = {
            theme: "sepia",
            palette: "constructor",
            style: 3,
            layout: ["classic"],
            text_scale: "130",
            custom_layout: { base: "tiny" },
            stylesheet: { css: "" },
            later: { deep: [true] },
        };
        expect(readLook(JSON.stringify(strange))).toEqual(DEFAULTS);
        const { theme: _, ...rest } = LOOK;
        expect(readLook(JSON.stringify(rest))).toEqual({ ...LOOK, theme: "system" });
    });

    // What takes it for text without asking throws.
    const NO_TEXT = { toString: 1 };
    const COLOURS = { dusk: NO_TEXT, colour: NO_TEXT, background: NO_TEXT };

    it.each<Record<string, unknown>>([
        {
            text: 5,
            font: ["x"],
            sidebar: { session: 3 },
            status_line: null,
            dark: "red",
            light: { dusk: 7, text: "url(x)", "a}b": "#ffffff" },
        },
        { font: NO_TEXT },
        { mono_font: NO_TEXT },
        { dark: COLOURS },
        { light: COLOURS },
        { sidebar: { session: { size: NO_TEXT, weight: NO_TEXT, dark: COLOURS, light: COLOURS } } },
        { status_line: { tinted: NO_TEXT, dark: COLOURS, light: COLOURS } },
        { text: { md: NO_TEXT }, spacing: NO_TEXT, icons: NO_TEXT, row_height: NO_TEXT },
        { control_height: NO_TEXT, line_height: NO_TEXT },
    ])("has a custom layout drawn whatever stands in it: %j", (broken) => {
        const layout = { base: "senior", ...broken };
        const look = readLook(JSON.stringify({ ...LOOK, custom_layout: layout }));
        expect(look?.custom_layout).toEqual(layout);
        expect(layoutCss(look?.custom_layout as CustomLayout)).toBe("");
    });
});

describe("what the window is drawn in", () => {
    const NOTHING: LookHeld = {
        settings: null,
        customLayout: null,
        layoutRead: false,
        stylesheet: null,
        look: null,
    };
    const SETTINGS = { theme: "light", style: "swarm", editor: "vim" } as Settings;
    const SHEET = {
        applied: "b{}",
        accepted: "accepted{}",
        file: "file{}",
    } as Stylesheet;
    const SAID: LookHeld = {
        ...NOTHING,
        settings: SETTINGS,
        layoutRead: true,
        stylesheet: SHEET,
    };

    it("is the kept look, part by part until the host has said the same part", () => {
        const kept = { ...NOTHING, look: LOOK };
        expect([styleOf(kept), customLayoutOf(kept), stylesheetOf(kept)]).toEqual([
            "plain",
            CUSTOM,
            LOOK.stylesheet,
        ]);
        expect(styleOf({ ...kept, settings: SETTINGS })).toBe("swarm");
        expect(customLayoutOf({ ...kept, settings: SETTINGS })).toEqual(CUSTOM);
        // That there is none is the host's word too.
        expect(customLayoutOf({ ...kept, layoutRead: true })).toBeNull();
        expect(stylesheetOf({ ...kept, stylesheet: SHEET })).toBe("b{}");
        expect(stylesheetOf({ ...kept, stylesheet: { ...SHEET, applied: "" } })).toBe("");
    });

    it("is the default where neither is known", () => {
        expect(styleOf(NOTHING)).toBeUndefined();
        expect(customLayoutOf(NOTHING)).toBeNull();
        expect(stylesheetOf(NOTHING)).toBe("");
        expect(stylesheetOf({ ...NOTHING, look: { ...LOOK, stylesheet: null } })).toBe("");
    });

    it("counts as the user's once the host has said all of it, or with a kept one", () => {
        expect(lookIsKnown(NOTHING)).toBe(false);
        expect(lookIsKnown({ ...NOTHING, look: LOOK })).toBe(true);
        expect(lookIsKnown(SAID)).toBe(true);
        const missing: Partial<LookHeld>[] = [
            { settings: null },
            { layoutRead: false },
            { stylesheet: null },
        ];
        for (const part of missing) {
            expect(hostSaidLook({ ...SAID, ...part })).toBe(false);
            expect(lookOf({ ...SAID, ...part })).toBeNull();
            expect(lookOf({ ...SAID, ...part, look: LOOK })).toBeNull();
        }
    });

    it("has the default for a setting the host does not know, and never the kept one", () => {
        const older = { theme: "light" } as Settings;
        const held = { ...NOTHING, look: LOOK, settings: older };
        expect(styleOf(held)).toBeUndefined();
        expect(appearanceOf(held)).toEqual({ theme: "light" });
        const kept = lookText(lookOf({ ...SAID, look: LOOK, settings: older }) as Look);
        expect(readLook(kept)).toEqual({ ...DEFAULTS, theme: "light", stylesheet: "b{}" });
    });

    it("is what the app is given to keep, of the applied stylesheet alone", () => {
        const text = lookText(lookOf(SAID) as Look);
        expect(JSON.parse(text)).toMatchObject({ theme: "light", stylesheet: "b{}" });
        expect(text).not.toMatch(/vim|accepted|file\{/);
    });

    it("is given to the app only as the host said it, with nothing of the kept one", () => {
        expect(lookOf({ ...NOTHING, look: LOOK })).toBeNull();
        const none = { ...SHEET, applied: "" };
        expect(lookOf({ ...SAID, look: LOOK, stylesheet: none })).toMatchObject({
            style: "swarm",
            custom_layout: null,
            stylesheet: "",
        });
    });
});

describe("the look", () => {
    const sources = import.meta.glob<string>(["./**/*.{ts,tsx}", "!./**/*.test.ts"], {
        query: "?raw",
        import: "default",
        eager: true,
    });
    const HOST_ALONE =
        /\bsettings\s*\??\.\s*(theme|palette|style|layout|text_scale)\b|=> state\.customLayout\b/;
    // Each has a use for what the host said, and none for what the phone app kept.
    const MAY = [
        // The full window, which is never in the phone app.
        "./App.tsx",
        // Shows the settings for the user to change.
        "./components/AppearanceSettings.tsx",
        // Hands the host's word to the app, to keep.
        "./keptLook.ts",
        // Steps the text size from the setting it writes back.
        "./useHotkeys.ts",
    ];

    it("is asked for in one place, which knows of the kept look too", () => {
        const reading = Object.entries(sources)
            .filter(([, text]) => HOST_ALONE.test(text))
            .map(([path]) => path);
        expect(Object.keys(sources).length).toBeGreaterThan(300);
        expect(reading.sort()).toEqual(MAY);
    });
});
