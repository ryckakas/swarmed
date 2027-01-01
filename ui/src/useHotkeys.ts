import { useEffect } from "react";
import {
    addProject,
    answerRequest,
    highlightFocusedRow,
    moveFocusedRow,
    newSession,
    pinFocusedRow,
    type RequestAnswer,
    rowInHandNow,
    snoozeFocusedRow,
} from "./actions";
import { agentNow } from "./agentsNow";
import { api } from "./api";
import type { Project } from "./api/types";
import { inSidebarOrder } from "./chats";
import { remoteWindow } from "./components/OnTheMac";
import { planToggled, takesPlan } from "./components/options";
import { quoteSelected } from "./components/QuoteButton";
import { focusSide } from "./components/SideChat";
import { standing } from "./deciding";
import { guideSteps } from "./guide";
import { type HotkeyId, letsGoOf, matchHotkey, stepThrough, worksInSessionWindow } from "./hotkeys";
import {
    doesSomethingNow,
    type HotkeysNow,
    hotkeysRead,
    readOnce,
    TEXT_NORMAL,
    TEXT_RANGE,
} from "./hotkeysNow";
import { issuesRepository } from "./issues";
import { memoriesRepository } from "./memories";
import { type ShortcutRequest, shortcutRequest } from "./pending";
import { promptBox } from "./promptBox";
import { leftToMac } from "./remoteAccess";
import { draftKey } from "./reviewing";
import { awakeSessions, snoozed } from "./snooze";
import { useStore } from "./store";
import { toItems } from "./transcript";
import { findSession, findSessionHome, nestedSessions } from "./tree";

/** How far the text size shortcuts step, in percent. */
const TEXT_STEP = 10;

/** The ids of the sessions in the order the sidebar lists them, the snoozed ones left out. */
function sessionIds(projects: Project[], now: number): number[] {
    return inSidebarOrder(projects)
        .flatMap((project) => project.tasks)
        .filter((task) => !task.archived)
        .flatMap((task) => nestedSessions(awakeSessions(task.sessions, now)))
        .map(({ session }) => session.id);
}

function openSession(id: number | null) {
    if (id !== null) {
        void useStore.getState().open(api, id);
    }
}

/** The open session with its task and project, if a session is open. */
function current() {
    const { projects, selectedSessionId } = useStore.getState();
    const session = findSession(projects, selectedSessionId);
    const home = session && findSessionHome(projects, session);
    return session && home ? { session, ...home } : null;
}

/**
 * The session `by` steps from the focused one in the sidebar's order, passing over those the
 * other panes and the sessions' own windows show, which are on screen already: what ⌘[ and ⌘]
 * open. `null` for none, or for the focused one itself, which is open already.
 */
function stepTarget(by: number): number | null {
    const { projects, selectedSessionId, snoozeNow, panes, windowed } = useStore.getState();
    const others = [...panes, ...windowed].filter((id) => id !== selectedSessionId);
    const ids = sessionIds(projects, snoozeNow).filter((id) => !others.includes(id));
    const target = stepThrough(ids, selectedSessionId, by);
    return target === selectedSessionId ? null : target;
}

/**
 * The first session after the focused one in the sidebar's order, going round, that is not on
 * screen, in a pane or a window of its own: what ⌘\\ puts beside it.
 */
function nextOffScreen(): number | null {
    const { projects, selectedSessionId, snoozeNow, panes, windowed } = useStore.getState();
    const ids = sessionIds(projects, snoozeNow);
    const at = selectedSessionId === null ? -1 : ids.indexOf(selectedSessionId);
    const after = [...ids.slice(at + 1), ...ids.slice(0, at + 1)];
    return after.find((id) => !(panes.includes(id) || windowed.includes(id))) ?? null;
}

/** The sessions that need the user or hold an unread answer; a snoozed one waits. */
function waitingIds(): number[] {
    const { projects, snoozeNow } = useStore.getState();
    return projects
        .flatMap((project) => project.tasks)
        .flatMap((task) => task.sessions)
        .filter((session) => !snoozed(session, snoozeNow))
        .filter((session) => standing(session) === "waiting" || session.unread)
        .map((session) => session.id);
}

/** Opens the next session that needs the user or holds an unread answer. */
function nextWaiting() {
    openSession(stepThrough(waitingIds(), useStore.getState().selectedSessionId, 1));
}

/** A request of the open session a shortcut answers, with the session's id. */
type Pending = ShortcutRequest & { id: number };

