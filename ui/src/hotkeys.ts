// The keyboard shortcuts: what they are, how a key press is matched to one, and how they are
// written for people. Pure, so it can be tested; what each one does lives in `useHotkeys`.

import { COLOURS, type Colour, TOOLS, type Tool } from "./drawing";

export type HotkeyId =
    | "new-task"
    | "new-session"
    | "add-repository"
    | "close-session"
    | "rename-session"
    | "previous-session"
    | "next-session"
    | "split"
    | "arrange-panes"
    | "previous-pane"
    | "next-pane"
    | "next-waiting"
    | "move-up"
    | "move-down"
    | "pin"
    | "highlight"
    | "snooze"
    | "session-1"
    | "session-2"
    | "session-3"
    | "session-4"
    | "session-5"
    | "session-6"
    | "session-7"
    | "session-8"
    | "session-9"
    | "inbox"
    | "search"
    | "palette"
    | "focus-message"
    | "toggle-terminal"
    | "toggle-plan"
    | "allow"
    | "deny"
    | "send-now"
    | "send-later"
    | "dictate"
    | "quote"
    | "side-chat"
    | "toggle-panel"
    | "open-editor"
    | "open-browser"
    | "pick-element"
    | "open-note"
    | "issues"
    | "memories"
    | "pulls"
    | "guide-next"
    | "guide-back"
    | "toggle-status"
    | "settings"
    | "shortcuts"
    | "text-larger"
    | "text-smaller"
    | "text-reset";

type Modifier = "cmd" | "ctrl" | "shift" | "alt";

export interface Hotkey {
    id: HotkeyId;
    /** Modifiers, then the key as `KeyboardEvent.key` gives it in lower case: "cmd+shift+w". */
    keys: string;
    /** What it does, as the shortcuts list says it. */
    label: string;
    group: "Sessions" | "In a session" | "Task" | "Window";
}

const session = (n: number): Hotkey => ({
    id: `session-${n}` as HotkeyId,
    keys: `cmd+${n}`,
    label: `Go to session ${n} in the sidebar`,
    group: "Sessions",
});

/**
 * Every shortcut. Combinations macOS or the window already use (⌘W, ⌘Q, ⌘M, ⌘H, copy and
 * paste) are left alone.
 */
