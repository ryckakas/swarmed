import { pressed } from "./actionbar";
import { agentNow } from "./agentsNow";
import { api } from "./api";
import { AnswerGone, AnswerLost, NotSent } from "./api/client";
import type {
    Action,
    Changes,
    Descendant,
    MarkColour,
    OutsideSession,
    SessionSetup,
    Settings,
    SiteChoice,
    Task,
} from "./api/types";
import { CLAUDE } from "./claude";
import { putAwayAsks } from "./closing";
import { remoteWindow } from "./components/OnTheMac";
import { type HighlightTarget, highlightable, highlightTarget } from "./highlights";
import type { RowInHand } from "./hotkeysNow";
import {
    moveTarget,
    type OrderTarget,
    type PinTarget,
    pinnable,
    pinnedNow,
    pinTarget,
    targetOf,
} from "./ordering";
import { takenInto } from "./outside";
import { firstOpen } from "./palette";
import { type AnswerGoing, holdsRequest, type PlanRevision, revisionPending } from "./pending";
import { withMessage } from "./pulls";
import { latestSession } from "./reviewing";
import { draftOf, messageSent, withEdited } from "./rewind";
import { scrollKey } from "./scrollSpot";
import {
    type Attached,
    delivered,
    type Goes,
    githubRead,
    NO_DRAFT,
    NOTHING_ATTACHED,
} from "./sending";
import { standing } from "./setup";
import { compactText } from "./statusline";
import { useStore } from "./store";
import { messageNumber } from "./transcript";
import { findSession, findSessionHome } from "./tree";
import { supervisionTaken } from "./unasked";

// Things the user can ask for from more than one place: a button, and a keyboard shortcut.

/**
 * Sends a message to a session, or has it wait in the session's queue while its agent is at
 * work or waiting for an answer, or its task is being set up: whatever sends a message, a
 * button as much as the message box, must not take an open request away. How it goes otherwise,
 * `goes` says. Rejects if the message could not be handed over.
 * A composer's `revision` requests that only while its exact plan is still pending, checked
 * after preparation. Other senders never take a plan request away merely because its box is open.
 */
export async function sendOrQueue(
    id: number,
    text: string,
    attached: Attached = NOTHING_ATTACHED,
    goes: Goes & { revision?: PlanRevision | undefined } = {},
): Promise<void> {
    const { revision } = goes;
    // The pull requests and issues it names are read first, so that sending waits on nothing.
    await githubRead(api, placeOf(id).home?.project.name, attached.github);
    // Looked at only now: its agent may have begun a turn while they were read, and a message
    // sent straight into it would take an open request away.
    const { session, home } = placeOf(id);
    // While its task is set up, a session waits as a busy one does: what is typed goes after.
    const state = useStore.getState();
    const revising =
        !goes.atOnce &&
        revision !== undefined &&
        state.planRevisions[id] === revision &&
        revisionPending(state.events[id], revision);
    if (revising) {
        // Claim it before delivery: another submission cannot stop the same waiting turn twice.
        state.setPlanRevision(id, null);
    }
    try {
        const status = standing(session?.status, home?.task);
        await delivered(api, status, id, text, attached, {
            ...goes,
            now: goes.now || revising,
        });
    } catch (error) {
        if (revising && useStore.getState().planRevisions[id] === undefined) {
            // A failed handover can be tried again, only if this plan still waits.
            useStore.getState().setPlanRevision(id, revision);
        }
        throw error;
    }
}

/**
 * An answer to a request a session waits on: allowed, denied with the refusal its agent is told,
 * the agent's questions answered each by its text, or a command's questions answered, `null`
 * putting them aside. Or one that starts no work to follow: a site opened in the task's browser or
 * refused, a proposed change of configuration accepted or declined, and the value of a secret
 * asked for.
 */
export type RequestAnswer =
    | { kind: "allow" }
    | { kind: "deny"; refusal: string }
    | { kind: "answers"; answers: Record<string, string> }
    | { kind: "command"; answers: Record<string, string> | null }
    | { kind: "site"; choice: SiteChoice }
    | { kind: "proposal"; accepted: boolean }
    | { kind: "secret"; value: string };

