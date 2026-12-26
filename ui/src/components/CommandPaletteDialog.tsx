import {
    type KeyboardEvent,
    type RefObject,
    useEffect,
    useId,
    useLayoutEffect,
    useRef,
    useState,
} from "react";
import { newSession, pressAction } from "../actions";
import { api } from "../api";
import type { Action } from "../api/types";
import { scrollShowing } from "../autocomplete";
import type { HotkeysNow } from "../hotkeysNow";
import {
    actionsProject,
    activeAt,
    askedWords,
    enterWaits,
    type FoundAnswer,
    type GoStep,
    inSections,
    NOTHING_FOUND,
    type PaletteDoes,
    type PaletteEntry,
    type PaletteGroup,
    type PaletteMark,
    type PaletteRoom,
    type PaletteSection,
    paletteEntries,
    paletteKey,
    paletteKeys,
    palettePlaceholder,
    paletteRoom,
    sectionTitle,
} from "../palette";
import { promptBox } from "../promptBox";
import { skeletonWidth } from "../skeleton";
import { useStore } from "../store";
import { hotkeysNow, runHotkey } from "../useHotkeys";
import { useWords } from "../useWords";
import { Dialog } from "./Dialog";
import { KeyLine } from "./KeyLine";
import { onMacOnly } from "./OnTheMac";
import { Pill } from "./Pill";
import { goToSetting } from "./SettingsMenu";
import { Skeleton } from "./Skeleton";

/** How long typing has to pause before the core is asked, in milliseconds, as the search waits. */
const PAUSE_MS = 180;

/** No actions: one list, for a palette with no session open. */
const NO_ACTIONS: Action[] = [];

/** What a place's marks say. */
const MARKS: Record<PaletteMark, string> = { closed: "closed", "put-away": "put away" };

/**
 * The command palette (⌘K): one box, and one list in sections that goes to any repository, task
 * or session and runs any shortcut, action, saved prompt or setting. What it lists, and what a
 * row does, is decided in `palette.ts`; this draws it and does it. Drawn only while open, so
 * that it opens anew each time, with nothing typed.
 */
export function CommandPaletteDialog() {
    const open = useStore((state) => state.paletteOpen);
    return open ? <Palette /> : null;
}

/** What the palette reads once, as it opens, before it takes the keyboard from where it was. */
interface Opened {
    hotkeys: HotkeysNow;
    /** Whether a message box is on screen for a saved prompt (`promptBox`). */
    promptBox: boolean;
    /** The repository whose actions are offered (`actionsProject`). */
    actionsOf: string | null;
    /** What had the keyboard: given it back as the palette closes. */
    had: Element | null;
}

function opening(): Opened {
    const state = useStore.getState();
    const hotkeys = hotkeysNow();
    return {
        hotkeys,
        promptBox: promptBox(state) !== null,
        actionsOf: actionsProject(state.projects, hotkeys.open),
        had: document.activeElement,
    };
}

/**
 * What the core found, with the words it was asked for: the last answer, kept until the next,
 * which `palette.ts` lists only while it is for the words typed; `null` before the first.
 */
function useFind(text: string): FoundAnswer | null {
    const [found, setFound] = useState<FoundAnswer | null>(null);
    const asked = askedWords(text);
    useEffect(() => {
        if (asked === "") {
            return;
        }
        // An answer for words the box no longer holds is dropped.
        let current = true;
        const timer = setTimeout(() => {
            api.find(asked).then(
                (hits) => current && setFound({ words: asked, hits }),
                () => current && setFound({ words: asked, hits: [] }),
            );
        }, PAUSE_MS);
        return () => {
            current = false;
            clearTimeout(timer);
        };
    }, [asked]);
    return found;
}

/**
 * The actions offered in repository `project`, from the store, where the action bar keeps
 * them: there as the palette opens, and read again for it then. `null` while they are first
 * read; none with no session open.
 */