export const HOTKEYS: Hotkey[] = [
    { id: "new-task", keys: "cmd+n", label: "New task", group: "Sessions" },
    { id: "new-session", keys: "cmd+t", label: "New session in this task", group: "Sessions" },
    { id: "add-repository", keys: "cmd+o", label: "Add a repository", group: "Sessions" },
    { id: "previous-session", keys: "cmd+[", label: "Previous session", group: "Sessions" },
    { id: "next-session", keys: "cmd+]", label: "Next session", group: "Sessions" },
    {
        id: "split",
        keys: "cmd+\\",
        label: "Show the next session beside this one, or this one alone",
        group: "Sessions",
    },
    {
        id: "arrange-panes",
        keys: "cmd+shift+\\",
        label: "Arrange the sessions on screen: side by side, stacked, or in a grid",
        group: "Sessions",
    },
    {
        id: "previous-pane",
        keys: "cmd+shift+[",
        label: "The session on screen before",
        group: "Sessions",
    },
    {
        id: "next-pane",
        keys: "cmd+shift+]",
        label: "The session on screen after",
        group: "Sessions",
    },
    {
        id: "move-up",
        // Key combinations, which gitleaks' rule for keys takes for secrets.
        keys: "cmd+alt+arrowup", // gitleaks:allow
        label: "Move up in the sidebar: the focused row, or the open session",
        group: "Sessions",
    },
    {
        id: "move-down",
        keys: "cmd+alt+arrowdown", // gitleaks:allow
        label: "Move down in the sidebar: the focused row, or the open session",
        group: "Sessions",
    },
    {
        id: "pin",
        keys: "cmd+d",
        label: "Pin above the rest in the sidebar, or unpin: the focused row, or the open session",
        group: "Sessions",
    },
    {
        id: "highlight",
        keys: "cmd+shift+h",
        label: "Highlight in a colour, where it is: the focused task or session, or the open session",
        group: "Sessions",
    },
    {
        id: "snooze",
        keys: "cmd+shift+d",
        label: "Snooze until a time, or wake: the focused session, or the open session",
        group: "Sessions",
    },
    {
        id: "next-waiting",
        keys: "cmd+shift+a",
        label: "Go to the next session that needs you or has an unread reply",
        group: "Sessions",
    },
    { id: "inbox", keys: "cmd+i", label: "List everything that waits for you", group: "Sessions" },
    {
        id: "search",
        keys: "cmd+shift+f",
        label: "Search what was said, in any session",
        group: "Sessions",
    },
    {
        id: "palette",
        keys: "cmd+k",
        label: "Go to a repository, task or session, or run a shortcut, action or prompt",
        group: "Sessions",
    },
    ...[1, 2, 3, 4, 5, 6, 7, 8, 9].map(session),
    { id: "focus-message", keys: "cmd+l", label: "Go to the message box", group: "In a session" },
    {
        id: "toggle-terminal",
        keys: "ctrl+`",
        label: "Switch between message box and terminal",
        group: "In a session",
    },
    {
        id: "toggle-plan",
        keys: "cmd+shift+p",
        label: "Switch plan mode on or off",
        group: "In a session",
    },
    { id: "allow", keys: "cmd+enter", label: "Allow the pending request", group: "In a session" },
    { id: "deny", keys: "cmd+backspace", label: "Deny the pending request", group: "In a session" },
    {
        id: "send-now",
        // A key combination, which gitleaks' rule for keys takes for a secret.
        keys: "cmd+shift+enter", // gitleaks:allow
        label: "Stop the agent and send what is typed now",
        group: "In a session",
    },
    {
        id: "send-later",
        // A key combination, which gitleaks' rule for keys takes for a secret.
        keys: "cmd+alt+enter", // gitleaks:allow
        label: "Send what is typed later, at a time you choose: in a session, or from New task",
        group: "In a session",
    },
    {
        id: "dictate",
        keys: "cmd+shift+m",
        label: "Hold to say what to write into the message box; let go to stop",
        group: "In a session",
    },
    {
        id: "quote",
        keys: "cmd+shift+l",
        label: "Quote the words selected in a reply into the message",
        group: "In a session",
    },
    {
        id: "side-chat",
        keys: "cmd+;",
        label: "Ask on the side: a question about the session that stays out of its conversation",
        group: "In a session",
    },
    {
        id: "rename-session",
        keys: "cmd+shift+r",
        label: "Rename the session",
        group: "In a session",
    },
    { id: "close-session", keys: "cmd+shift+w", label: "Close the session", group: "In a session" },
    { id: "toggle-panel", keys: "cmd+j", label: "Show or hide the task panel", group: "Task" },
    { id: "open-editor", keys: "cmd+e", label: "Open the task in the editor", group: "Task" },
    {
        id: "open-browser",
        keys: "cmd+shift+b",
        label: "Open the task in the browser",
        group: "Task",
    },
    {
        id: "pick-element",
        keys: "cmd+shift+c",
        label: "Pick an element on the task's page, to point the agent at it; again to stop",
        group: "Task",
    },
    { id: "open-note", keys: "cmd+shift+n", label: "Open the task's note", group: "Task" },
    {
        id: "issues",
        keys: "cmd+shift+i",
        label: "List the repository's issues, to start a task on one",
        group: "Task",
    },
    { id: "pulls", keys: "cmd+shift+u", label: "Pull requests of the repository", group: "Task" },
    {
        id: "memories",
        keys: "cmd+shift+k",
        label: "Read what Claude Code remembers of the repository",
        group: "Task",
    },
    {
        id: "guide-next",
        // Key combinations, which gitleaks' rule for keys takes for secrets.
        keys: "cmd+alt+arrowright", // gitleaks:allow
        label: "Next step of a pull request's guide, while it is shown",
        group: "Task",
    },
    {
        id: "guide-back",
        keys: "cmd+alt+arrowleft", // gitleaks:allow
        label: "The step before in a pull request's guide, while it is shown",
        group: "Task",
    },
    {
        id: "toggle-status",
        keys: "cmd+shift+s",
        label: "Show or hide the status line",
        group: "Window",
    },
    { id: "text-larger", keys: "cmd+=", label: "Larger text", group: "Window" },
    { id: "text-smaller", keys: "cmd+-", label: "Smaller text", group: "Window" },
    { id: "text-reset", keys: "cmd+0", label: "Normal text size", group: "Window" },
    { id: "settings", keys: "cmd+,", label: "Settings", group: "Window" },
    { id: "shortcuts", keys: "cmd+/", label: "Show these shortcuts", group: "Window" },
];

