import type { KeyboardEvent, ReactNode } from "react";
import { api } from "../api";
import type { Layout, Palette, Settings, Style, Theme } from "../api/types";
import { DEFAULT_PALETTE, DEFAULT_STYLE, PALETTES, STYLES } from "../appearance";
import { layoutChoices, styleSample, withCurrent } from "../appearanceChoices";
import { steppedChoice } from "../choices";
import { settingsParts } from "../settingsMenu";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { JsonEditor } from "./JsonEditor";
import { TEXT_SCALES, THEMES } from "./options";
import { Segmented } from "./Segmented";
import { SettingsParts } from "./SettingsParts";
import { StylesheetSettings } from "./StylesheetSettings";
import { Switch } from "./Switch";

/**
 * How the app looks, in parts: its colours, icons and words, with the menu bar icon; the text size
 * and the layout; and the user's own stylesheet. Each choice is applied as it is made. The menu
 * bar icon's hint says what it shows to anyone who sees the screen. A palette is shown in
 * its own colours, a style by its own labels and a layout by a drawing of its rows; the one
 * the app starts with says so. A text size edited by hand into the settings file is offered as
 * a choice of its own, so choosing another never loses sight of it.
 */
export function AppearanceSettings({ settings }: { settings: Settings }) {
    return (
        <SettingsParts tab="appearance" parts={settingsParts(useWords()).appearance}>
            {(part) => (
                <section className="appearance" aria-label="Appearance">
                    {part === "colours" && <ColoursAndIcons settings={settings} />}
                    {part === "layout" && <SizeAndLayout settings={settings} />}
                    {part === "stylesheet" && <StylesheetSettings on={settings.user_stylesheet} />}
                </section>
            )}
        </SettingsParts>
    );
}

