import { actionTooltip } from "./actionbar";
import type { Action, Found, Project, Session, Style, Task, Template } from "./api/types";
import { placeName } from "./chats";
import { HOTKEYS, type HotkeyId, type KeyHint, keyCaps } from "./hotkeys";
import { doesSomethingNow, type HotkeysNow } from "./hotkeysNow";
import {
    type SettingEntry,
    type SettingsTab,
    settingsIndex,
    shownTabs,
    tabLabel,
} from "./settingsMenu";
import { stepActive } from "./slash";
import { awakeSessions, snoozedSessions } from "./snooze";
import { findSession, findSessionHome, nestedSessions } from "./tree";
import { capitalized, uncapitalized, type Words, withArticle } from "./wording";

// The command palette (⌘K): what it lists for the words typed, and what choosing a row does, as
// data. It has no list of its own: places come from the core's `find` and the tree, shortcuts
// from `HOTKEYS` through the guards that let their keys act (`doesSomethingNow`), actions and
// prompts from what the user saved, settings from the settings' own index. So whatever is added
// to those is offered here, and nothing is offered that would do nothing now. Pure, so it can
// be tested; `CommandPaletteDialog.tsx` only draws it and does what a row says.

/** The palette's sections, in the order it lists them; "said" is one last row. */
export type PaletteSection = "go" | "shortcuts" | "actions" | "prompts" | "settings" | "said";

/** How many rows a section lists at most: typing more finds the rest. */
export const MOST_PER_SECTION = 8;

/**
 * What going to a place does: open a session, reopen a closed one first, start a session in a
 * task with none open (bringing a put-away one back first, as its sidebar row offers), or open
 * a repository's New task.
 */
export type GoStep =
    | { kind: "open"; sessionId: number }
    | { kind: "reopen"; sessionId: number }
    | { kind: "new-session"; project: string; task: string }
    | { kind: "bring-back"; project: string; task: string }
    | { kind: "new-task"; project: string };

/** What choosing a row does, as data: the dialog does it once the palette is closed. */
export type PaletteDoes =
    | { kind: "go"; step: GoStep }
    | { kind: "hotkey"; id: HotkeyId }
    | { kind: "action"; sessionId: number; action: Action }
    | { kind: "prompt"; text: string }
    | { kind: "settings"; tab: SettingsTab }
    | { kind: "setting"; entry: SettingEntry }
    | { kind: "said"; words: string };

/** What a place found is marked with: it has to be reopened, or brought back, to be gone to. */
export type PaletteMark = "closed" | "put-away";

/** One row of the palette. */
export interface PaletteEntry {
    /** Stable across what is typed, for React and for the row the arrows are on. */
    key: string;
    section: PaletteSection;
    label: string;
    /** A quieter line beside the label: where a place is, what a row does. */
    hint: string;
    /** A sign drawn before the label, as an action's emoji; empty for none. */
    icon: string;
    /** The keys that do the same, as the shortcuts list draws them; empty for none. */
    keys: string[];
    marks: PaletteMark[];
    does: PaletteDoes;
}

const NUMBERED = "Go to lists sessions by name, not by their place in the sidebar";
const ANSWER = "a stray ↩ would answer a request: decided, their keys still work";
const BOX_OWN = "the message box's own, for what is typed there";

/**
 * The shortcuts the palette never offers, each with why. Every other entry of `HOTKEYS` is
 * offered whenever it would do something (`palette.test.ts` holds every id to one or the
 * other, so a new shortcut is decided on).
 */
export const LEFT_OUT: ReadonlyMap<HotkeyId, string> = new Map<HotkeyId, string>([
    ["send-now", BOX_OWN],
    ["send-later", BOX_OWN],
    ["allow", ANSWER],
    ["deny", ANSWER],
    ["quote", "the palette's box takes the selection away"],
    ...[1, 2, 3, 4, 5, 6, 7, 8, 9].map((n): [HotkeyId, string] => [
        `session-${n}` as HotkeyId,
        NUMBERED,
    ]),
    ["palette", "it is open already"],
]);