/** The answers after which the transcript stays where it is. */
const NOTHING_TO_FOLLOW: ReadonlySet<RequestAnswer["kind"]> = new Set([
    "site",
    "proposal",
    "secret",
]);

/**
 * Answers request `requestId` of session `id`, and first asks its transcript for the latest
 * message. An answer starts what the user then watches, as a message sent does: approving a
 * plan starts the work, so the transcript goes to the bottom and follows it, wherever the user
 * had scrolled to read the request. Asked at the press, before the call, so what the agent does
 * next arrives in a view that follows. Not for a proposed change of configuration, whose call
 * returned as the agent proposed it, nor for a site, which only a page of the browser waits on.
 *
 * Every way to answer a request goes through here (`actions.test.ts` holds the rest of the UI to
 * it), so that each asks for the latest, and each that the Mac did not say whether it got is noted
 * (`State.answerLost`): pressed again on what was read before, it would answer twice. For the same
 * reason a browser elsewhere notes each from the press on (`State.answersGoing`), with the button
 * it was `pressed` by: a second for the same request, by a key or where else that is drawn, does
 * nothing until the first is known not to be done. Rejects as the call does: each caller keeps its
 * own handling.
 */
export async function answerRequest(
    id: number,
    requestId: string,
    answer: RequestAnswer,
    pressed: AnswerGoing["pressed"],
): Promise<void> {
    const { answersGoing, askLatest, answerGoes, answerStands, answerLost } = useStore.getState();
    if (holdsRequest(answersGoing[id]?.[requestId])) {
        return;
    }
    if (!NOTHING_TO_FOLLOW.has(answer.kind)) {
        askLatest(scrollKey(id));
    }
    if (api.remote) {
        answerGoes(id, requestId, pressed);
    }
    let sought = false;
    try {
        const call = answered(id, requestId, answer);
        api.remote?.whenSought(call, () => {
            sought = true;
            answerStands(id, requestId, "sought");
        });
        await call;
        answerStands(id, requestId, "done");
    } catch (error) {
        answerStands(id, requestId, sought && error instanceof NotSent ? "not_done" : null);
        // Got and maybe refused, the request may wait still: read again too, or it is held for good.
        if (error instanceof AnswerLost || error instanceof AnswerGone) {
            answerLost(api, id, requestId);
        }
        throw error;
    }
}

/** The very promise of the call, by which `whenSought` knows it. */
function answered(id: number, requestId: string, answer: RequestAnswer): Promise<void> {
    switch (answer.kind) {
        case "allow":
            return api.sessionAllow(id, requestId);
        case "deny":
            return api.sessionDeny(id, requestId, answer.refusal);
        case "answers":
            return api.sessionAnswer(id, requestId, answer.answers);
        case "command":
            return api.sessionCommandAnswer(id, requestId, answer.answers);
        case "site":
            return api.browserSiteAnswer(id, requestId, answer.choice);
        case "proposal":
            return api.configAnswer(requestId, answer.accepted);
        case "secret":
            return api.configAnswerSecret(requestId, answer.value);
    }
}

/** Session `id` and where it belongs, as the store has them now. */
function placeOf(id: number) {
    const { projects } = useStore.getState();
    const session = findSession(projects, id);
    return { session, home: session && findSessionHome(projects, session) };
}

/** Moves a row of the sidebar `by` places among its siblings, then reads the tree again. */
export async function moveRow(target: OrderTarget, by: number) {
    const { refresh, report } = useStore.getState();
    try {
        await moveTarget(api, target, by);
        await refresh(api);
    } catch (error) {
        report(error);
    }
}

/** The row of the sidebar written as `target`, if it is on screen. */
function rowOf(target: OrderTarget): Element | undefined {
    const written = JSON.stringify(target);
    const rows = document.querySelectorAll(".sidebar [data-order]");
    return [...rows].find((row) => row.getAttribute("data-order") === written);
}

