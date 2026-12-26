import { useState } from "react";
import { api } from "../api";
import type { Descendant, Task } from "../api/types";
import { alsoCloseElsewhereSaid, putAwayAsks, runningRows, workerRows } from "../closing";
import { groupTaskOf, memberOfSaid, memberPulls } from "../groups";
import { kinKept, workersKept } from "../pinned";
import { doneSaid, putAwayDoes, putAwayOfferSaid } from "../putAway";
import { useStore } from "../store";
import { usePull } from "../usePull";
import { useWords } from "../useWords";
import { RunningSessions, useAsked, useWorkersKey, WorkersToClose } from "./CloseWorkers";
import { Dialog } from "./Dialog";
import { macOnly } from "./OnTheMac";

interface Target {
    project: string;
    task: Task;
}

/** Asks one thing at a time, and says a refusal where the user is. */
function useOnce() {
    const report = useStore((state) => state.report);
    const [busy, setBusy] = useState(false);
    const run = async (asked: () => Promise<void>, refused: string) => {
        setBusy(true);
        try {
            await asked();
        } catch (error) {
            report(`${refused}: ${String(error).replace(/^Error: /, "")}`);
        } finally {
            setBusy(false);
        }
    };
    return { busy, run };
}

/**
 * Puts a task away: its agents and its stack stopped, and listed with the done ones. Nothing is
 * deleted, so one that nothing goes on in goes at once. It asks first while work goes on in the
 * task, which it stops, and while sessions of other tasks work for its sessions, which it closes
 * too if asked to (`putAwayAsks`). `onDone` is told once it went. Off while a pin keeps the task
 * (`pinned.ts`), and says so. A member task is put away only with its group task, which takes
 * every member: the button puts that one away, and says so.
 */
export function PutAwayButton(
    props: Target & { label?: string; primary?: boolean; onDone?(): void },
) {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const home = groupTaskOf(projects, props.task);
    const project = home?.group.name ?? props.project;
    const task = home?.task ?? props.task;
    const { label, primary, onDone } = props;
    const settings = useStore((state) => state.settings);
    // Its members' pins keep a group's task too.
    const kept = kinKept(projects, task, words);
    const does = home
        ? `${memberOfSaid(home, words)}: that one is put away, with every member. ${putAwayDoes(settings)}`
        : putAwayDoes(settings);
    const putAway = useStore((state) => state.putAway);
    const { busy, run } = useOnce();
    const [asking, setAsking] = useState<Descendant[] | null>(null);
    const put = (closeWorkers: boolean) =>
        run(async () => {
            await putAway(api, project, task.name, closeWorkers);
            setAsking(null);
            onDone?.();
        }, "Not put away");
    const press = () =>
        run(async () => {
            const elsewhere = await api.taskDescendantsElsewhere(project, task.name);
            // By the tree as it is now: an agent may have started since the button was pressed.
            if (putAwayAsks(useStore.getState().projects, task.id, elsewhere)) {
                setAsking(elsewhere);
                return;
            }
            await putAway(api, project, task.name, false);
            onDone?.();
        }, "Not put away");
    return (
        <>
            <button
                type="button"
                className={primary ? "button button-primary" : "button"}
                disabled={busy || kept !== null}
                title={kept ?? does}
                onClick={() => void press()}
                {...macOnly("task_done")}
            >
                {busy ? "Putting away…" : (label ?? "Put away")}
            </button>
            {asking && (
                <PutAwayAsk
                    project={project}
                    task={task}
                    under={asking}
                    busy={busy}
                    onPut={(closeWorkers) => void put(closeWorkers)}
                    onClose={() => setAsking(null)}
                />
            )}
        </>
    );
}

interface AskProps {
    project: string;
    task: Task;
    /**
     * The open sessions of other tasks that work for its sessions, as the core listed them when
     * the button was pressed.
     */
    under: Descendant[];
    busy: boolean;
    onPut(closeWorkers: boolean): void;
    onClose(): void;
}

