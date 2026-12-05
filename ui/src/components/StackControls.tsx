import { useEffect, useState } from "react";
import { api } from "../api";
import type { StackState, Task } from "../api/types";
import { type StackChange, useStore } from "../store";
import { useWords } from "../useWords";

/** How often a running stack is looked at again: whether it still runs, and what it printed. */
const POLL_MS = 4000;

/** What the longer hint under the pointer says of each state. */
const HINTS: Record<StackState, string> = {
    stopped: "Its start command is not running.",
    starting:
        "Its start command runs, but nothing answers at its address yet. It may still be installing or building.",
    running: "Something answers at its address.",
};

/**
 * What a task keeps running, such as its dev server: whether it is up, a button that starts or
 * stops it, and the end of what it has printed. Nothing is shown for a task whose project has
 * no start command.
 */
export function StackControls({ project, task }: { project: string; task: Task }) {
    const report = useStore((state) => state.report);
    const words = useWords();
    const refresh = useStore((state) => state.refresh);
    const change = useStore((state) => state.stackChanges[task.id]);
    const [log, setLog] = useState<string | null>(null);
    const running = task.stack !== null && task.stack !== "stopped";

    // While it runs, or its log is open, look again from time to time: a stack can end by itself.
    // biome-ignore lint/correctness/useExhaustiveDependencies: restarted when what is watched changes
    useEffect(() => {
        if (!(running || log !== null)) {
            return;
        }
        const look = () => {
            void refresh(api);
            if (log !== null) {
                api.stackLog(project, task.name).then(setLog, () => undefined);
            }
        };
        const timer = setInterval(look, POLL_MS);
        return () => clearInterval(timer);
    }, [running, log !== null, project, task.name]);

    if (task.stack === null) {
        return null;
    }
    const toggleLog = () => {
        if (log !== null) {
            return setLog(null);
        }
        api.stackLog(project, task.name).then(setLog, report);
    };

    return (
        <div className="stack">
            <p className="stack-state" data-state={task.stack} title={HINTS[task.stack]}>
                {words.stack[task.stack]}
            </p>
            <button
                type="button"
                className="button"
                disabled={change !== undefined}
                onClick={() => toggleStack(project, task, running)}
            >
                {change === undefined && <StackIcon running={running} />}
                {stackAction(running, change, words.stackStarting)}
            </button>
            <button
                type="button"
                className="button"
                aria-expanded={log !== null}
                onClick={toggleLog}
            >
                <svg className="button-icon" viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M4 1.5h5.5L13 5v9.5H4z" />
                    <path d="M9.5 1.5V5H13M6 8.5h5M6 11h5" />
                </svg>
                {log === null ? "Show log" : "Hide log"}
            </button>
            {log !== null && <pre className="stack-log mono">{log || "Nothing printed yet."}</pre>}
        </div>
    );
}

/** A square for stopping the stack, a triangle for starting it. */
function StackIcon({ running }: { running: boolean }) {
    return (
        <svg className="button-icon button-icon-filled" viewBox="0 0 16 16" aria-hidden="true">
            {running ? (
                <rect x="3.5" y="3.5" width="9" height="9" rx="1.5" />
            ) : (
                <path d="M5 3.2v9.6L12.5 8z" />
            )}
        </svg>
    );
}

/**
 * Starts or stops the task's stack, then reads the tree again. Until that is done the store
 * notes it for this task alone, whichever task is on screen meanwhile.
 */
function toggleStack(project: string, task: Task, running: boolean) {
    const { noteStackChange, refresh, report } = useStore.getState();
    noteStackChange(task.id, running ? "stopping" : "starting");
    const done = running
        ? api.stackStop(project, task.name)
        : api.stackStart(project, task.name).then(() => undefined);
    done.then(() => refresh(api))
        .catch(report)
        .finally(() => noteStackChange(task.id, null));
}

/** What the button that starts or stops a stack says, while that is being done too. */
export function stackAction(
    running: boolean,
    change: StackChange | undefined,
    starting = "Starting…",
): string {
    if (change !== undefined) {
        return change === "stopping" ? "Stopping…" : starting;
    }
    return running ? "Stop" : "Start";
}