/** What the palette lists from, read when it opens and as it is typed into. */
export interface PaletteInput {
    /** What is typed in its box. */
    text: string;
    words: Words;
    style: Style | undefined;
    projects: Project[];
    /** The time snoozes are looked at, in milliseconds, as the sidebar's (`snoozeNow`). */
    now: number;
    /** The sessions opened last, newest first (`recentSessions`). */
    recent: number[];
    /** The last answer of `find` for typed words; `null` while none has come. */
    found: Found[] | null;
    /** What the shortcuts' guards ask, read as the palette opened (`hotkeysNow`). */
    hotkeys: HotkeysNow;
    /** The actions offered where the open session is: its repository's and the general ones. */
    actions: Action[];
    /** The saved prompts. */
    templates: Template[];
    /** Whether a message box is on screen for a prompt to go into (`promptBox`). */
    promptBox: boolean;
}

/** The words typed, in lower case. */
export function typedWords(text: string): string[] {
    return text.toLowerCase().split(/\s+/).filter(Boolean);
}

/** Whether Go to waits for `find`'s first answer, holding its room meanwhile. */
export function goWaits(text: string, found: Found[] | null): boolean {
    return found === null && typedWords(text).length > 0;
}

/**
 * Every row the palette lists, section by section: Go to, Shortcuts, Actions, Prompts,
 * Settings, at most `MOST_PER_SECTION` each, then with words typed the row that searches what
 * was said for them.
 */
export function paletteEntries(input: PaletteInput): PaletteEntry[] {
    const typed = typedWords(input.text);
    const sections = [
        goEntries(input, typed),
        ranked(shortcutEntries(input.hotkeys), typed),
        ranked(actionEntries(input), typed),
        ranked(promptEntries(input), typed),
        ranked(settingsEntries(input, typed.length > 0), typed),
    ];
    return [
        ...sections.flatMap((entries) => entries.slice(0, MOST_PER_SECTION)),
        ...saidEntries(input.text),
    ];
}

/** A section's heading, in the style's words; `null` for the last row, which has none. */
export function sectionTitle(section: PaletteSection, words: Words): string | null {
    const titles: Record<PaletteSection, string | null> = {
        go: "Go to",
        shortcuts: words.shortcuts,
        actions: words.actions,
        prompts: capitalized(words.terms.prompts),
        settings: words.settings,
        said: null,
    };
    return titles[section];
}

/** What the palette's box says while nothing is typed in it. */
export function palettePlaceholder(words: Words): string {
    const { terms } = words;
    return `Go to ${withArticle(terms.repository)}, ${terms.task} or ${words.session}, or run anything`;
}

/** Whether every word typed is in the row's label, hint or keys, in any case. */
export function entryMatches(entry: PaletteEntry, typed: string[]): boolean {
    const fields = [entry.label, entry.hint, entry.keys.join("")].map((field) =>
        field.toLowerCase(),
    );
    return typed.every((word) => fields.some((field) => field.includes(word)));
}

/** How well a row's label answers the words: starts with them, holds them all, or neither. */
function rankOf(entry: PaletteEntry, typed: string[]): number {
    const label = entry.label.toLowerCase();
    if (label.startsWith(typed.join(" "))) {
        return 0;
    }
    return typed.every((word) => label.includes(word)) ? 1 : 2;
}

/**
 * The rows the words match (`entryMatches`): those whose label starts with them first, then
 * those whose label holds them all, then the rest, each in the order they came in. All of them,
 * as they came, with nothing typed.
 */
export function ranked(entries: PaletteEntry[], typed: string[]): PaletteEntry[] {
    if (typed.length === 0) {
        return entries;
    }
    // `sort` keeps the order of rows of one rank.
    return entries
        .filter((entry) => entryMatches(entry, typed))
        .map((entry) => ({ entry, rank: rankOf(entry, typed) }))
        .sort((one, other) => one.rank - other.rank)
        .map(({ entry }) => entry);
}