/** Pins a row of the sidebar above its siblings, or unpins it, then reads the tree again. */
export async function pinRow(target: PinTarget, pinned: boolean) {
    const { refresh, report } = useStore.getState();
    try {
        await pinTarget(api, target, pinned);
        await refresh(api);
    } catch (error) {
        report(error);
    }
}

/**
 * Mutes a repository's notices, or with `muted` false lets them notify again, then reads the tree
 * again, which says whether it is muted. Its sessions still count on the Dock and in the inbox.
 */
export async function muteRow(project: string, muted: boolean) {
    const { refresh, report } = useStore.getState();
    try {
        await api.projectMute(project, muted);
        await refresh(api);
    } catch (error) {
        report(error);
    }
}

/** A task, and the repository or the group it is listed in. */
export interface TaskPlace {
    project: string;
    task: Task;
}

/**
 * What came of asking the Mac to put a task away, to bring one back or to close a session: it did,
 * it refused or was never asked, or that is not known (`AnswerLost`, `AnswerGone`). The user was
 * told of the last two.
 */
export type Came = "done" | "refused" | "lost";

/**
 * Does what was pressed, unless the link to the Mac is down: `did` may read before it changes
 * anything, and a read waits for the link, so the change would go out long after the press. What
 * went wrong is said, a refusal after `refused`. An answer that was lost is no refusal, as it may
 * be done: that is said as it is, and the tree read again, which shows it. With the link lost too
 * it is read once that is back (`LinkShown`); a read that fails meanwhile would be said in its
 * place. The same where the Mac got it and no longer knows whether it did or refused it.
 */
async function pressedFor<T>(did: () => Promise<T>, refused: string): Promise<T | Came> {
    const { link, report, refresh } = useStore.getState();
    try {
        if (!link.up) {
            throw new NotSent();
        }
        return await did();
    } catch (error) {
        if (!(error instanceof AnswerLost || error instanceof AnswerGone)) {
            report(`${refused}: ${String(error).replace(/^Error: /, "")}`);
            return "refused";
        }
        report(error);
        if (useStore.getState().link.up) {
            void refresh(api);
        }
        return "lost";
    }
}

/**
 * Puts a task away as its button is pressed, or answers that the user is to be asked first
 * (`putAwayAsks`), which `always` has it do whatever goes on: with the sessions of other tasks that
 * work for its own.
 */
export function pressPutAway(
    { project, task }: TaskPlace,
    always: boolean,
): Promise<Came | { asks: Descendant[] }> {
    return pressedFor<Came | { asks: Descendant[] }>(async () => {
        const elsewhere = await api.taskDescendantsElsewhere(project, task.name);
        // By the tree as it is now: an agent may have started since the button was pressed.
        const { projects, putAway } = useStore.getState();
        if (always || putAwayAsks(projects, task.id, elsewhere)) {
            return { asks: elsewhere };
        }
        await putAway(api, project, task.name, false);
        return "done";
    }, NOT_PUT_AWAY);
}

/** Puts a task away once the user was asked, with the sessions elsewhere if `closeWorkers`. */
export function confirmPutAway({ project, task }: TaskPlace, closeWorkers: boolean): Promise<Came> {
    return pressedFor<Came>(async () => {
        await useStore.getState().putAway(api, project, task.name, closeWorkers);
        return "done";
    }, NOT_PUT_AWAY);
}

const NOT_PUT_AWAY = "Not put away";

/** Brings a task that was put away back to the others. Nothing is started. */
export function pressBringBack({ project, task }: TaskPlace): Promise<Came> {
    return pressedFor<Came>(async () => {
        await useStore.getState().bringBack(api, project, task.name);
        return "done";
    }, "Not brought back");
}

/**
 * Closes session `id` once the user was asked, with those that work for it if `withWorkers`. A
 * refusal leaves the question to be answered again. An answer that is lost or gone withdraws it: the
 * session may be closed, and the tree read again shows whether it is. Asked about another since,
 * that one stays.
 */