/** The open session's requests ⌘↩ would allow and ⌘⌫ deny, read from one list of its items. */
interface Requests {
    allow: Pending | null;
    deny: Pending | null;
}

function requestsNow(): Requests {
    const { selectedSessionId: id, events } = useStore.getState();
    if (id === null) {
        return { allow: null, deny: null };
    }
    const items = toItems(events[id] ?? []);
    const of = (request: ShortcutRequest | null) => request && { id, ...request };
    return { allow: of(shortcutRequest(items, true)), deny: of(shortcutRequest(items, false)) };
}

/** Allows request `pending`, or with `allow` false denies it. */
function answer(pending: Pending | null, allow: boolean) {
    if (!pending) {
        return;
    }
    const { id, requestId, refusal } = pending;
    const { report } = useStore.getState();
    const as: RequestAnswer = allow ? { kind: "allow" } : { kind: "deny", refusal };
    answerRequest(id, requestId, as, as.kind).catch(report);
}

/**
 * Puts the open session into plan mode, or back to how new sessions start; nothing on an agent
 * without plan mode (`takesPlan`).
 */
function togglePlan() {
    const session = current()?.session;
    const agent = session && agentNow(session.agent);
    if (!(session && takesPlan(agent))) {
        return;
    }
    const { settings, configure } = useStore.getState();
    const usual = settings?.default_supervision;
    void configure(api, session.id, planToggled(session, agent, usual, remoteWindow()));
}

function resize(by: number | null) {
    const { settings, changeSettings } = useStore.getState();
    const now = settings?.text_scale ?? TEXT_NORMAL;
    const wanted = by === null ? TEXT_NORMAL : now + by;
    const text_scale = Math.min(TEXT_RANGE.max, Math.max(TEXT_RANGE.min, wanted));
    void changeSettings(api, { text_scale });
}

function openTask(where: "editor" | "browser") {
    const open = current();
    if (!open) {
        return;
    }
    const { project, task } = open;
    const opened =
        where === "editor"
            ? api.taskOpenEditor(project.name, task.name)
            : api.taskOpenUrl(project.name, task.name);
    opened.catch(useStore.getState().report);
}

function focusMessage() {
    const store = useStore.getState();
    const id = store.selectedSessionId;
    if (id !== null && store.terminalsOpen.includes(id)) {
        store.toggleTerminal(id);
    }
    // After the message box is back on screen, if the terminal had its place: the focused
    // pane's, where several sessions are on screen.
    const pane = id === null ? "" : `[data-session="${id}"] `;
    requestAnimationFrame(() => {
        document.querySelector<HTMLTextAreaElement>(`${pane}.composer-box textarea`)?.focus();
    });
}

function showShortcuts() {
    useStore.getState().showBanner("shortcuts");
}

/**
 * Starts picking an element on the page of the task on screen, opening the Browser pane for it,
 * or stops a pick under way.
 */
function pickElement() {
    const { picking, report, toggleBrowser, askToPick } = useStore.getState();
    if (picking) {
        void api.browserPickEnd(picking.task).catch(report);
        return;
    }
    const shown = current();
    if (shown) {
        toggleBrowser(shown.task.id, true);
        askToPick(true);
    }
}

/**
 * The guide of the pull request on screen, by its `draftKey`, and how many steps it has: only
 * while its Guide tab is shown, and a guide is there to step through.
 */
function guideShown(): { key: string; count: number } | null {
    const { reviewing, reviewViews, guides } = useStore.getState();
    const view = reviewing === null ? undefined : reviewViews[reviewing.project];
    if (reviewing === null || view?.tab !== "guide" || view.picked === null) {
        return null;
    }
    const key = draftKey(reviewing.project, view.picked);
    const guide = guides[key]?.guide;
    return guide ? { key, count: guideSteps(guide).length } : null;
}

function stepGuideShown(by: number) {
    const shown = guideShown();
    if (shown) {
        useStore.getState().stepGuide(shown.key, by, shown.count);
    }
}

/** The guide on screen with the step it is at, as `stepGuide` counts them; `null` for none. */
function guideAt(): HotkeysNow["guide"] {
    const shown = guideShown();
    return shown && { at: useStore.getState().guideAt[shown.key] ?? 0, count: shown.count };
}

/** The repository whose issues ⌘⇧I lists. */
function issuesOf(): string | null {
    const { projects, selectedSessionId, draftProject } = useStore.getState();
    return issuesRepository(projects, selectedSessionId, draftProject);
}