/**
 * Go to: with words typed, what `find` answered; with none, the sessions opened last that are
 * still open, but for the one on screen.
 */
function goEntries(input: PaletteInput, typed: string[]): PaletteEntry[] {
    if (typed.length === 0) {
        return recentFound(input).map((found) => foundEntry(found, input));
    }
    const first = typed[0] ?? "";
    return foundInOrder(input.found ?? [], first).map((found) => foundEntry(found, input));
}

/**
 * `found` in the core's order, open places then those put away or closed, but in each of
 * those a place whose own name or title starts with `first` comes before the others.
 */
export function foundInOrder(found: Found[], first: string): Found[] {
    const marked = (one: Found) => one.put_away || one.closed;
    const starts = (one: Found) => one.title.toLowerCase().startsWith(first);
    const inGroup = (group: Found[]) => [
        ...group.filter(starts),
        ...group.filter((one) => !starts(one)),
    ];
    return [...inGroup(found.filter((one) => !marked(one))), ...inGroup(found.filter(marked))];
}

/** The sessions opened last, the one on screen left out, as `find` would answer them. */
export function recentFound(input: PaletteInput): Found[] {
    const { projects, recent, hotkeys } = input;
    return recent
        .filter((id) => id !== hotkeys.open)
        .flatMap((id) => {
            const session = findSession(projects, id);
            const home = session && findSessionHome(projects, session);
            return session && home ? [sessionFound(session, home.project, home.task)] : [];
        });
}

/** An open session in the tree, as `find` answers one. */
function sessionFound(session: Session, project: Project, task: Task): Found {
    return {
        kind: "session",
        project: project.name,
        chats: project.chats,
        task: task.name,
        session_id: session.id,
        title: session.title,
        branch: project.chats ? null : task.branch,
        pull: task.pull?.number ?? null,
        pull_title: task.pull?.title ?? null,
        issue: task.issue,
        put_away: task.done_at !== null,
        closed: false,
    };
}

/** A task's first open session in the sidebar's order, a snoozed one only with none awake. */
function firstOpen(task: Task, now: number): Session | undefined {
    const awake = nestedSessions(awakeSessions(task.sessions, now))[0]?.session;
    return awake ?? snoozedSessions(task.sessions, now)[0];
}

/** The task of the tree a place found is in, or is. */
function taskOf(projects: Project[], found: Found): Task | undefined {
    const project = projects.find((one) => one.name === found.project);
    return project?.tasks.find((task) => task.name === found.task && !task.archived);
}

/**
 * What going to a place found does, as the sidebar would: a session opens, reopened first if
 * it is closed; a task opens its first open session in the sidebar's order, or with none open
 * starts one, as its row's button does, a put-away task brought back first, as its row offers;
 * a repository opens its New task.
 */
export function goStep(found: Found, projects: Project[], now: number): GoStep {
    if (found.kind === "session" && found.session_id !== null) {
        const sessionId = found.session_id;
        return found.closed ? { kind: "reopen", sessionId } : { kind: "open", sessionId };
    }
    if (found.kind === "project" || found.task === null) {
        return { kind: "new-task", project: found.project };
    }
    const task = taskOf(projects, found);
    const first = task && firstOpen(task, now);
    if (first) {
        return { kind: "open", sessionId: first.id };
    }
    const place = { project: found.project, task: found.task };
    return found.put_away ? { kind: "bring-back", ...place } : { kind: "new-session", ...place };
}

/** What a place is, in the style's words: a session, a task or a chat, a repository. */
function kindName(found: Found, words: Words): string {
    if (found.kind === "session") {
        return words.session;
    }
    if (found.kind === "task") {
        return found.chats ? words.chat : words.terms.task;
    }
    return words.terms.repository;
}