/** A shortcut as the list shows it. */
export type ListedHotkey = Pick<Hotkey, "keys" | "label" | "group">;

/** The shortcuts as the list shows them: the nine "go to session" ones as a single line. */
export function listedHotkeys(): ListedHotkey[] {
    const numbered = /^session-\d$/;
    const others: ListedHotkey[] = HOTKEYS.filter((hotkey) => !numbered.test(hotkey.id));
    const first = HOTKEYS.findIndex((hotkey) => numbered.test(hotkey.id));
    const nine: ListedHotkey = {
        keys: "cmd+1…9",
        label: "Go to session 1 to 9 in the sidebar",
        group: "Sessions",
    };
    return others.toSpliced(first, 0, nine);
}

/** What a key does while drawing on an image: choose a tool or a colour, or undo. */
export type DrawingAct = { tool: Tool } | { colour: Colour } | "undo";

/** A key of drawing on an image, what it does, and how the shortcuts list says it. */
interface DrawingKey {
    keys: string;
    act: DrawingAct;
    label: string;
}

const DRAWING_NAMES: Record<Tool | Colour, string> = {
    arrow: "Arrow",
    box: "Box",
    blackout: "Black out",
    pen: "Pen",
    text: "Text",
    clay: "Clay",
    pollen: "Pollen",
    moss: "Moss",
    sky: "Sky",
    lilac: "Lilac",
};

/** A tool or a colour of drawing on an image by its name, as its button says it. */
export function drawingName(what: Tool | Colour): string {
    return DRAWING_NAMES[what];
}

/** The key of each tool, a letter of its name where one is free. */
const TOOL_KEYS: Record<Tool, string> = {
    arrow: "a",
    box: "b",
    blackout: "x",
    pen: "p",
    text: "t",
};

/** While drawing on an image, as the shortcuts list says it. */
const WHILE_DRAWING = "while drawing on an image";

/**
 * The keys of drawing on an image (`DrawDialog.tsx`), handled in its dialog: a letter for each
 * tool, 1 to 5 for the colours, and ⌘Z for Undo, which is the system's and so in no other table.
 */
export const DRAWING_KEYS: DrawingKey[] = [
    ...TOOLS.map((tool) => ({
        keys: TOOL_KEYS[tool],
        act: { tool },
        label: `${DRAWING_NAMES[tool]}, ${WHILE_DRAWING}`,
    })),
    ...COLOURS.map((colour, at) => ({
        keys: `${at + 1}`,
        act: { colour },
        label: `Draw in ${DRAWING_NAMES[colour].toLowerCase()}, ${WHILE_DRAWING}`,
    })),
    { keys: "cmd+z", act: "undo", label: `Undo the last shape, ${WHILE_DRAWING}` },
];

/** What a drawing key chooses: a tool, a colour, or Undo. */
function drawingKind(act: DrawingAct): "tool" | "colour" | "undo" {
    if (act === "undo") {
        return act;
    }
    return "tool" in act ? "tool" : "colour";
}

/** The keys of one kind, as the table writes them: "b", "1", "cmd+z". */
function drawingKeysOf(kind: "tool" | "colour" | "undo"): string[] {
    return DRAWING_KEYS.filter((key) => drawingKind(key.act) === kind).map((key) => key.keys);
}

/** The colours' keys as one, first to last: "1…5". */
function colourKeys(): string {
    const keys = drawingKeysOf("colour");
    return keys.length > 1 ? `${keys[0]}…${keys.at(-1)}` : (keys[0] ?? "");
}

/** Keys each written in one piece, as a hint shows them: "B", "⌘Z". */
function inOnePiece(keys: string[]): string[] {
    return keys.map((key) => keyCaps(key).join(""));
}

