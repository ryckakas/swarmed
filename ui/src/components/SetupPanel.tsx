import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { api } from "../api";
import type { Task } from "../api/types";
import {
    elapsed,
    headline,
    isSettingUp,
    lastLines,
    ranSince,
    type SetupState,
    setupShown,
    setupState,
    whyNotDone,
} from "../setup";
import { useStore } from "../store";
import { useNow } from "../useNow";
import { Incubating } from "./Incubating";
import { NeedsHost } from "./NeedsHost";
import { macOnly } from "./OnTheMac";
import { useTouch } from "./touch";

/** How many of the last lines a setup printed are shown. */
const SHOWN_LINES = 400;

/** How often the log of a setup another Swarmed runs is read again, in milliseconds. */
const ELSEWHERE_EVERY = 2000;

/**
 * How the setup of the task on screen goes, or why it did not finish, with what can be done
 * about it: stopped while it runs; run again, started anyway, its log shown, or the task
 * removed once it failed. Nothing for a task that is set up, nor for a setup in its first
 * moments (`setupShown`), which one with nothing to run never outlasts.
 */
export function SetupPanel({ project, task }: { project: string; task: Task }) {
    const state = setupState(task);
    const busy = isSettingUp(task);
    const began = task.setting_up?.state === "here" ? task.setting_up.began : null;
    const seen = useStore((store) => store.setups[task.id]);
    const readSetupLog = useStore((store) => store.readSetupLog);
    // The log is open while the setup runs, and once asked for after.
    const [asked, setAsked] = useState(false);
    const shown = busy || asked;
    const now = useNow(state === "running");
    // What this window did not hear: read once for each run, and again while another
    // Swarmed runs it, whose reports never reach this one.
    useEffect(() => {
        if (state === "done") {
            return;
        }
        const target = { project, task: task.name, taskId: task.id };
        const read = () => void readSetupLog(api, target, began);
        read();
        if (state !== "elsewhere") {
            return;
        }
        const timer = setInterval(read, ELSEWHERE_EVERY);
        return () => clearInterval(timer);
    }, [project, task.name, task.id, began, state, readSetupLog]);
    if (!setupShown(task, seen, now)) {
        return null;
    }
    return (
        <section className="setup-panel" data-state={state} aria-live="polite">
            <header className="setup-head">
                {busy && <Incubating />}
                <strong>{headline(task, seen)}</strong>
                {began !== null && <span className="setup-time">{elapsed(began, now)}</span>}
            </header>
            {!busy && <p className="setup-reason">{whyNotDone(task)}</p>}
            {shown && <SetupOutput text={seen?.text ?? ""} />}
            <SetupActions
                project={project}
                task={task}
                state={state}
                shown={shown}
                onShow={() => setAsked(!asked)}
            />
        </section>
    );
}

/**
 * What a setup, or a task's `commit` or `push` hook, printed, the end of it as plain text,
 * following what comes while it is at the bottom. In a card that is folded away it has no bottom
 * to go to, so it goes there once it is shown.
 */
export function SetupOutput({ text }: { text: string }) {
    const box = useRef<HTMLPreElement>(null);
    const following = useRef(true);
    const said = lastLines(text, SHOWN_LINES);
    const follow = useCallback(() => {
        const pre = box.current;
        if (pre && following.current) {
            pre.scrollTop = pre.scrollHeight;
        }
    }, []);
    // biome-ignore lint/correctness/useExhaustiveDependencies: `said` is what moves the bottom
    useLayoutEffect(follow, [said]);
    useEffect(() => {
        const observer = new ResizeObserver(follow);
        if (box.current) {
            observer.observe(box.current);
        }
        return () => observer.disconnect();
    }, [follow]);
    return (
        <pre
            ref={box}
            className="setup-output mono"
            onScroll={(event) => {
                const pre = event.currentTarget;
                following.current = pre.scrollHeight - pre.scrollTop - pre.clientHeight < 8;
            }}
        >
            {said || "Nothing printed yet."}
        </pre>
    );
}

interface ActionsProps {
    project: string;
    task: Task;
    state: SetupState;
    shown: boolean;
    onShow(): void;
}

/**
 * Runs the task's setup again. How it goes is heard as it goes, and how it ended shows in the
 * panel, not as an error; only a refusal before any setup ran, which nothing else says, is one.
 */
function runAgain(project: string, task: Task): void {
    const { report, refresh } = useStore.getState();
    const before = useStore.getState().setups[task.id];
    void api.taskSetup(project, task.name).catch((error: unknown) => {
        if (!ranSince(before, useStore.getState().setups[task.id])) {
            report(error);
        }
        return refresh(api);
    });
}

/** What can be done about a setup: stop one under way; or act on one that did not finish. */
function SetupActions({ project, task, state, shown, onShow }: ActionsProps) {
    const { report, refresh, askToRemove } = useStore.getState();
    // A task is removed from the main window, which leaves its sessions first: a session's own
    // window closes once its task is gone.
    const ownWindow = useStore((now) => now.windowOf !== null);
    const touch = useTouch();
    const waits = task.sessions.some((session) => session.waits_for_setup);
    if (state === "running") {
        return (
            <div className="setup-actions">
                <NeedsHost>
                    <button
                        type="button"
                        className="button"
                        title="Ends setup with everything it started; the task stays, to be set up again"
                        onClick={() => api.taskSetupStop(project, task.name).catch(report)}
                    >
                        Stop setup
                    </button>
                </NeedsHost>
            </div>
        );
    }
    if (state === "elsewhere") {
        return null;
    }
    return (
        <div className="setup-actions">
            <NeedsHost>
                <button
                    type="button"
                    className="button button-primary"
                    title={
                        waits
                            ? "Runs setup again, then sends what waits for it"
                            : "Runs setup again"
                    }
                    onClick={() => runAgain(project, task)}
                >
                    Run setup again
                </button>
                {waits && (
                    <button
                        type="button"
                        className="button"
                        title="Sends what waits for the setup now, in the worktree as it is"
                        onClick={() =>
                            api
                                .taskStartAnyway(project, task.name)
                                .then(() => refresh(api))
                                .catch(report)
                        }
                    >
                        Start anyway
                    </button>
                )}
            </NeedsHost>
            <button type="button" className="button" aria-expanded={shown} onClick={onShow}>
                {shown ? "Hide log" : "Show log"}
            </button>
            {/* A line, not an inert button, which says where it is only under a pointer. */}
            {touch ? (
                <p className="setup-reason">The task can be removed in Swarmed on the Mac.</p>
            ) : (
                !ownWindow && (
                    <button
                        type="button"
                        className="button button-danger"
                        onClick={() => askToRemove({ project, task: task.name })}
                        {...macOnly("task_remove")}
                    >
                        Remove task
                    </button>
                )
            )}
        </div>
    );
}
