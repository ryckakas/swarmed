import { useState } from "react";
import { draftInto } from "../actions";
import { api } from "../api";
import type { HookRun, PublishHook, Task, Unpublished } from "../api/types";
import { outputNote } from "../backgroundOutput";
import {
    canGoPast,
    hookHeadline,
    hookMessage,
    hookTime,
    hookWhose,
    isHeld,
    isOver,
    PRINTED_NOTHING,
    pastSaid,
    stopSaid,
    WAITS_FOR,
    whyHeld,
} from "../publishHooks";
import { useStore } from "../store";
import { useNow } from "../useNow";
import { useWords } from "../useWords";
import { Incubating } from "./Incubating";
import { SetupOutput } from "./SetupPanel";

/** A task with no run kept: one list for them all, so that nothing is drawn again for it. */
const NONE: HookRun[] = [];

/** The runs of a task's `commit` and `push` hooks this window keeps, by number. */
export function useHookRuns(taskId: number): HookRun[] {
    return useStore((store) => store.publishHooks[taskId]?.runs) ?? NONE;
}

interface Props {
    project: string;
    task: Task;
    /** What is left to commit and to push, which says whether the user can go past a hook. */
    state: Unpublished;
    /** Whether something of the task is being published, or its branch switched. */
    busy: boolean;
}

/**
 * The repository's own `commit` and `push` hooks as they go for a task (`publish_hooks.rs`):
 * each one that waits or runs, the user's or an agent's, with what it prints and a way to stop
 * it, and how the last one ended. What one prints is drawn as plain text only.
 */
export function PublishHooks({ project, task, state, busy }: Props) {
    const runs = useHookRuns(task.id);
    return runs.map((run) => (
        <HookCard
            key={run.id}
            run={run}
            project={project}
            task={task}
            busy={busy}
            past={canGoPast(run, state)}
        />
    ));
}

interface CardProps {
    run: HookRun;
    project: string;
    task: Task;
    busy: boolean;
    /** Whether the user can go past it. */
    past: boolean;
}

/** One run: under way or held, a card with what it printed; else a line. */
function HookCard(props: CardProps) {
    const { run } = props;
    if (!isOver(run)) {
        return <UnderWay {...props} />;
    }
    if (!isHeld(run)) {
        return <HookLine run={run} />;
    }
    return run.session === null ? <Held {...props} /> : <AgentsHeld run={run} />;
}

/** What a run is, whose, and how long it has taken: the same words however it is drawn. */
function HookSaid({ run, now }: { run: HookRun; now: number }) {
    const words = useWords();
    const projects = useStore((store) => store.projects);
    return (
        <>
            <strong>{hookHeadline(run)}</strong>
            <span className="setup-time publish-hook-time">{hookTime(run, now)}</span>
            <span className="publish-hook-whose">{hookWhose(run, projects, words)}</span>
        </>
    );
}

/** One that passed: a line. */
function HookLine({ run }: { run: HookRun }) {
    return (
        <p className="publish-hook-line">
            <HookSaid run={run} now={0} />
        </p>
    );
}

/** One that waits for a place or runs, drawn moving, with a way to stop it. */
function UnderWay({ run, project, task }: CardProps) {
    const report = useStore((store) => store.report);
    const words = useWords();
    const now = useNow(true);
    const [stopping, setStopping] = useState(false);
    const stop = () => {
        setStopping(true);
        api.taskHookStop(project, task.name, run.id)
            .catch(report)
            .finally(() => setStopping(false));
    };
    return (
        <section className="publish-hook" data-state={run.state} aria-label={hookHeadline(run)}>
            <header className="setup-head">
                <Incubating />
                <HookSaid run={run} now={now} />
            </header>
            {run.state === "waiting" ? (
                <p className="setup-reason">{WAITS_FOR}</p>
            ) : (
                <HookOutput run={run} />
            )}
            <div className="setup-actions">
                <button
                    type="button"
                    className="button"
                    title={stopSaid(run.hook, words)}
                    disabled={stopping}
                    onClick={stop}
                >
                    {stopping ? "Stopping…" : "Stop"}
                </button>
            </div>
        </section>
    );
}