/** The keys of drawing on an image as the shortcuts list has them, the colours on one row. */
function drawingKeysListed(): { keys: string; label: string }[] {
    const names = COLOURS.map((colour) => DRAWING_NAMES[colour].toLowerCase());
    const colours = `${names.slice(0, -1).join(", ")} or ${names.at(-1)}`;
    const listed = (kind: "tool" | "undo") =>
        DRAWING_KEYS.filter((key) => drawingKind(key.act) === kind).map(({ keys, label }) => ({
            keys,
            label,
        }));
    return [
        ...listed("tool"),
        { keys: colourKeys(), label: `Draw in ${colours}, ${WHILE_DRAWING}` },
        ...listed("undo"),
        { keys: "enter", label: `Keep the text typed onto the image, ${WHILE_DRAWING}` },
        { keys: "escape", label: `Drop the text typed onto the image, ${WHILE_DRAWING}` },
    ];
}

/**
 * What a key press does while drawing on an image, if anything: with exactly the modifiers the
 * key is written with, and nothing at all while a text field has the keyboard, where the key
 * types, and ⌘Z undoes typing.
 */
export function drawingKey(press: KeyPress, typing: boolean): DrawingAct | null {
    if (typing) {
        return null;
    }
    const pressed = written(press);
    return DRAWING_KEYS.find((key) => key.keys === pressed)?.act ?? null;
}

/** The keys of drawing on an image, on one line under it, as `DRAWING_KEYS` has them. */
export function drawingHints(): KeyHint[] {
    return [
        { keys: inOnePiece(drawingKeysOf("tool")), does: "a tool" },
        { keys: inOnePiece([colourKeys()]), does: "a colour" },
        { keys: inOnePiece(drawingKeysOf("undo")), does: "Undo" },
    ];
}

/** Shortcuts that are handled where they happen, listed so the map is complete. */
export const LOCAL_HOTKEYS: { keys: string; label: string }[] = [
    { keys: "enter", label: "Send the message" },
    { keys: "shift+enter", label: "New line in the message" },
    { keys: "escape", label: "Stop the agent's turn" },
    { keys: "home", label: "Start of the line in the message" },
    { keys: "end", label: "End of the line in the message" },
    { keys: "cmd+backspace", label: "Empty the message, with the caret at its start" },
    { keys: "/", label: "Suggest commands and skills, at the start of a message" },
    {
        keys: "arrowup",
        label: "Bring back an earlier message to the session, with the caret at the very start",
    },
    {
        keys: "arrowdown",
        label: "Go on to a later message, or back to what was typed, with the caret at the very end",
    },
    { keys: "alt+click", label: "Open a session from the sidebar beside the one on screen" },
    { keys: "arrowup", label: "Previous session, with a sidebar row focused" },
    { keys: "arrowdown", label: "Next session, with a sidebar row focused" },
    {
        keys: "arrowdown",
        label: "Open a menu you can search by typing, such as New task's branch, or go down in it",
    },
    { keys: "enter", label: "Choose the highlighted entry of a menu you search by typing" },
    { keys: "arrowright", label: "Next choice in a row of choices, such as the text size" },
    { keys: "arrowdown", label: "Next choice in a row of choices, as → does" },
    { keys: "arrowleft", label: "Previous choice in a row of choices" },
    { keys: "arrowup", label: "Previous choice in a row of choices, as ← does" },
    { keys: "home", label: "First choice in a row of choices" },
    { keys: "end", label: "Last choice in a row of choices" },
    { keys: "escape", label: "Close a menu you search by typing, keeping what was chosen" },
    ...drawingKeysListed(),
];

/**
 * One part of a line of keys under something: the keys, each as it is written ("⌘↩"), any one
 * of which does it, then what they do; words alone where `keys` is empty.
 */
export interface KeyHint {
    keys: string[];
    does: string;
}

/** What of a key press decides which shortcut it is. */
export interface KeyPress {
    key: string;
    metaKey: boolean;
    ctrlKey: boolean;
    shiftKey: boolean;
    altKey: boolean;
}

