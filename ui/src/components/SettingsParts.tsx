import type { KeyboardEvent, ReactNode } from "react";
import { steppedChoice } from "../choices";
import { type SettingsPart, type SettingsTab, shownPart, tabLabel } from "../settingsMenu";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { Skeleton } from "./Skeleton";

interface PartsProps<Id extends string> {
    tab: SettingsTab;
    parts: readonly SettingsPart<Id>[];
    /** What stands before a part's name in its tab, such as an agent's mark. */
    mark?(part: Id): ReactNode;
    /** What a part holds. Only the one on screen is drawn. */
    children(part: Id): ReactNode;
}

/**
 * The parts of a settings' tab (`settingsParts`), each a tab of its own across the top of the
 * panel, over the one chosen: left and right move between them, Home and End to the ends, and only
 * the chosen one is a Tab stop. The tabs stay put while the part under them scrolls, and go on in
 * a second line where one is too short, so that none is out of sight. Which part is on screen is
 * kept in the store. What the parts share, such as something half typed, belongs in the component
 * around this one, which stays as another part is shown. A tab with a single part has no such row.
 */
export function SettingsParts<Id extends string>({ tab, parts, mark, children }: PartsProps<Id>) {
    const words = useWords();
    const chosen = useStore((state) => state.settingsParts[tab]);
    const showSettings = useStore((state) => state.showSettings);
    const shown = shownPart(chosen, parts);
    if (shown === undefined || parts.length === 1) {
        return shown === undefined ? null : children(shown);
    }
    const ids: string[] = parts.map(([id]) => id);
    const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
        // Up and down belong to the settings' own tabs; only these move along the row.
        const key = event.key === "ArrowUp" || event.key === "ArrowDown" ? "" : event.key;
        const next = steppedChoice(ids, shown, key);
        if (next === null) {
            return;
        }
        event.preventDefault();
        showSettings(true, tab, next);
        const tabs = event.currentTarget.querySelectorAll<HTMLElement>("[role='tab']");
        tabs[ids.indexOf(next)]?.focus();
    };
    return (
        <>
            <div
                className="settings-parts"
                role="tablist"
                aria-label={tabLabel(tab, words)}
                onKeyDown={onKeyDown}
            >
                {parts.map(([id, label], at) => (
                    <button
                        key={id}
                        type="button"
                        role="tab"
                        // By its place, as an id from a file can hold what no `id` may.
                        id={`settings-part-${at}`}
                        className="settings-part-tab"
                        aria-selected={id === shown}
                        aria-controls="settings-part"
                        tabIndex={id === shown ? 0 : -1}
                        onClick={() => showSettings(true, tab, id)}
                    >
                        {mark?.(id)}
                        {label}
                    </button>
                ))}
            </div>
            <div
                role="tabpanel"
                id="settings-part"
                aria-labelledby={`settings-part-${ids.indexOf(shown)}`}
            >
                {children(shown)}
            </div>
        </>
    );
}

/** The room of a row of `count` parts and the head of the first, while they are read. */
export function PartsRead({ count, said }: { count: number; said: string }) {
    return (
        <div aria-busy={true}>
            <p className="unseen">{said}</p>
            <div className="settings-parts" aria-hidden="true">
                {Array.from({ length: count }, (_, at) => (
                    // biome-ignore lint/suspicious/noArrayIndexKey: identical bars
                    <span key={at} className="settings-part-tab">
                        <Skeleton width="9ch" />
                    </span>
                ))}
            </div>
            <div className="settings-group" aria-hidden="true">
                <Skeleton width="60ch" />
                <Skeleton width="40ch" />
            </div>
        </div>
    );
}