export async function confirmClose(id: number, withWorkers: boolean): Promise<Came> {
    const came = await pressedFor<Came>(async () => {
        await useStore.getState().close(api, id, withWorkers);
        return "done";
    }, "Not closed");
    const { closing, askToClose } = useStore.getState();
    if (came !== "refused" && closing === id) {
        askToClose(null);
    }
    return came;
}

/**
 * Has session `id` work for session `parent`, or with `null` for nobody: the sidebar lists it
 * under that one, and both agents hear of it with their next message.
 */
export async function setParent(id: number, parent: number | null) {
    const { refresh, report } = useStore.getState();
    try {
        await api.sessionSetParent(id, parent);
        await refresh(api);
    } catch (error) {
        report(error);
    }
}

/**
 * Gives session `id` the role called `role`, or with `null` takes its role off, and reads the
 * tree again. Its agent hears of it with the next message.
 */
export async function setRole(id: number, role: string | null) {
    const { refresh, report } = useStore.getState();
    try {
        await api.sessionSetRole(id, role);
        await refresh(api);
    } catch (error) {
        report(error);
    }
}

/**
 * The row of the sidebar that has the keyboard, with what in it has the keyboard, or the
 * session on screen when no row has it. A snoozed session's row in its task's Snoozed fold has
 * no place in the order, and names its session apart (`data-snoozed-session`).
 */
function rowInHand(): { target: OrderTarget; had: Element | null } | null {
    const had = document.activeElement;
    const asleep = had?.closest(".sidebar [data-snoozed-session]");
    if (asleep) {
        const id = Number(asleep.getAttribute("data-snoozed-session"));
        return { target: { kind: "session", id }, had };
    }
    const focused = had?.closest(".sidebar [data-order]");
    if (focused) {
        const target = targetOf(focused);
        return target && { target, had };
    }
    const { selectedSessionId } = useStore.getState();
    return selectedSessionId === null
        ? null
        : { target: { kind: "session", id: selectedSessionId }, had: null };
}

/**
 * What the row shortcuts can do with the row in hand now (`rowInHand`), as `pinFocusedRow`,
 * `highlightFocusedRow` and `snoozeFocusedRow` ask: `null` with no row in hand.
 */
export function rowInHandNow(): RowInHand | null {
    const target = rowInHand()?.target;
    if (!target) {
        return null;
    }
    const pinned = pinnable(target) ? pinnedNow(useStore.getState().projects, target) : null;
    return {
        session: target.kind === "session",
        pins: pinnable(target) && pinned !== null ? target.kind : null,
        highlightable: highlightable(target),
    };
}

/**
 * Gives the keyboard back to a row that was moved. Moving the row's element on the page takes
 * the keyboard from it. It goes back to what had it, or else to the row's own button, the
 * first it has: the name that folds a repository or a task, or a session's or cloud task's
 * row. The grip it is dragged by cannot take the keyboard.
 */
function keepKeyboard(target: OrderTarget, had: Element) {
    requestAnimationFrame(() => {
        const own = rowOf(target)?.querySelector<HTMLElement>("button");
        (had instanceof HTMLElement && had.isConnected ? had : own)?.focus();
    });
}

/**
 * Moves the row of the sidebar that has the keyboard `by` places among its siblings, or the
 * session on screen when no row has it. A row keeps the keyboard as it moves.
 */
export async function moveFocusedRow(by: number) {
    const inHand = rowInHand();
    if (!inHand) {
        return;
    }
    await moveRow(inHand.target, by);
    if (inHand.had) {
        keepKeyboard(inHand.target, inHand.had);
    }
}

/**
 * Pins the row of the sidebar that has the keyboard, or the session on screen when no row has
 * it, or unpins it if it is pinned. A row keeps the keyboard as it moves.
 */
export async function pinFocusedRow() {
    const inHand = rowInHand();
    const target = inHand?.target;
    if (!(inHand && target && pinnable(target))) {
        return;
    }
    const pinned = pinnedNow(useStore.getState().projects, target);
    if (pinned === null) {
        return;
    }
    await pinRow(target, !pinned);
    if (inHand.had) {
        keepKeyboard(target, inHand.had);
    }
}