function useActions(project: string | null): Action[] | null {
    // A window elsewhere is not served the actions, nor running one.
    const mine = project !== null && !onMacOnly("actions") ? project : null;
    const actions = useStore((state) =>
        mine === null ? NO_ACTIONS : (state.actionsOf[mine] ?? null),
    );
    useEffect(() => {
        if (mine !== null) {
            void useStore.getState().readActions(api, mine);
        }
    }, [mine]);
    return actions;
}

/** The id of the row at `place` in the list `listId`, which the box points at as the arrows move. */
function rowId(listId: string, place: number): string {
    return `${listId}-row-${place}`;
}

/** Gives the keyboard back to what had it before the palette opened, if it is still there. */
function giveBack(had: Element | null) {
    if (had instanceof HTMLElement && had.isConnected && document.activeElement !== had) {
        had.focus();
    }
}

/**
 * Goes where a row of Go to says, as the sidebar would; a link asked about goes the same way
 * (`LinkDialog`). What went wrong is said.
 */
export function goTo(step: GoStep) {
    const { open, refresh, report, bringBack, startNew } = useStore.getState();
    switch (step.kind) {
        case "open":
            open(api, step.sessionId).catch(report);
            return;
        case "reopen":
            // A closed session is put back in the sidebar before it can be shown.
            api.sessionReopen(step.sessionId)
                .then(() => refresh(api))
                .then(() => open(api, step.sessionId))
                .catch(report);
            return;
        case "new-session":
            void newSession(step.project, step.task);
            return;
        case "bring-back":
            bringBack(api, step.project, step.task)
                .then(() => newSession(step.project, step.task))
                .catch(report);
            return;
        case "new-task":
            startNew(step.project);
            return;
    }
}

/** Does what a row says. */
function act(does: PaletteDoes) {
    const { putPrompt, showSettings, showSearch } = useStore.getState();
    switch (does.kind) {
        case "go":
            return goTo(does.step);
        case "hotkey":
            return runHotkey(does.id);
        case "action":
            return pressAction(does.sessionId, does.action);
        case "prompt":
            return putPrompt(does.text);
        case "settings":
            return showSettings(true, does.tab);
        case "setting":
            return goToSetting(does.entry);
        case "said":
            return showSearch(true, does.words);
    }
}

/**
 * Closes the palette, then on the next frame, with no dialog open, does what `does` says, if
 * anything. The keyboard goes back where it was first, so that a shortcut, an action or a
 * prompt acts where the user was, as its keys would, and a dialog opened goes back there when
 * it closes; but not for Go to, where it is left to the session opened, as the search leaves
 * it, so that the row shortcuts act on that one and not on the row that had it.
 */
function leave(had: Element | null, does: PaletteDoes | null) {
    useStore.getState().showPalette(false);
    requestAnimationFrame(() => {
        if (does?.kind !== "go") {
            giveBack(had);
        }
        if (does !== null) {
            act(does);
        }
    });
}

/**
 * The rows the palette lists now, from the store and what it read, and the room it holds for
 * what is still read.
 */
function useEntries(opened: Opened, text: string) {
    const words = useWords();
    const style = useStore((state) => state.settings?.style);
    const phoneApp = useStore((state) => state.phone?.shown === true);
    const projects = useStore((state) => state.projects);
    const now = useStore((state) => state.snoozeNow);
    const recent = useStore((state) => state.recentSessions);
    const templates = useStore((state) => state.templates);
    const found = useFind(text);
    const actions = useActions(opened.actionsOf);
    const input = {
        text,
        words,
        style,
        phoneApp,
        projects,
        now,
        recent,
        found,
        hotkeys: opened.hotkeys,
        actions,
        templates,
        promptBox: opened.promptBox,
    };
    return { entries: paletteEntries(input), room: paletteRoom(input) };
}

/**
 * Keeps the row the arrows are on in sight by scrolling the list alone, the first row of a
 * section with its heading.
 */
