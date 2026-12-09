// What the task panel's Background list offers for each thing left running: what an agent left
// behind its turn, and background actions' runs. Pure, so it can be tested.

import type { Api } from "./api/client";
import type { BackgroundOutput, BackgroundTask } from "./api/types";
import type { Words } from "./wording";

/**
 * How a thing left running can be stopped from its row: with a button, while it runs and can be
 * stopped from here; with a word that it cannot be, while it runs and cannot, such as an
 * OpenCode shell or an action's run another Swarmed started; or not at all, once it has ended.
 */
export function stopOffered(task: BackgroundTask): "button" | "cannot" | null {
    if (task.state !== "running") {
        return null;
    }
    return task.stoppable ? "button" : "cannot";
}

/** Why a running row cannot be stopped from here, in place of its stop button. */
export function unstoppableSaid(task: BackgroundTask, words: Words): string {
    return task.run === null ? words.backgroundUnstoppable : words.actionRunElsewhere;
}

/** What kind of thing a row is: a command, a sub-agent, an action's run, or the agent's word. */
export function kindLabel(task: BackgroundTask, words: Words): string {
    if (task.run !== null) {
        return words.backgroundAction;
    }
    if (task.kind === "local_agent") {
        return words.backgroundAgent;
    }
    return task.kind === "local_bash" ? "Command" : task.kind;
}

/**
 * Stops what a row stands for: a background action's run by its run, anything else by asking
 * the agent of the session that left it running.
 */
export function stopRow(
    api: Pick<Api, "actionRunStop" | "sessionStopBackground">,
    task: BackgroundTask,
): Promise<void> {
    return task.run === null
        ? api.sessionStopBackground(task.session_id, task.task_id)
        : api.actionRunStop(task.run);
}

/** Reads what a row's command printed, from `from` on, wherever it is held. */
export function readRowOutput(
    api: Pick<Api, "actionRunOutput" | "sessionBackgroundOutput">,
    task: BackgroundTask,
    from: number | null,
): Promise<BackgroundOutput | null> {
    return task.run === null
        ? api.sessionBackgroundOutput(task.session_id, task.task_id, from)
        : api.actionRunOutput(task.run, from);
}