/** Highlights a task or a session in `colour` where it is, or takes it off, then reads the tree again. */
export async function highlightRow(target: HighlightTarget, colour: MarkColour | null) {
    const { refresh, report } = useStore.getState();
    try {
        await highlightTarget(api, target, colour);
        await refresh(api);
    } catch (error) {
        report(error);
    }
}

/**
 * Opens the highlight palette of the task or session row that has the keyboard, or of the
 * session on screen when no row has it. A repository or a cloud task has none.
 */
export function highlightFocusedRow() {
    const target = rowInHand()?.target;
    if (target && highlightable(target)) {
        useStore.getState().askToHighlight(target);
    }
}

/**
 * Opens the snooze dialog for the session row that has the keyboard, or for the session on
 * screen when no row has it. A repository, a task or a cloud task has none.
 */
export function snoozeFocusedRow() {
    const target = rowInHand()?.target;
    if (target?.kind === "session") {
        useStore.getState().askToSnooze(target.id);
    }
}

/**
 * Snoozes session `id` until `until`, in seconds since 1970, or with `null` wakes it, then reads
 * the tree again. What went wrong is said.
 */
export async function snoozeSession(id: number, until: number | null) {
    const { refresh, report } = useStore.getState();
    try {
        await api.sessionSnooze(id, until);
        await refresh(api);
    } catch (error) {
        report(error);
    }
}

/**
 * Puts closed session `id` back among the open ones, and its task too if that was put away, then
 * reads the tree again. What went wrong is said.
 */
export async function reopenSession(id: number) {
    const { refresh, report } = useStore.getState();
    try {
        await api.sessionReopen(id);
        await refresh(api);
    } catch (error) {
        report(error);
    }
}

/**
 * Presses one of the user's actions for session `sessionId`, as its button does (`pressed`): a
 * prompt is sent, or waits its turn in the queue; a command is typed into the session's
 * terminal, where the user sees it, or started in the background. What went wrong is said.
 */
export function pressAction(sessionId: number, action: Action): void {
    const { report, runInTerminal, startAction } = useStore.getState();
    const how = pressed(action);
    if (how === "prompt") {
        sendOrQueue(sessionId, action.prompt).catch(report);
    } else if (how === "background") {
        void startAction(api, sessionId, action);
    } else {
        runInTerminal(sessionId, action.command);
    }
}

/**
 * Compacts the conversation of session `id` now, as typing the command for it does. What to `keep`
 * was typed, and leaves its field with that: it is back there where this did not get through, or
 * may not have, unless other words are by then.
 */
export function pressCompact(id: number, keep: string): void {
    useStore.getState().editCompactKeep(id, "");
    sendOrQueue(id, compactText(keep)).catch((error: unknown) => {
        const { report, compactKeeps, editCompactKeep, projects } = useStore.getState();
        report(error);
        if (compactKeeps[id] === undefined && findSession(projects, id)) {
            editCompactKeep(id, keep);
        }
    });
}

/** Asks for a folder and registers the repository it is in. */
export async function addProject() {
    const { refresh, report } = useStore.getState();
    try {
        const path = await api.pickFolder();
        if (path !== null) {
            await api.projectAdd(path);
            await refresh(api);
        }
    } catch (error) {
        report(error);
    }
}

/**
 * Starts a new session from what was said in another, from its message number `from` on if
 * given, and opens it. With `agent`, the new session runs on that agent instead of the first
 * one's: a clone of the conversation for another agent to carry on.
 */
export async function forkSession(id: number, from: number | null, agent?: string) {
    const { refresh, open, report } = useStore.getState();
    try {
        const fork = await api.sessionFork(id, from, agent);
        await refresh(api);
        await open(api, fork.id);
    } catch (error) {
        report(error);
    }
}

/**
 * Forks session `id` from the message shown for its event `key`: the new session holds that
 * message and what was said after it, and nothing from before.
 */
export function forkFromMessage(id: number, key: number) {
    const events = useStore.getState().events[id] ?? [];
    return forkSession(id, messageNumber(events, key));
}