/** The colours, the palette, the icons and words, and the icon in the menu bar. */
function ColoursAndIcons({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    return (
        <>
            <div className="settings-row">
                <Said label="Colours" hint="Light or dark, or as the system is" />
                <Segmented
                    label="Colours"
                    value={settings.theme}
                    onChange={(theme) => void change(api, { theme: theme as Theme })}
                    options={THEMES}
                />
            </div>
            <div className="appearance-block">
                <Said
                    label="Palette"
                    hint="Each has a dark and a light form. What the status colours mean never changes."
                />
                <ChoiceCards
                    label="Palette"
                    value={settings.palette}
                    options={PALETTES.map(([palette]) => palette)}
                    onChange={(palette: Palette) => void change(api, { palette })}
                >
                    {(palette) => <PaletteCard palette={palette} />}
                </ChoiceCards>
            </div>
            <div className="appearance-block">
                <Said
                    label="Icons and words"
                    hint="Weak swarm draws sessions as eggs and larvae: dormant, mutating, hatched. True swarm renames the tree too. Works with any palette."
                />
                <ChoiceCards
                    label="Icons and words"
                    value={settings.style}
                    options={STYLES.map(([style]) => style)}
                    onChange={(style: Style) => void change(api, { style })}
                >
                    {(style) => <StyleCard style={style} />}
                </ChoiceCards>
            </div>
            <div className="settings-row">
                <Said
                    label="Menu bar icon"
                    hint="What waits for you and what runs, listed in the menu bar with session titles, for anyone who sees the screen. On macOS."
                />
                <Switch
                    label="Show the menu bar icon"
                    checked={settings.menu_bar_icon}
                    onChange={(menu_bar_icon) => void change(api, { menu_bar_icon })}
                />
            </div>
        </>
    );
}

/** How large things are, and how they are laid out. */
function SizeAndLayout({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const scale = String(settings.text_scale);
    return (
        <>
            <div className="settings-row">
                <Said label="Text size" hint="On top of what the layout starts from." />
                <Segmented
                    label="Text size"
                    value={scale}
                    onChange={(chosen) => void change(api, { text_scale: Number(chosen) })}
                    options={withCurrent(TEXT_SCALES, scale)}
                />
            </div>
            <div className="appearance-block">
                <Said
                    label="Layout"
                    hint="How large and how far apart things are. Works with any palette."
                />
                <ChoiceCards
                    label="Layout"
                    value={settings.layout}
                    options={layoutChoices(words).map(([layout]) => layout)}
                    onChange={(layout: Layout) => void change(api, { layout })}
                >
                    {(layout) => <LayoutCard layout={layout} />}
                </ChoiceCards>
                {settings.layout === "custom" && <LayoutEditor />}
            </div>
        </>
    );
}

/** A setting's name, and what it does under it. */
function Said({ label, hint }: { label: string; hint: string }) {
    return (
        <div className="appearance-said">
            <p className="settings-label">{label}</p>
            <p className="settings-hint">{hint}</p>
        </div>
    );
}

interface ChoiceCardsProps<T extends string> {
    label: string;
    value: T;
    options: T[];
    onChange(value: T): void;
    /** What a choice's card shows. */
    children(option: T): ReactNode;
}

/**
 * A choice drawn as a row of cards, each showing what it stands for. A group of radio buttons
 * to a screen reader and to the keyboard, as `Segmented` is: only the chosen card is a Tab stop,
 * and the arrows, Home and End choose another (`steppedChoice`). The chosen card's border
 * changes colour, and nothing moves.
 */
function ChoiceCards<T extends string>({
    label,
    value,
    options,
    onChange,
    children,
}: ChoiceCardsProps<T>) {
    const stop = options.includes(value) ? value : options[0];
    const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
        const next = options.find((option) => option === steppedChoice(options, value, event.key));
        if (next === undefined) {
            return;
        }
        event.preventDefault();
        onChange(next);
        const group = event.currentTarget;
        group.querySelector<HTMLElement>(`[data-value="${CSS.escape(next)}"]`)?.focus();
    };
    return (
        <div className="choice-cards" role="radiogroup" aria-label={label} onKeyDown={onKeyDown}>
            {options.map((option) => (
                // biome-ignore lint/a11y/useSemanticElements: a card with a sample, not a bare radio
                <button
                    key={option}
                    type="button"
                    role="radio"
                    className="choice-card"
                    data-value={option}
                    aria-checked={option === value}
                    tabIndex={option === stop ? 0 : -1}
                    onClick={() => onChange(option)}
                >
                    {children(option)}
                </button>
            ))}
        </div>
    );
}

/** What says a choice is the one the app starts with. */
function DefaultMark() {
    return <span className="choice-card-default">Default</span>;
}

/**
 * A palette's card: a small window drawn in the palette's own colours, its sidebar, two lines of
 * text and the focus, pollen and moss dots, in the dark or light form the app is in now.
 */
function PaletteCard({ palette }: { palette: Palette }) {
    const name = PALETTES.find(([each]) => each === palette)?.[1] ?? palette;
    return (
        <>
            <span className="palette-preview" data-palette={palette} aria-hidden="true">
                <span className="palette-preview-side" />
                <span className="palette-preview-main">
                    <i className="palette-preview-text" />
                    <i className="palette-preview-quiet" />
                    <span className="palette-preview-dots">
                        <i className="palette-preview-focus" />
                        <i className="palette-preview-pollen" />
                        <i className="palette-preview-moss" />
                    </span>
                </span>
            </span>
            <span className="choice-card-name">
                {name}
                {palette === DEFAULT_PALETTE && <DefaultMark />}
            </span>
        </>
    );
}

/** A style's card: its name, and real labels of the app as that style says them. */
function StyleCard({ style }: { style: Style }) {
    const name = STYLES.find(([each]) => each === style)?.[1] ?? style;
    return (
        <>
            <span className="choice-card-name">
                {name}
                {style === DEFAULT_STYLE && <DefaultMark />}
            </span>
            <span className="choice-card-sample">{styleSample(style)}</span>
        </>
    );
}

/** A layout's card: a drawing of its rows, its name and what it is for. */
function LayoutCard({ layout }: { layout: Layout }) {
    const words = useWords();
    const [, name, what] = layoutChoices(words).find(([each]) => each === layout) ?? [];
    return (
        <>
            <span className="layout-drawing" data-layout={layout} aria-hidden="true">
                {layout === "custom" ? "{ }" : <LayoutRows layout={layout} />}
            </span>
            <span className="choice-card-said">
                <span className="choice-card-name">{name}</span>
                <span className="choice-card-what">{what}</span>
            </span>
        </>
    );
}

/** The rows of a layout as lines: many and thin for classic, fewer and thicker for senior. */
function LayoutRows({ layout }: { layout: Layout }) {
    const count = layout === "senior" ? 3 : 5;
    return Array.from({ length: count }, (_, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: a drawing of identical lines
        <i key={index} className="layout-drawing-row" />
    ));
}

/** The fields a custom layout may hold, as the hint under its editor. */
const LAYOUT_FIELDS =
    "base (classic or senior), text { xs, sm, md, lg, xl } in pixels, line_height, spacing and icons in percent, " +
    "row_height and control_height in pixels, font, mono_font, and dark and light colours such as dusk, panel, " +
    "raised, line, text, muted, faint, bright, focus, sky, pollen, moss, busy, clay. The sidebar's levels " +
    "(sidebar { repository, task, session, sub_agent }) each take a size in pixels, a weight from 400 to 700, " +
    "and dark and light { colour, background }. The status line's badges (status_line) take tinted, and dark and " +
    "light { colour, background, and one per piece: branch, changes, model, context, cost, agent, worktree, " +
    "duration, tokens, script_1 to script_5 }. Leave out what should stay as it is. An agent can write it for " +
    "you: ask one to change the layout.";

/** The custom layout as the JSON it is. The core checks it on saving and says what is wrong. */
function LayoutEditor() {
    const kept = useStore((state) => state.customLayout);
    const save = useStore((state) => state.saveCustomLayout);
    return (
        <JsonEditor
            label="Custom layout, as JSON"
            hint={LAYOUT_FIELDS}
            kept={kept ?? { base: "classic" }}
            saveLabel="Save layout"
            onSave={(text) => save(api, text)}
        />
    );
}