/**
 * The repository whose pull requests ⌘⇧U shows: the one whose pull requests are on screen, if
 * they are, stays.
 */
function pullsOf(): string | null {
    const { projects, selectedSessionId, draftProject, reviewing } = useStore.getState();
    return issuesRepository(projects, selectedSessionId, reviewing?.project ?? draftProject);
}

/** The repository whose Claude Code memories ⌘⇧K shows: the open session's, if it has any. */
function memoriesOf(): string | null {
    const { projects, selectedSessionId } = useStore.getState();
    return memoriesRepository(projects, selectedSessionId);
}

/**
 * Whether holding the key to talk would listen now: voice input on this Mac and turned on, and
 * a message box on screen for the words (`promptBox`).
 */
function dictatesNow(): boolean {
    const state = useStore.getState();
    const on = state.dictationAvailable === true && state.settings?.voice_input === true;
    return on && promptBox(state) !== null;
}

/**
 * What a shortcut's guard and its action read of the window, at one moment, each part read the
 * first time it is asked for (`hotkeysRead`): a shortcut pressed reads only what its own guard
 * asks, and its action acts on what the guard saw.
 */
interface Readings {
    /** What the guards ask (`doesSomethingNow`). */
    now: HotkeysNow;
    /** The requests ⌘↩ and ⌘⌫ answer, read once for the guard and the answer alike. */
    requests(): Requests;
}

/**
 * The window's readings now, by the same helpers the actions use, so that whether a shortcut is
 * offered and whether it acts never disagree.
 */
function readings(): Readings {
    const open = readOnce(current);
    const requests = readOnce(requestsNow);
    const now = hotkeysRead({
        open: () => open()?.session.id ?? null,
        takesPlan: () => {
            const shown = open();
            return shown !== null && takesPlan(agentNow(shown.session.agent));
        },
        conversation: () => open()?.session.interactive === false,
        picking: () => useStore.getState().picking !== null,
        panes: () => useStore.getState().panes,
        previous: () => stepTarget(-1),
        next: () => stepTarget(1),
        offScreen: nextOffScreen,
        waiting: () => waitingIds().length > 0,
        row: rowInHandNow,
        issuesOf,
        pullsOf,
        memoriesOf,
        toAllow: () => requests().allow !== null,
        toDeny: () => requests().deny !== null,
        guide: guideAt,
        textScale: () => useStore.getState().settings?.text_scale ?? TEXT_NORMAL,
        dictates: dictatesNow,
        serves: () => (command) => !leftToMac(api.remote, command),
    });
    return { now, requests };
}

/**
 * What the shortcuts' guards ask of the window now (`doesSomethingNow`), every part read at
 * once: what the palette offers is of the moment it opened, before it took the keyboard from
 * the row that had it.
 */
export function hotkeysNow(): HotkeysNow {
    return { ...readings().now };
}

/**
 * What each shortcut does, given what its guard read. Those that act on a session do nothing
 * when none is open.
 */