/**
 * Asks whether to take session `id` back to before the message shown for its event `key`, and
 * how: the conversation alone, or its files too.
 */
export function editFromMessage(id: number, key: number) {
    const { events, askToRewind } = useStore.getState();
    askToRewind({ sessionId: id, message: messageNumber(events[id] ?? [], key) });
}

/**
 * Takes session `id` back to before its message number `message`, its files too with `files`,
 * and puts that message into the session's message box to be edited and sent again: never
 * sent by itself. Rejects with the core's reason if it was refused.
 */
export async function rewindSession(id: number, message: number, files: boolean) {
    const sent = messageSent(useStore.getState().events[id] ?? [], message);
    await api.sessionRewind(id, message, files);
    const { drafts, editDraft } = useStore.getState();
    if (sent !== null) {
        editDraft(id, withEdited(drafts[id] ?? NO_DRAFT, draftOf(sent)));
    }
}

/** What a session runs with that is started without choosing: Claude Code, as `settings` say. */
function usualSetup(settings: Settings | null): SessionSetup {
    const usual = settings?.default_supervision ?? "auto";
    const supervision = supervisionTaken(usual, agentNow(CLAUDE), remoteWindow());
    return { agent: null, model: null, supervision, effort: null };
}

/** Creates a session in a task, with the defaults from the settings, and opens it. */
export async function newSession(project: string, task: string) {
    const { refresh, open, report, settings } = useStore.getState();
    try {
        const session = await api.sessionNew(project, task, usualSetup(settings));
        await refresh(api);
        await open(api, session.id);
    } catch (error) {
        report(error);
    }
}

/**
 * Opens task `task` of `project`: its first open session in the sidebar's order, or with none a
 * new one, as going to it from the palette does.
 */
export async function openTask(project: string, task: Task) {
    const { open, snoozeNow } = useStore.getState();
    const first = firstOpen(task, snoozeNow);
    if (first) {
        await open(api, first.id);
        return;
    }
    await newSession(project, task.name);
}

/**
 * Takes `conversation`, started outside Swarmed, in as a new session where it goes, and opens
 * it: moved into the task whose worktree it ran in, or carried on as a copy, into a new task
 * with the folder's uncommitted changes unless `changes` leaves them out. It shows what was
 * said, and carries the conversation on with its next message. Rejects with the core's reason
 * where it was refused, such as a move while the conversation is open in a terminal, for the
 * list it was taken from to say beside it; once the session is made, what goes wrong opening it
 * is reported.
 */
export async function takeInSession(
    conversation: Pick<OutsideSession, "agent" | "id" | "goes">,
    changes: Changes,
): Promise<void> {
    const { project, task } = takenInto(conversation.goes);
    const { agent, id } = conversation;
    const session = await api.sessionTakeIn(project, agent, id, task, changes);
    const { refresh, open, report } = useStore.getState();
    try {
        await refresh(api);
        await open(api, session.id);
    } catch (error) {
        report(error);
    }
}

/**
 * Puts `message` into the box of task `task`'s latest session, after what is typed there, or
 * of a new session made there if it has none open, and opens that session. Never sent: the
 * user reads it first.
 */
export async function draftIntoTask(project: string, task: string, message: string) {
    const sessionId = await sessionOf(project, task);
    draftInto(sessionId, message);
    await useStore.getState().open(api, sessionId);
}

/** Puts `message` into the box of session `sessionId`, after what is typed there. Never sent. */
export function draftInto(sessionId: number, message: string) {
    const { drafts, editDraft } = useStore.getState();
    editDraft(sessionId, { text: withMessage(drafts[sessionId]?.text ?? "", message) });
}

/** The latest session of a task, or a new one made there if it has none open. */
async function sessionOf(project: string, task: string): Promise<number> {
    const { projects, settings, refresh } = useStore.getState();
    const latest = latestSession(projects, project, task);
    if (latest !== null) {
        return latest.id;
    }
    const made = await api.sessionNew(project, task, usualSetup(settings));
    await refresh(api);
    return made.id;
}