/**
 * Asks before a task is put away that work goes on in, or whose sessions have sessions of other
 * tasks working for them. The first are named with how they are doing now, as long as the dialog
 * is open. The others are listed, read again while it is open whenever who works for whom
 * changes, and a tick box, unticked to begin with, closes them too. Their tasks stay.
 */
function PutAwayAsk({ project, task, under: first, busy, onPut, onClose }: AskProps) {
    const words = useWords();
    const settings = useStore((state) => state.settings);
    const projects = useStore((state) => state.projects);
    const [ticked, setTicked] = useState(false);
    const again = useWorkersKey((all) => all.find((one) => one.name === project));
    const ask = () => api.taskDescendantsElsewhere(project, task.name);
    const under = useAsked(String(task.id), again, ask, first);
    const rows = workerRows(under, projects, task.id);
    const held = workersKept(under, words);
    const { task: taskWord, tasks } = words.terms;
    return (
        <Dialog
            title={`Put this ${taskWord} away?`}
            size="medium"
            closeOnBackdrop={!ticked}
            busy={busy}
            onClose={onClose}
            dismiss="Keep it"
            actions={
                <button
                    type="button"
                    className="button button-primary"
                    onClick={() => onPut(ticked && rows.length > 0 && held === null)}
                >
                    {busy ? "Putting away…" : "Put away"}
                </button>
            }
        >
            <p className="dialog-subject">{task.name}</p>
            <p>{putAwayDoes(settings)}</p>
            <RunningSessions rows={runningRows(projects, task.id)} />
            {rows.length > 0 && (
                <>
                    <WorkersToClose
                        heading={`In other ${tasks}, working for its ${words.session}s:`}
                        rows={rows}
                        label={alsoCloseElsewhereSaid(rows.length, words)}
                        ticked={ticked}
                        disabled={busy}
                        held={held === null ? null : `${held}.`}
                        onTick={setTicked}
                    />
                    <p>
                        Their {tasks} are not put away either way: ticked, only these{" "}
                        {words.session}s are closed.
                    </p>
                </>
            )}
        </Dialog>
    );
}

/** Brings a task that was put away back to the others. Nothing is started. */
export function BringBackButton({ project, task }: Target) {
    const bringBack = useStore((state) => state.bringBack);
    const { busy, run } = useOnce();
    return (
        <button
            type="button"
            className="button"
            disabled={busy}
            title="Not done: lists it with the others again. Nothing is started."
            onClick={() => void run(() => bringBack(api, project, task.name), "Not brought back")}
            {...macOnly("task_undone")}
        >
            Bring back
        </button>
    );
}

/**
 * In the task panel: when the task was put away and why, with the way back; the offer to put it
 * away once its pull request merged, or a group task's once every member's did; or else a quiet
 * way to put it away, which an open pull request holds in its own row of buttons
 * (`PullSection`), unless the part stands `alone`, where the pull request is not drawn.
 */
export function PutAwayPart({ project, task, alone = false }: Target & { alone?: boolean }) {
    const words = useWords();
    const pull = usePull(task);
    const projects = useStore((state) => state.projects);
    const pulls = useStore((state) => state.pulls);
    const said = doneSaid(task, Date.now() / 1000);
    if (said !== null) {
        return (
            <div className="put-away" data-done="">
                <p className="put-away-said">{said}.</p>
                <BringBackButton project={project} task={task} />
            </div>
        );
    }
    const offer = putAwayOfferSaid(task, pull, memberPulls(projects, pulls, task.id), words);
    if (offer !== null) {
        return (
            <div className="put-away" data-offer="">
                <p className="put-away-said">{offer}</p>
                <PutAwayButton project={project} task={task} primary={true} />
            </div>
        );
    }
    // Beside an open pull request's own buttons, it stands in their row.
    if (pull && !alone) {
        return null;
    }
    return (
        <div className="panel-actions">
            <PutAwayButton project={project} task={task} />
        </div>
    );
}
