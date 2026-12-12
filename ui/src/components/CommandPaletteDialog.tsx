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
import type { Action, Found } from "../api/types";
import { scrollShowing } from "../autocomplete";
import type { HotkeysNow } from "../hotkeysNow";
import {
    actionsProject,
    type GoStep,
    goWaits,
    inSections,
    type PaletteDoes,
    type PaletteEntry,
    type PaletteGroup,
    type PaletteMark,
    paletteEntries,
    paletteKey,
    paletteKeys,
    palettePlaceholder,
    sectionTitle,
} from "../palette";
import { promptBox } from "../promptBox";
import { skeletonWidth } from "../skeleton";
import { useStore } from "../store";
import { hotkeysNow, runHotkey } from "../useHotkeys";
import { useWords } from "../useWords";
import { Dialog } from "./Dialog";
import { KeyLine } from "./KeyLine";
import { Pill } from "./Pill";
import { goToSetting } from "./SettingsMenu";
import { Skeleton } from "./Skeleton";

/** How long typing has to pause before the core is asked, in milliseconds, as the search waits. */
const PAUSE_MS = 180;

/** How many rows Go to holds while the core is first asked. */
const SKELETON_ROWS = 3;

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

/** What the core found for the words typed: the last answer, kept until the next; `null` before one. */
function useFind(text: string): Found[] | null {
    const [found, setFound] = useState<Found[] | null>(null);
    useEffect(() => {
        if (text.trim() === "") {
            return;
        }
        // An answer for words the box no longer holds is dropped.
        let current = true;
        const timer = setTimeout(() => {
            api.find(text).then(
                (hits) => current && setFound(hits),
                () => current && setFound([]),
            );
        }, PAUSE_MS);
        return () => {
            current = false;
            clearTimeout(timer);
        };
    }, [text]);
    return found;
}

/** The actions offered in repository `project`, as its action bar reads them; `null` while read. */
function useActions(project: string | null): Action[] | null {
    const [actions, setActions] = useState<Action[] | null>(project === null ? [] : null);
    useEffect(() => {
        if (project === null) {
            return;
        }
        let current = true;
        api.actions(project).then(
            (offered) => current && setActions(offered),
            (error: unknown) => {
                if (current) {
                    setActions([]);
                    useStore.getState().report(error);
                }
            },
        );
        return () => {
            current = false;
        };
    }, [project]);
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

/** Goes where a row of Go to says, as the sidebar would. What went wrong is said. */
function goTo(step: GoStep) {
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
 * Closes the palette, then on the next frame, with the keyboard back where it was and no
 * dialog open, does what `does` says, if anything: so a shortcut acts as its keys would.
 */
function leave(had: Element | null, does: PaletteDoes | null) {
    useStore.getState().showPalette(false);
    requestAnimationFrame(() => {
        giveBack(had);
        if (does !== null) {
            act(does);
        }
    });
}

/** The rows the palette lists now, from the store and what it read. */
function useEntries(opened: Opened, text: string, found: Found[] | null, actions: Action[]) {
    const words = useWords();
    const style = useStore((state) => state.settings?.style);
    const projects = useStore((state) => state.projects);
    const now = useStore((state) => state.snoozeNow);
    const recent = useStore((state) => state.recentSessions);
    const templates = useStore((state) => state.templates);
    return paletteEntries({
        text,
        words,
        style,
        projects,
        now,
        recent,
        found,
        hotkeys: opened.hotkeys,
        actions,
        templates,
        promptBox: opened.promptBox,
    });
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
 * Which row the arrows are on, back on the first as the words change (`restart`), and what the
 * box's keys do with the rows (`paletteKey`). ↩ before the core's first answer runs the row the
 * arrows are on once it has come.
 */
function useActiveRow(
    entries: PaletteEntry[],
    waits: boolean,
    run: (entry: PaletteEntry | undefined) => void,
) {
    const [active, setActive] = useState(0);
    const [enterWaits, setEnterWaits] = useState(false);
    const at = Math.min(active, entries.length - 1);
    useEffect(() => {
        if (enterWaits && !waits) {
            setEnterWaits(false);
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
            setActive(action.active);
        } else if (action.kind === "wait") {
            setEnterWaits(true);
        } else {
            run(entries[at]);
        }
    };
    const restart = () => {
        setActive(0);
        setEnterWaits(false);
    };
    return { at, onKeyDown, restart };
}

function Palette() {
    const words = useWords();
    const [opened] = useState(opening);
    const [text, setText] = useState("");
    const found = useFind(text);
    const actions = useActions(opened.actionsOf);
    const entries = useEntries(opened, text, found, actions ?? []);
    const waits = goWaits(text, found);
    const run = (entry: PaletteEntry | undefined) => {
        if (entry) {
            leave(opened.had, entry.does);
        }
    };
    const { at, onKeyDown, restart } = useActiveRow(entries, waits, run);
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
                aria-busy={waits || actions === null}
            >
                {/* Held back while the actions are read, a moment, so that they do not push
                    what is below them down as they come. */}
                {actions !== null && (
                    <Sections
                        groups={inSections(entries)}
                        goWaits={waits}
                        active={at}
                        listId={id}
                        onRun={run}
                    />
                )}
            </div>
        </Dialog>
    );
}

interface SectionsProps {
    groups: PaletteGroup[];
    /** Whether Go to holds its room for the core's first answer. */
    goWaits: boolean;
    active: number;
    /** What the rows' and headings' ids start with. */
    listId: string;
    onRun(entry: PaletteEntry): void;
}

/** The list's sections, each under its heading; Go to's room held while it is first read. */
function Sections({ groups, goWaits, active, listId, onRun }: SectionsProps) {
    const words = useWords();
    return (
        <>
            {goWaits && <GoSkeleton title={sectionTitle("go", words) ?? ""} />}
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
                        {group.rows.map(({ entry, at }) => (
                            <Row
                                key={entry.key}
                                id={rowId(listId, at)}
                                entry={entry}
                                active={at === active}
                                onRun={() => onRun(entry)}
                            />
                        ))}
                    </div>
                );
            })}
        </>
    );
}

/** Go to's heading and rows as tall as its own, while the core is first asked. */
function GoSkeleton({ title }: { title: string }) {
    return (
        <div className="palette-section" aria-hidden="true">
            <p className="palette-heading">{title}</p>
            {Array.from({ length: SKELETON_ROWS }, (_, at) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: the rows are alike and never move.
                <div key={at} className="palette-row">
                    <span className="palette-label">
                        <Skeleton width={skeletonWidth(at, 28, 8)} />
                    </span>
                    <span className="palette-hint">
                        <Skeleton width={skeletonWidth(at, 40, 10)} />
                    </span>
                </div>
            ))}
        </div>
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
