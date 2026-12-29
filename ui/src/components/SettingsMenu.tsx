import { type KeyboardEvent, type ReactNode, useState } from "react";
import { styleOf } from "../look";
import {
    findSettings,
    menuGroups,
    placeLabel,
    type SettingEntry,
    type SettingsTab,
    settingsIndex,
    shownTabs,
    tabKeys,
} from "../settingsMenu";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { FindBox } from "./FindBox";
import { TerminalIcon } from "./IconButton";
import { KeyLine } from "./KeyLine";

/** How many settings "Find a setting" lists at most. */
const MOST_FOUND = 8;

/**
 * The settings' menu down the left side: "Find a setting", then the tabs in their groups, and
 * About with the version apart at the bottom, and under them which keys move between them. The
 * tabs are one list of tabs to the keyboard and to a screen reader, whatever group they are drawn
 * in: only the chosen one is a Tab stop, and up and down move through all of them, as in any
 * list of tabs. The group headings only arrange them for the eye. Below 720px the tabs go across
 * the top, as before (`app.css`). With `phoneApp`, the phone app's rows can be found too.
 */
export function SettingsMenu({ tab, phoneApp }: { tab: SettingsTab; phoneApp: boolean }) {
    const words = useWords();
    const showSettings = useStore((state) => state.showSettings);
    const style = useStore(styleOf);
    const version = useStore((state) => state.version);
    const order = shownTabs(style);
    const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
        const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
        if (step === undefined) {
            return;
        }
        event.preventDefault();
        const at = order.indexOf(tab);
        const next = order[(at + step + order.length) % order.length];
        if (next) {
            showSettings(true, next);
            document.getElementById(`settings-tab-${next}`)?.focus();
        }
    };
    return (
        <nav className="settings-menu" aria-label={words.settings}>
            <FindSetting phoneApp={phoneApp} />
            <div
                className="settings-tabs"
                role="tablist"
                aria-label={words.settings}
                aria-orientation="vertical"
                onKeyDown={onKeyDown}
            >
                {menuGroups(style, words).map((group) => (
                    <div key={group.id} className="settings-menu-group" data-group={group.id}>
                        {group.heading && (
                            <span className="settings-menu-heading" aria-hidden="true">
                                {group.heading}
                            </span>
                        )}
                        {group.tabs.map(({ id, label }) => (
                            <button
                                key={id}
                                type="button"
                                role="tab"
                                id={`settings-tab-${id}`}
                                className="settings-tab"
                                aria-selected={id === tab}
                                aria-controls="settings-panel"
                                // Only the chosen tab is a Tab stop; the arrows reach the others.
                                tabIndex={id === tab ? 0 : -1}
                                // The keyboard starts on the chosen tab, where the arrows move from.
                                data-dialog-start={id === tab || undefined}
                                onClick={() => showSettings(true, id)}
                            >
                                <svg
                                    className="settings-tab-icon"
                                    viewBox="0 0 16 16"
                                    aria-hidden="true"
                                >
                                    {TAB_ICONS[id]}
                                </svg>
                                <span className="settings-tab-name">{label}</span>
                                {id === "about" && version !== null && (
                                    <span className="settings-tab-version">
                                        {words.versionTag(version)}
                                    </span>
                                )}
                            </button>
                        ))}
                    </div>
                ))}
            </div>
            <div className="settings-menu-keys">
                <KeyLine hints={tabKeys()} />
            </div>
        </nav>
    );
}

/**
 * The box that finds a setting in any tab, by its name, its tab's name or what it is for
 * (`settingsIndex`). Choosing one shows its tab and puts the keyboard on it; Enter chooses the
 * first, and Esc empties the box before it closes anything.
 */
function FindSetting({ phoneApp }: { phoneApp: boolean }) {
    const words = useWords();
    const style = useStore(styleOf);
    const [query, setQuery] = useState("");
    const all = settingsIndex(words, style, phoneApp);
    const found = findSettings(all, query, words).slice(0, MOST_FOUND);
    const go = (entry: SettingEntry) => {
        goToSetting(entry);
        setQuery("");
    };
    const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
        const first = found[0];
        if (event.key === "Enter" && first) {
            event.preventDefault();
            go(first);
        } else if (event.key === "Escape" && query !== "") {
            event.preventDefault();
            event.stopPropagation();
            setQuery("");
        }
    };
    return (
        <div className="settings-find">
            <FindBox
                label="Find a setting"
                placeholder="Find a setting"
                value={query}
                onChange={setQuery}
                onKeyDown={onKeyDown}
            />
            {query.trim() !== "" && (
                <ul className="settings-found" aria-label="Settings found">
                    {found.length === 0 && (
                        <li className="settings-found-none">No setting matches</li>
                    )}
                    {found.map((entry) => (
                        <li key={`${entry.tab}/${entry.part ?? ""}/${entry.label}`}>
                            <button
                                type="button"
                                className="settings-found-entry"
                                onClick={() => go(entry)}
                            >
                                <span className="settings-found-label">{entry.label}</span>
                                <span className="settings-found-tab">
                                    {placeLabel(entry, words)}
                                </span>
                            </button>
                        </li>
                    ))}
                </ul>
            )}
        </div>
    );
}

