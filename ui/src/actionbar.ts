// What the row of the user's own buttons shows, what pressing one does, and how Settings
// writes one. Pure, so it can be tested.

import type { Action, ActionRun } from "./api/types";
import { type Words, wordsFor } from "./wording";

/** How many actions are shown as buttons; the rest are in a menu. */
export const SHOWN_ACTIONS = 6;

/** The actions that get a button of their own, and those kept in the menu after them. */
export function splitActions(actions: Action[], shown = SHOWN_ACTIONS): [Action[], Action[]] {
    // A menu holding one thing takes the room of the button it saves.
    const fits = actions.length <= shown + 1 ? actions.length : shown;
    return [actions.slice(0, fits), actions.slice(fits)];
}

/** What an action does, for its tooltip: the start of its prompt or its command. */
export function actionTooltip(action: Action, words: Words = wordsFor("plain")): string {
    const [kind, text] =
        action.command === ""
            ? [`Sends the ${words.terms.agent}`, action.prompt]
            : [
                  action.background ? "Runs in the background" : "Runs in the terminal",
                  action.command,
              ];
    const first = text.split("\n")[0] ?? "";
    const cut = first.length > 120 || text.includes("\n");
    return `${kind}: ${first.slice(0, 120)}${cut ? "…" : ""}`;
}

/** The background actions whose runs are being started, by session: their names. */
export type Starting = Record<number, string[]>;

/** `starting` with a session's action `name` being started. */
export function startingWith(starting: Starting, sessionId: number, name: string): Starting {
    const names = starting[sessionId] ?? [];
    return names.includes(name) ? starting : { ...starting, [sessionId]: [...names, name] };
}

/**
 * `starting` with a session's action `name` started: its session goes with its last name, and
 * a session forgotten meanwhile, closed or deleted, is not put back.
 */
export function startingWithout(starting: Starting, sessionId: number, name: string): Starting {
    const names = starting[sessionId];
    if (!names?.includes(name)) {
        return starting;
    }
    const { [sessionId]: _done, ...others } = starting;
    const left = names.filter((one) => one !== name);
    return left.length === 0 ? others : { ...others, [sessionId]: left };
}

/** Whether a session's action `name` is being started: its button waits meanwhile. */
export function isStarting(starting: Starting, sessionId: number | null, name: string): boolean {
    return sessionId !== null && (starting[sessionId]?.includes(name) ?? false);
}

/** What pressing an action does: send its prompt, type its command, or start it out of sight. */
export function pressed(action: Action): "prompt" | "terminal" | "background" {
    if (action.command === "") {
        return "prompt";
    }
    return action.background ? "background" : "terminal";
}

/**
 * What is said of a background action's run once its press came back: that it failed, with
 * its code if it exited, and where to read what it printed. Never what it printed, which is
 * the user's alone and is read in the task's Background list. `null` for a run that goes on
 * or ended well, which needs no word.
 */
export function runSaid(
    action: Action,
    run: ActionRun,
    words: Words = wordsFor("plain"),
): string | null {
    if (run.state !== "failed") {
        return null;
    }
    const ended = run.code === null ? "failed" : `ended with code ${run.code}`;
    const where = `the ${words.terms.task}'s ${words.background} list`;
    return `\`${action.name}\` ${ended}: what it printed is in ${where}.`;
}

/** What an action's button or menu line says: its sign, if it has one, and its name. */
export function actionLabel(action: Action): string {
    return action.icon === "" ? action.name : `${action.icon} ${action.name}`;
}

/**
 * Icons offered for an action, each with what it tends to stand for. Only suggestions: any
 * emoji or letter can be typed instead.
 */
export const ACTION_ICONS: [icon: string, meaning: string][] = [
    ["▶️", "Start or run"],
    ["⏹️", "Stop"],
    ["🔁", "Run again"],
    ["🧪", "Tests"],
    ["✅", "Check"],
    ["🔍", "Review or search"],
    ["🐛", "Debug"],
    ["🛠️", "Build or fix"],
    ["🧹", "Clean up"],
    ["📦", "Package or install"],
    ["🚀", "Deploy or release"],
    ["🌐", "Browser or network"],
    ["🗄️", "Database"],
    ["🐳", "Containers"],
    ["❄️", "Nix environment"],
    ["🔒", "Security"],
    ["⚡", "Quick task"],
    ["📝", "Write or document"],
    ["📋", "Plan or list"],
    ["💬", "Ask or explain"],
    ["🌿", "Branch or git"],
    ["📊", "Report or chart"],
    ["🧭", "Explore"],
    ["📞", "Notify someone"],
];

/** The icon after `picked` was pressed: that one, or none if it was the one already chosen. */
export function pickedIcon(current: string, picked: string): string {
    return current.trim() === picked ? "" : picked;
}

/** What an action does when its button is pressed, as Settings asks it. */
export type ActionKind = "prompt" | "command";

/** An action as Settings' form holds it while it is being written. */
export interface ActionDraft {
    /** The action being changed; `null` for a new one. */
    editing: string | null;
    name: string;
    icon: string;
    kind: ActionKind;
    text: string;
    /** Whether a command runs out of sight; kept while the kind is changed back and forth. */
    background: boolean;
}

/** A new action, before anything is written. */
export const NEW_ACTION: ActionDraft = {
    editing: null,
    name: "",
    icon: "",
    kind: "prompt",
    text: "",
    background: false,
};

/** An action as the form holds it, to change it. */
export function draftOf(action: Action): ActionDraft {
    const kind: ActionKind = action.command === "" ? "prompt" : "command";
    return {
        editing: action.name,
        name: action.name,
        icon: action.icon,
        kind,
        text: kind === "prompt" ? action.prompt : action.command,
        background: action.background,
    };
}

/** The action the form holds, to be saved: only a command runs in the background. */
export function actionOf(draft: ActionDraft, ofProject: boolean): Action {
    const command = draft.kind === "command";
    return {
        name: draft.name.trim(),
        icon: draft.icon.trim(),
        prompt: command ? "" : draft.text,
        command: command ? draft.text : "",
        background: command && draft.background,
        of_project: ofProject,
    };
}