/**
 * One that held the user's own commit or push: why, what it printed, and what to do about it:
 * hand it to the session on screen, or go past it.
 */
function Held({ run, project, task, busy, past }: CardProps) {
    const sessionId = useStore((store) => store.selectedSessionId);
    return (
        <section className="publish-hook" data-state={run.state} aria-label={hookHeadline(run)}>
            <header className="setup-head">
                <HookSaid run={run} now={0} />
            </header>
            <p className="setup-reason">{whyHeld(run)}</p>
            <HookOutput run={run} />
            <div className="setup-actions">
                {sessionId !== null && (
                    // Another session on screen has not been handed it yet.
                    <SendHook
                        key={sessionId}
                        run={run}
                        project={project}
                        task={task}
                        sessionId={sessionId}
                    />
                )}
                {past && <GoPast hook={run.hook} project={project} task={task} busy={busy} />}
            </div>
        </section>
    );
}

/**
 * One that held an agent's commit or push: a line, which unfolds why and what it printed. That is
 * drawn only once it is unfolded, for its output to start at its end, as it does anywhere else.
 */
function AgentsHeld({ run }: { run: HookRun }) {
    const [open, setOpen] = useState(false);
    return (
        <details
            className="publish-hook-folded"
            onToggle={(event) => setOpen(event.currentTarget.open)}
        >
            <summary className="publish-hook-line">
                <svg className="fold-chevron" viewBox="0 0 10 10" aria-hidden="true">
                    <path d="M3.5 1.5 7 5 3.5 8.5" />
                </svg>
                <HookSaid run={run} now={0} />
            </summary>
            {open && (
                <>
                    <p className="setup-reason">{whyHeld(run)}</p>
                    <HookOutput run={run} />
                </>
            )}
        </details>
    );
}

/** What a run printed, and that its start is not shown where only the end was kept. */
function HookOutput({ run }: { run: HookRun }) {
    if (isOver(run) && run.output === "") {
        return <p className="setup-reason">{PRINTED_NOTHING}</p>;
    }
    return (
        <>
            {run.from > 0 && <p className="changes-note">{outputNote("cut")}</p>}
            <SetupOutput text={run.output} />
        </>
    );
}

/**
 * Puts what held the user's commit or push into the message box of the session on screen, as a
 * pull request's failed checks are (`SendFailure`), to read and send. Nothing reaches the agent
 * unasked.
 */
function SendHook(props: { run: HookRun; project: string; task: Task; sessionId: number }) {
    const { run, project, task, sessionId } = props;
    const words = useWords();
    const [put, setPut] = useState(false);
    return (
        <button
            type="button"
            className="button"
            title={words.sendHookHint}
            onClick={() => {
                draftInto(sessionId, hookMessage(run, project, task, sessionId));
                setPut(true);
            }}
        >
            {put ? "In the message box" : words.sendToSession}
        </button>
    );
}

/** Commits or pushes past the hook, once: the user's own word, which no agent has. */
function GoPast(props: { hook: PublishHook; project: string; task: Task; busy: boolean }) {
    const { hook, project, task, busy } = props;
    const words = useWords();
    const publish = useStore((store) => store.publish);
    // A commit needs its message, which stayed in the box above.
    const unnamed = useStore(
        (store) => hook === "commit" && (store.commitDrafts[task.id] ?? "").trim() === "",
    );
    const said = pastSaid(hook, words);
    return (
        <button
            type="button"
            className="button"
            title={said.title}
            disabled={busy || unnamed}
            onClick={() =>
                void publish(api, { project, task: task.name, taskId: task.id }, hook, true)
            }
        >
            {said.label}
        </button>
    );
}
