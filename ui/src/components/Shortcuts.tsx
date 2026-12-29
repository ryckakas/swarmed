import { Fragment } from "react";
import { keyCaps, LOCAL_HOTKEYS, listedHotkeys } from "../hotkeys";
import type { PartOf } from "../settingsMenu";

/** Where each part of the shortcuts in Settings applies: a group of the table, or the local ones. */
const GROUPS = {
    sessions: "Sessions",
    session: "In a session",
    task: "Task",
    window: "Window",
    typing: null,
} as const satisfies Record<PartOf<"shortcuts">, string | null>;

const PARTS = Object.keys(GROUPS) as PartOf<"shortcuts">[];

/** Every keyboard shortcut, by where it applies, under one another. */
export function ShortcutLists() {
    return PARTS.map((part) => (
        <Fragment key={part}>
            <p className="shortcut-group">{GROUPS[part] ?? TYPING}</p>
            <ShortcutPart part={part} />
        </Fragment>
    ));
}

/** What the shortcuts are under that no group of the table holds. */
const TYPING = "While typing or in the sidebar";

/** The shortcuts of one part. */
export function ShortcutPart({ part }: { part: PartOf<"shortcuts"> }) {
    const group = GROUPS[part];
    const shortcuts: { keys: string; label: string }[] =
        group === null ? LOCAL_HOTKEYS : listedHotkeys().filter((hotkey) => hotkey.group === group);
    return (
        <dl className="shortcuts">
            {shortcuts.map((shortcut) => (
                // ↑ and ↓ do one thing in the message box and another in the sidebar.
                <div key={`${shortcut.keys} ${shortcut.label}`} className="shortcut">
                    <dt>{shortcut.label}</dt>
                    <dd>
                        {keyCaps(shortcut.keys).map((cap) => (
                            <kbd key={cap}>{cap}</kbd>
                        ))}
                    </dd>
                </div>
            ))}
        </dl>
    );
}