/** A key press in the form shortcuts are written in. */
function written(press: KeyPress): string {
    const modifiers: [boolean, Modifier][] = [
        [press.metaKey, "cmd"],
        [press.ctrlKey, "ctrl"],
        [press.shiftKey, "shift"],
        [press.altKey, "alt"],
    ];
    const held = modifiers.filter(([down]) => down).map(([, name]) => name);
    // With Shift held some keyboards report the shifted character; the unshifted one is meant.
    const key = {
        "+": "=",
        _: "-",
        "{": "[",
        "}": "]",
        "|": "\\",
        "?": "/",
        "<": ",",
        "~": "`",
    }[press.key];
    return [...held, (key ?? press.key).toLowerCase()].join("+");
}

/** The shortcut a key press is, if it is one. */
export function matchHotkey(press: KeyPress): HotkeyId | null {
    const pressed = written(press);
    return HOTKEYS.find((hotkey) => hotkey.keys === pressed)?.id ?? null;
}

const SYMBOLS: Record<string, string> = {
    cmd: "⌘",
    ctrl: "⌃",
    shift: "⇧",
    alt: "⌥",
    enter: "↩",
    backspace: "⌫",
    escape: "Esc",
    arrowup: "↑",
    arrowdown: "↓",
    arrowleft: "←",
    arrowright: "→",
    click: "Click",
};

/** A shortcut as macOS writes it, key by key: ["⌘", "⇧", "W"]. */
export function keyCaps(keys: string): string[] {
    return keys.split("+").map((key) => SYMBOLS[key] ?? key.toUpperCase());
}

/**
 * Whether a shortcut works in a session's own window: those of the "In a session" group, which
 * act on the session in it. The rest are the main window's, which has the sidebar, the panes and
 * the dialogs they open.
 */
export function worksInSessionWindow(id: HotkeyId): boolean {
    return HOTKEYS.find((hotkey) => hotkey.id === id)?.group === "In a session";
}

/** A shortcut of the table written in one piece, as the shortcuts list shows it: "⌘⌥↑". */
export function writtenHotkey(id: HotkeyId): string {
    const hotkey = HOTKEYS.find((each) => each.id === id);
    return hotkey ? keyCaps(hotkey.keys).join("") : "";
}

/** What a message box does for the shortcuts it acts on itself, where the text is. */
export interface BoxShortcuts {
    /** Stops the agent and sends now. */
    sendNow(): void;
    /** Opens Send later; absent where it is not offered, as in a chat's New task. */
    sendLater: (() => void) | undefined;
}

/** What a shortcut does where its box offers nothing for it. */
const NOTHING = () => undefined;

/**
 * What a message box does for shortcut `id`; `null` for one it leaves to the window, or a key
 * that is none, which Enter and the rest then act on. Send later where it is not offered does
 * nothing and is still taken: it must never fall through to Enter, which would send now.
 */
export function boxShortcut(id: HotkeyId | null, acts: BoxShortcuts): (() => void) | null {
    switch (id) {
        case "send-now":
            return acts.sendNow;
        case "send-later":
            return acts.sendLater ?? NOTHING;
        default:
            return null;
    }
}

/** The modifiers as `KeyboardEvent.key` names them, in lower case. */
const MODIFIER_KEYS: Record<Modifier, string> = {
    cmd: "meta",
    ctrl: "control",
    shift: "shift",
    alt: "alt",
};

/**
 * Whether letting go of `key`, as `KeyboardEvent.key` gives it, lets go of shortcut `id`, which
 * is held: any one of its keys, a modifier as well. On macOS WebKit often sends no keyup for a
 * letter while ⌘ is held, so letting go of ⌘ or ⇧ has to count too.
 */
export function letsGoOf(id: HotkeyId, key: string): boolean {
    const keys = HOTKEYS.find((hotkey) => hotkey.id === id)?.keys.split("+") ?? [];
    const named = keys.map((part) => MODIFIER_KEYS[part as Modifier] ?? part);
    return named.includes(key.toLowerCase());
}

/** The id one step from `current` in `ids`, wrapping round; the first if `current` is not there. */
export function stepThrough(ids: number[], current: number | null, step: number): number | null {
    if (ids.length === 0) {
        return null;
    }
    const at = current === null ? -1 : ids.indexOf(current);
    const next = at === -1 ? 0 : (at + step + ids.length) % ids.length;
    return ids[next] ?? null;
}