/** Where a place is and what it is known by: its repository, task, branch, pull request, issue. */
function placeParts(found: Found, words: Words): string[] {
    if (found.kind === "project") {
        return [];
    }
    const where = placeName(found.project, words);
    const pull = found.pull === null ? null : `#${found.pull} ${found.pull_title ?? ""}`.trim();
    return [
        found.kind === "session" && found.task !== null ? `${where} / ${found.task}` : where,
        ...(found.branch === null ? [] : [found.branch]),
        ...(pull === null ? [] : [pull]),
        ...(found.issue === null ? [] : [`issue #${found.issue}`]),
    ];
}

/** What going there does, where that is more than opening what was found. */
function stepSaid(step: GoStep, words: Words): string | null {
    const startsOne = uncapitalized(words.newSession);
    switch (step.kind) {
        case "new-session":
            return `none open: ${startsOne}`;
        case "bring-back":
            return `none open: brings it back, ${startsOne}`;
        case "new-task":
            return uncapitalized(words.startTask);
        default:
            return null;
    }
}

/** A place found as a row of Go to. */
function foundEntry(found: Found, input: PaletteInput): PaletteEntry {
    const { words } = input;
    const step = goStep(found, input.projects, input.now);
    const said = stepSaid(step, words);
    const hint = [kindName(found, words), ...placeParts(found, words), ...(said ? [said] : [])];
    const marks: PaletteMark[] = [
        ...(found.closed ? ["closed" as const] : []),
        ...(found.put_away ? ["put-away" as const] : []),
    ];
    return {
        key: `go:${found.kind}:${found.project}:${found.task ?? ""}:${found.session_id ?? ""}`,
        section: "go",
        label: found.kind === "session" ? found.title || words.untitled : found.title,
        hint: hint.join(" · "),
        icon: "",
        keys: [],
        marks,
        does: { kind: "go", step },
    };
}

/** A row that is not a place: no marks. */
function row(
    key: string,
    section: PaletteSection,
    label: string,
    does: PaletteDoes,
    more: { hint?: string; icon?: string; keys?: string[] } = {},
): PaletteEntry {
    return {
        key,
        section,
        label,
        hint: more.hint ?? "",
        icon: more.icon ?? "",
        keys: more.keys ?? [],
        marks: [],
        does,
    };
}

/** Every shortcut that would do something now, by its label and keys, but those left out. */
function shortcutEntries(now: HotkeysNow): PaletteEntry[] {
    return HOTKEYS.filter((hotkey) => !LEFT_OUT.has(hotkey.id))
        .filter((hotkey) => doesSomethingNow(hotkey.id, now))
        .map((hotkey) =>
            row(
                `hotkey:${hotkey.id}`,
                "shortcuts",
                hotkey.label,
                { kind: "hotkey", id: hotkey.id },
                {
                    keys: keyCaps(hotkey.keys),
                },
            ),
        );
}

/**
 * The repository whose actions are offered: the open session's, as its action bar is given
 * (the home of the chats for a chat's); `null` with no session open.
 */
export function actionsProject(projects: Project[], sessionId: number | null): string | null {
    const session = findSession(projects, sessionId);
    const home = session && findSessionHome(projects, session);
    return home?.project.name ?? null;
}

/**
 * The actions, each pressed as its button is, for the open session; none with no session open,
 * where the action bar does nothing. The hint says what pressing does, as the button's tooltip.
 */
function actionEntries(input: PaletteInput): PaletteEntry[] {
    const sessionId = input.hotkeys.open;
    if (sessionId === null) {
        return [];
    }
    return input.actions.map((action) =>
        row(
            `action:${action.of_project ? "own" : "all"}:${action.name}`,
            "actions",
            action.name,
            { kind: "action", sessionId, action },
            { hint: uncapitalized(actionTooltip(action, input.words)), icon: action.icon },
        ),
    );
}

/** A saved prompt's label, else the first line of what it says. */
function promptLabel(template: Template): string {
    return template.label || (template.text.split("\n")[0] ?? template.name);
}