function useInSight(list: RefObject<HTMLDivElement | null>, activeId: string) {
    useLayoutEffect(() => {
        const shown = list.current;
        const row = document.getElementById(activeId);
        if (!(shown && row)) {
            return;
        }
        const headed = row.previousElementSibling?.classList.contains("palette-heading");
        const top = headed && row.parentElement ? row.parentElement.offsetTop : row.offsetTop;
        const view = { scroll: shown.scrollTop, height: shown.clientHeight };
        shown.scrollTop = scrollShowing(view, top, row.offsetTop + row.offsetHeight - top);
    }, [list, activeId]);
}

/**
 * Which row the arrows are on: the first until they are moved, then the row they were moved
 * to, by its key, wherever rows arriving meanwhile put it (`activeAt`); the first again as the
 * words change (`restart`). What the box's keys do with the rows (`paletteKey`): ↩ that has
 * to wait for what is read (`enterWaits`) runs the row once it has come, unless the arrows
 * move meanwhile.
 */
function useActiveRow(
    entries: PaletteEntry[],
    room: PaletteRoom,
    run: (entry: PaletteEntry | undefined) => void,
) {
    const [moved, setMoved] = useState<string | null>(null);
    const [pending, setPending] = useState(false);
    const at = activeAt(entries, moved);
    const waits = enterWaits(entries, moved, room);
    useEffect(() => {
        if (pending && !waits) {
            setPending(false);
            run(entries[at]);
        }
    });
    const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
        const action = event.nativeEvent.isComposing
            ? null
            : paletteKey(event.key, at, entries.length, waits);
        if (action === null) {
            return;
        }
        event.preventDefault();
        if (action.kind === "move") {
            setMoved(entries[action.active]?.key ?? null);
            setPending(false);
        } else if (action.kind === "wait") {
            setPending(true);
        } else {
            run(entries[at]);
        }
    };
    const restart = () => {
        setMoved(null);
        setPending(false);
    };
    return { at, waits, onKeyDown, restart };
}

function Palette() {
    const words = useWords();
    const [opened] = useState(opening);
    const [text, setText] = useState("");
    const { entries, room } = useEntries(opened, text);
    const run = (entry: PaletteEntry | undefined) => {
        if (entry) {
            leave(opened.had, entry.does);
        }
    };
    const { at, waits, onKeyDown, restart } = useActiveRow(entries, room, run);
    const id = useId();
    const list = useRef<HTMLDivElement>(null);
    useInSight(list, rowId(id, at));
    return (
        <Dialog
            title="Go to or run"
            size="medium"
            fixedHeight={true}
            panes={true}
            closeOnBackdrop={true}
            onClose={() => leave(opened.had, null)}
            aside={<KeyLine hints={paletteKeys()} />}
        >
            <div className="palette-top">
                <input
                    className="palette-box"
                    type="text"
                    role="combobox"
                    aria-label="Go to or run"
                    aria-expanded="true"
                    aria-controls={`${id}-list`}
                    aria-autocomplete="list"
                    aria-activedescendant={entries.length > 0 ? rowId(id, at) : undefined}
                    autoComplete="off"
                    autoCapitalize="off"
                    autoCorrect="off"
                    spellCheck={false}
                    placeholder={palettePlaceholder(words)}
                    value={text}
                    onChange={(event) => {
                        setText(event.target.value);
                        restart();
                    }}
                    onKeyDown={onKeyDown}
                />
            </div>
            <div
                ref={list}
                id={`${id}-list`}
                className="palette-list"
                role="listbox"
                aria-label="Go to or run"
                aria-busy={waits}
            >
                <Sections groups={inSections(entries, room)} active={at} listId={id} onRun={run} />
            </div>
        </Dialog>
    );
}

interface SectionsProps {
    groups: PaletteGroup[];
    active: number;
    /** What the rows' and headings' ids start with. */
    listId: string;
    onRun(entry: PaletteEntry): void;
}