const ACTIONS: Partial<Record<HotkeyId, (read: Readings) => void>> = {
    "new-task": () => useStore.getState().startNew(),
    "new-session": () => {
        const open = current();
        if (open) {
            void newSession(open.project.name, open.task.name);
        }
    },
    "add-repository": () => void addProject(),
    "close-session": () => {
        const open = current();
        if (open) {
            useStore.getState().askToClose(open.session.id);
        }
    },
    "rename-session": () => {
        const open = current();
        if (open) {
            useStore.getState().askToRename(open.session.id);
        }
    },
    "previous-session": (read) => openSession(read.now.previous),
    "next-session": (read) => openSession(read.now.next),
    split: (read) => void useStore.getState().toggleSplit(api, read.now.offScreen),
    "arrange-panes": () => useStore.getState().nextArrangement(),
    "previous-pane": () => useStore.getState().stepPane(-1),
    "next-pane": () => useStore.getState().stepPane(1),
    "next-waiting": nextWaiting,
    "move-up": () => void moveFocusedRow(-1),
    "move-down": () => void moveFocusedRow(1),
    pin: () => void pinFocusedRow(),
    highlight: highlightFocusedRow,
    snooze: snoozeFocusedRow,
    search: () => useStore.getState().showSearch(!useStore.getState().searchOpen),
    palette: () => useStore.getState().showPalette(!useStore.getState().paletteOpen),
    inbox: () => useStore.getState().showInbox(!useStore.getState().inboxOpen),
    "focus-message": focusMessage,
    "toggle-terminal": () => {
        const open = current();
        if (open) {
            useStore.getState().toggleTerminal(open.session.id);
        }
    },
    "toggle-plan": togglePlan,
    allow: (read) => answer(read.requests().allow, true),
    deny: (read) => answer(read.requests().deny, false),
    quote: () => void quoteSelected(),
    "side-chat": () => {
        const open = current();
        if (open) {
            useStore.getState().openSide(open.session.id);
            focusSide(open.session.id);
        }
    },
    "toggle-panel": () => useStore.getState().togglePanel(),
    "open-editor": () => openTask("editor"),
    "open-browser": () => openTask("browser"),
    "pick-element": pickElement,
    "open-note": () => {
        const open = current();
        if (open) {
            useStore.getState().askForNote({ project: open.project.name, task: open.task.name });
        }
    },
    issues: (read) => {
        const project = read.now.issuesOf;
        if (project !== null) {
            useStore.getState().showIssues({ project, issue: null });
        }
    },
    pulls: (read) => {
        const project = read.now.pullsOf;
        if (project !== null) {
            useStore.getState().showReviews(project);
        }
    },
    memories: (read) => {
        const project = read.now.memoriesOf;
        if (project !== null) {
            useStore.getState().showMemories(project);
        }
    },
    "guide-next": () => stepGuideShown(1),
    "guide-back": () => stepGuideShown(-1),
    "toggle-status": () => useStore.getState().toggleStatus(),
    settings: () => useStore.getState().showSettings(!useStore.getState().settingsOpen),
    shortcuts: showShortcuts,
    "text-larger": () => resize(TEXT_STEP),
    "text-smaller": () => resize(-TEXT_STEP),
    "text-reset": () => resize(null),
    // The box on screen takes it, and starts listening at its caret, or stops a run going there.
    dictate: () => useStore.getState().askToDictate(true),
};

/**
 * Does what shortcut `id` does, as pressing its keys would: nothing when it would do nothing now
 * (`doesSomethingNow`). What the palette runs a shortcut through.
 */
export function runHotkey(id: HotkeyId): void {
    run(id, readings());
}

/** Does what shortcut `id` does with what was read of the window, if that does something. */
function run(id: HotkeyId, read: Readings) {
    if (!doesSomethingNow(id, read.now)) {
        return;
    }
    const nth = /^session-(\d)$/.exec(id);
    if (nth) {
        const { projects, snoozeNow } = useStore.getState();
        const ids = sessionIds(projects, snoozeNow);
        openSession(ids[Number(nth[1]) - 1] ?? null);
        return;
    }
    ACTIONS[id]?.(read);
}

/** Shortcuts that still work while a dialog is open; the rest wait until it is closed. */
const OVER_A_DIALOG = new Set<HotkeyId>(["settings", "text-larger", "text-smaller", "text-reset"]);

const ANSWERS = new Set<HotkeyId>(["allow", "deny"]);

/** Shortcuts that step through a pull request's guide, and act only while one is shown. */
const GUIDE_STEPS = new Set<HotkeyId>(["guide-next", "guide-back"]);

/**
 * Whether a guide's shortcut has a guide to step through: one on screen, and the keyboard not
 * in a field, where a comment being written would go with its step.
 */
function guideStepsHere(event: KeyboardEvent, now: HotkeysNow): boolean {
    const field =
        event.target instanceof HTMLTextAreaElement || event.target instanceof HTMLInputElement;
    return !field && now.guide !== null;
}

/** The types of `<input>` that take no text. One not listed here counts as written into. */
const TAKES_NO_TEXT = new Set([
    "button",
    "checkbox",
    "color",
    "file",
    "image",
    "radio",
    "range",
    "reset",
    "submit",
]);

/** Whether `target` is something the keyboard writes into. */
function writtenInto(target: EventTarget | null): target is HTMLElement {
    if (target instanceof HTMLInputElement) {
        return !TAKES_NO_TEXT.has(target.type);
    }
    return (
        target instanceof HTMLTextAreaElement ||
        (target instanceof HTMLElement && target.isContentEditable)
    );
}

/** What a field is marked with that gives ⌘↩ and ⌘⌫ away: the message box alone. */
const GIVES_ANSWER_KEYS = "data-gives-answer-keys";