/** The saved prompts, put into the message box on screen, never sent; none with no box. */
function promptEntries(input: PaletteInput): PaletteEntry[] {
    if (!input.promptBox) {
        return [];
    }
    return input.templates.map((template) =>
        row(
            `prompt:${template.name}`,
            "prompts",
            promptLabel(template),
            { kind: "prompt", text: template.text },
            { hint: `/${template.name}` },
        ),
    );
}

/**
 * Every tab of the settings there is in the style; with something typed, the settings in them
 * too, but for one named as its tab is, which the tab's row stands for.
 */
function settingsEntries(input: PaletteInput, typed: boolean): PaletteEntry[] {
    const { words, style } = input;
    const tabs = shownTabs(style).map((tab) =>
        row(
            `settings:${tab}`,
            "settings",
            tabLabel(tab, words),
            { kind: "settings", tab },
            {
                hint: words.settings,
            },
        ),
    );
    if (!typed) {
        return tabs;
    }
    const entries = settingsIndex(words, style)
        .filter((entry) => entry.label !== tabLabel(entry.tab, words))
        .map((entry) =>
            row(
                `setting:${entry.tab}:${entry.usageTab ?? ""}:${entry.label}`,
                "settings",
                entry.label,
                { kind: "setting", entry },
                { hint: `${tabLabel(entry.tab, words)}: ${entry.hint}` },
            ),
        );
    return [...tabs, ...entries];
}

/** With words typed, the row that opens the search of what was said (⌘⇧F) with them. */
function saidEntries(text: string): PaletteEntry[] {
    const words = text.trim();
    if (words === "") {
        return [];
    }
    const keys = HOTKEYS.find((hotkey) => hotkey.id === "search")?.keys;
    return [
        row(
            "said",
            "said",
            `Search what was said for “${words}”`,
            { kind: "said", words },
            {
                keys: keys === undefined ? [] : keyCaps(keys),
            },
        ),
    ];
}

/** What a key pressed in the palette's box does: move the arrows, run their row, or wait. */
export type PaletteKeyAction =
    | { kind: "move"; active: number }
    | { kind: "run" }
    | { kind: "wait" };

/**
 * What key `key` does in the palette's box, with the arrows on row `active` of `count`: ↑ and ↓
 * move them, round the ends, and ↩ runs their row, or waits for the core's first answer while
 * Go to `waits` for it, so that a name typed fast goes where the name says. `null` for a key
 * the box keeps.
 */
export function paletteKey(
    key: string,
    active: number,
    count: number,
    waits: boolean,
): PaletteKeyAction | null {
    switch (key) {
        case "ArrowDown":
            return { kind: "move", active: stepActive(active, 1, count) };
        case "ArrowUp":
            return { kind: "move", active: stepActive(active, -1, count) };
        case "Enter":
            return waits ? { kind: "wait" } : { kind: "run" };
        default:
            return null;
    }
}

/** The keys the line at the palette's foot lists, written as the shortcuts list writes keys. */
export function paletteKeys(): KeyHint[] {
    return [
        { keys: [[...keyCaps("arrowup"), ...keyCaps("arrowdown")].join("")], does: "move" },
        { keys: keyCaps("enter"), does: "go or run" },
        { keys: keyCaps("escape"), does: "close" },
    ];
}

/** The rows in their sections, in order, each with its place in the whole list. */
export interface PaletteGroup {
    section: PaletteSection;
    rows: { entry: PaletteEntry; at: number }[];
}

/** `entries` cut into their sections, in the order they come, each row with its place. */
export function inSections(entries: PaletteEntry[]): PaletteGroup[] {
    const groups: PaletteGroup[] = [];
    entries.forEach((entry, at) => {
        const last = groups.at(-1);
        if (last?.section === entry.section) {
            last.rows.push({ entry, at });
        } else {
            groups.push({ section: entry.section, rows: [{ entry, at }] });
        }
    });
    return groups;
}