/**
 * Shows a setting found (`settingsIndex`): the settings open on its tab and the part of it that it
 * is in, and once they are drawn the keyboard goes to it (`reachSetting`).
 */
export function goToSetting(entry: SettingEntry): void {
    useStore.getState().showSettings(true, entry.tab, entry.part);
    requestAnimationFrame(() => reachSetting(entry));
}

/**
 * Scrolls the panel to a setting found, by the name it is shown under, and puts the keyboard
 * on its control, or where it has none, as a whole part, on the part's tab or the tab itself: the
 * list it was chosen from is gone.
 */
function reachSetting(entry: SettingEntry) {
    const panel = document.getElementById("settings-panel");
    // Never in a part drawn out of sight: another agent's has settings of the same names.
    const shown = "#settings-panel :is(.settings-label, h3, h4):not([hidden] *)";
    const named = [...document.querySelectorAll<HTMLElement>(shown)].find(
        (element) => element.textContent?.trim() === entry.label,
    );
    const row = named?.closest<HTMLElement>(
        ".settings-row, .settings-script, .appearance-block, section",
    );
    row?.scrollIntoView({ block: "nearest" });
    // A group of choices takes the keyboard on its chosen one, its one Tab stop, so an arrow
    // moves from what is chosen; anything else on its first control.
    const control =
        row?.querySelector<HTMLElement>("[role='radio'][tabindex='0']") ??
        row?.querySelector<HTMLElement>("input, select, textarea, button");
    const part = panel?.querySelector<HTMLElement>("[role='tab'][aria-selected='true']");
    (control ?? part ?? document.getElementById(`settings-tab-${entry.tab}`))?.focus();
}

/** Each tab's icon, drawn as the app's other icons are: strokes on a 16 by 16 grid. */
const TAB_ICONS: Record<SettingsTab, ReactNode> = {
    // A circle half filled: light and dark.
    appearance: (
        <>
            <circle cx="8" cy="8" r="6" />
            <path d="M8 2a6 6 0 0 1 0 12z" className="settings-tab-icon-fill" />
        </>
    ),
    // A bar along the bottom: the line under the message box.
    status: (
        <>
            <rect x="1.5" y="10" width="13" height="4" rx="1" />
            <path d="M4 12h3" />
        </>
    ),
    // A keyboard.
    shortcuts: (
        <>
            <rect x="1.5" y="4" width="13" height="8" rx="1.5" />
            <path d="M4 7h.01M6.5 7h.01M9 7h.01M11.5 7h.01M5 9.5h6" />
        </>
    ),
    // A book.
    dictionary: (
        <>
            <path d="M3 2.5h8.5A1.5 1.5 0 0 1 13 4v9.5H4.5A1.5 1.5 0 0 1 3 12z" />
            <path d="M3 12a1.5 1.5 0 0 1 1.5-1.5H13" />
        </>
    ),
    // A speech bubble: a conversation.
    sessions: <path d="M2.5 3.5h11v7.5H7l-3 2.5V11H2.5z" />,
    // A robot's head: an agent.
    agents: (
        <>
            <rect x="2.5" y="5" width="11" height="8" rx="2" />
            <path d="M8 2.5V5M6 8.5v1M10 8.5v1" />
        </>
    ),
    // Two strands wound round each other.
    skills: (
        <path d="M5 1.5c0 3.5 6 3 6 6.5s-6 3-6 6.5M11 1.5c0 3.5-6 3-6 6.5s6 3 6 6.5M6 4h4M6 12h4" />
    ),
    // A bookmark: a prompt kept.
    prompts: <path d="M4 2h8v12l-4-3-4 3z" />,
    // A bolt: a button of your own that acts at once.
    actions: <path d="M9 1.5 3.5 9H8l-1 5.5L12.5 7H8z" />,
    // A list: rules, one to a line.
    rules: <path d="M6 4h7M6 8h7M6 12h7M3 4h.01M3 8h.01M3 12h.01" />,
    // A plug: a server plugged in.
    mcp: <path d="M6 1.5v3M10 1.5v3M4.5 4.5h7v3a3.5 3.5 0 0 1-7 0zM8 11v3.5" />,
    terminal: <TerminalIcon />,
    // A key.
    keys: (
        <>
            <circle cx="5.5" cy="10.5" r="3" />
            <path d="M7.6 8.4 13 3M11 5l1.5 1.5" />
        </>
    ),
    // A phone beside a screen: Swarmed reached from another device.
    remote: (
        <>
            <rect x="1.5" y="3" width="9" height="7" rx="1" />
            <path d="M4 13h4M6 10v3" />
            <rect x="11" y="6" width="3.5" height="7.5" rx="0.8" />
        </>
    ),
    // Bars: what is used and kept.
    usage: <path d="M3 13.5V9M8 13.5v-11M13 13.5V6" />,
    // An i in a circle.
    about: (
        <>
            <circle cx="8" cy="8" r="6" />
            <path d="M8 7.5V11M8 5h.01" />
        </>
    ),
};