/**
 * Whether a key press is in a field that keeps ⌘↩ and ⌘⌫ to itself, whatever the agent waits for.
 * Someone who writes there edits the text with them or says that it is done, and would answer a
 * request unseen. So every field does, and the one that does not is marked: a new field is then
 * safe without anybody thinking of it. The terminal, the browser's page and the emulator take
 * their keys through a hidden `<textarea>`, and keep them as any field does.
 */
function keptByAField({ target }: KeyboardEvent): boolean {
    return writtenInto(target) && !target.hasAttribute(GIVES_ANSWER_KEYS);
}

/**
 * Whether a shortcut's key is left to what has the keyboard, where it means what it means there: a
 * guide's without a guide to step through, and an answer's without a request, or in a field that
 * keeps it (`kept`).
 */
function leftWhereItIs(
    id: HotkeyId,
    event: KeyboardEvent,
    now: HotkeysNow,
    kept: boolean,
): boolean {
    if (GUIDE_STEPS.has(id)) {
        return !guideStepsHere(event, now);
    }
    return ANSWERS.has(id) && (kept || !doesSomethingNow(id, now));
}

/** Shortcuts the message box acts on itself, where what is typed is: left to it here. */
const IN_THE_MESSAGE_BOX = new Set<HotkeyId>(["send-now", "send-later"]);

/**
 * Whether a key press is a shortcut for the window to act on: not one something else acted on
 * already, nor one the message box acts on itself, nor the key held to talk repeating as it is
 * held, over a dialog only those that work there, and in a session's own window only those that
 * act on its session (`worksInSessionWindow`).
 */
function forTheWindow(id: HotkeyId | null, event: KeyboardEvent): id is HotkeyId {
    if (id === null || event.isComposing || event.defaultPrevented || IN_THE_MESSAGE_BOX.has(id)) {
        return false;
    }
    // A key held repeats its press: the key held to talk listens once, until it is let go of.
    if (id === "dictate" && event.repeat) {
        return false;
    }
    if (useStore.getState().windowOf !== null && !worksInSessionWindow(id)) {
        return false;
    }
    return !document.querySelector("dialog[open]") || OVER_A_DIALOG.has(id);
}

/** Letting go of any of the keys held to talk stops what holding them started. */
function onKeyUp(event: KeyboardEvent) {
    if (letsGoOf("dictate", event.key)) {
        useStore.getState().letGoOfDictation(api);
    }
}

/**
 * Lets go of what holding the key to talk started once the window can no longer hear the keys
 * let go of: it lost the keyboard, to ⌘Tab or to the system's permission prompt. A run started
 * by a click goes on: it is shown, and stopped as it was started.
 */
function onWindowLeft() {
    useStore.getState().letGoOfDictation(api);
}

/** As `onWindowLeft`, for the window hidden. */
function onVisibility() {
    if (document.visibilityState === "hidden") {
        onWindowLeft();
    }
}

/** Listens for the keyboard shortcuts for as long as the app is on screen. */
export function useHotkeys() {
    useEffect(() => {
        // Whether the key now held down was a field's: it repeats once that has closed, too, and
        // would answer then.
        let kept = false;
        const onKeyDown = (event: KeyboardEvent) => {
            kept = keptByAField(event) || (kept && event.repeat);
            const id = matchHotkey(event);
            if (!forTheWindow(id, event)) {
                return;
            }
            // Read as the guards ask, once for this press: the checks here, the guard and the
            // action share what was read.
            const read = readings();
            if (leftWhereItIs(id, event, read.now, kept)) {
                return;
            }
            if (ANSWERS.has(id)) {
                // The key is the answer and nothing else: the message box, which has the
                // keyboard while a request waits, would send its message on the same key.
                event.stopPropagation();
            }
            event.preventDefault();
            run(id, read);
        };
        // Heard on the way down, before whatever is typed into: only so can an answer keep its
        // key from the message box. The terminal keeps the keys of an answer, as any field does,
        // and cannot take another shortcut for its shell.
        window.addEventListener("keydown", onKeyDown, true);
        window.addEventListener("keyup", onKeyUp, true);
        // The window's own, not its fields': `blur` does not bubble, and is not caught here.
        window.addEventListener("blur", onWindowLeft);
        document.addEventListener("visibilitychange", onVisibility);
        return () => {
            window.removeEventListener("keydown", onKeyDown, true);
            window.removeEventListener("keyup", onKeyUp, true);
            window.removeEventListener("blur", onWindowLeft);
            document.removeEventListener("visibilitychange", onVisibility);
        };
    }, []);
}