/**
 * The list's sections, each under its heading: its rows, the room it holds while they are read
 * (`HeldRows`), or Go to's line that nothing was found.
 */
function Sections({ groups, active, listId, onRun }: SectionsProps) {
    const words = useWords();
    return (
        <>
            {groups.map((group) => {
                const title = sectionTitle(group.section, words);
                const headingId = `${listId}-${group.section}`;
                return (
                    // biome-ignore lint/a11y/useSemanticElements: a group of a listbox's options, which a fieldset cannot be
                    <div
                        key={group.section}
                        role="group"
                        className="palette-section"
                        aria-labelledby={title === null ? undefined : headingId}
                    >
                        {title !== null && (
                            <p id={headingId} className="palette-heading">
                                {title}
                            </p>
                        )}
                        <GroupRows group={group} active={active} listId={listId} onRun={onRun} />
                    </div>
                );
            })}
        </>
    );
}

interface GroupRowsProps {
    group: PaletteGroup;
    active: number;
    listId: string;
    onRun(entry: PaletteEntry): void;
}

/** What one section holds under its heading. */
function GroupRows({ group, active, listId, onRun }: GroupRowsProps) {
    if (group.kind === "held") {
        return <HeldRows section={group.section} rows={group.rows} />;
    }
    if (group.kind === "none") {
        return (
            <div
                className="palette-row palette-none"
                role="option"
                // Said, never run: the arrows pass it by, as it is no row of the list.
                tabIndex={-1}
                aria-selected={false}
                aria-disabled={true}
            >
                <span className="palette-hint">{NOTHING_FOUND}</span>
            </div>
        );
    }
    return (
        <>
            {group.rows.map(({ entry, at }) => (
                <Row
                    key={entry.key}
                    id={rowId(listId, at)}
                    entry={entry}
                    active={at === active}
                    onRun={() => onRun(entry)}
                />
            ))}
        </>
    );
}

/** Rows as tall as a section's own, in their place while they are read. */
function HeldRows({ section, rows }: { section: PaletteSection; rows: number }) {
    return (
        <>
            {Array.from({ length: rows }, (_, at) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: the rows are alike and never move.
                <div key={`${section}-${at}`} className="palette-row" aria-hidden="true">
                    <span className="palette-label">
                        <Skeleton width={skeletonWidth(at, 28, 8)} />
                    </span>
                    <span className="palette-hint">
                        <Skeleton width={skeletonWidth(at, 40, 10)} />
                    </span>
                </div>
            ))}
        </>
    );
}

interface RowProps {
    id: string;
    entry: PaletteEntry;
    active: boolean;
    onRun(): void;
}

/** One row: its sign, label and marks, the quieter hint, and the keys that do the same. */
function Row({ id, entry, active, onRun }: RowProps) {
    return (
        // biome-ignore lint/a11y/useKeyWithClickEvents: the box takes the keys, and points at the row it is on
        <div
            id={id}
            role="option"
            // Reachable by the arrows, through the box; never a stop of its own.
            tabIndex={-1}
            className="palette-row"
            aria-selected={active}
            // A click keeps the keyboard in the box until the row has run.
            onMouseDown={(event) => event.preventDefault()}
            onClick={onRun}
        >
            {entry.icon && (
                <span className="palette-icon" aria-hidden="true">
                    {entry.icon}
                </span>
            )}
            <span className="palette-label">{entry.label}</span>
            {entry.marks.map((mark) => (
                <Pill key={mark}>{MARKS[mark]}</Pill>
            ))}
            <span className="palette-hint">{entry.hint}</span>
            {entry.keys.length > 0 && (
                <span className="palette-keys">
                    {entry.keys.map((cap) => (
                        <kbd key={cap}>{cap}</kbd>
                    ))}
                </span>
            )}
        </div>
    );
}
