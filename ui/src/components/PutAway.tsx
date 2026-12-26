import { useState } from "react";
import {
    type Came,
    confirmPutAway,
    pressBringBack,
    pressPutAway,
    type TaskPlace,
} from "../actions";
import { api } from "../api";
import type { Descendant } from "../api/types";
import { alsoCloseElsewhereSaid, runningRows, workerRows } from "../closing";
import { type GroupTask, groupPutAwaySaid, groupTaskOf, memberPulls } from "../groups";
import { kinKept, workersKept } from "../pinned";
import { doneSaid, putAwayDoes, putAwayOfferSaid } from "../putAway";
import { useStore } from "../store";
import { usePull } from "../usePull";
import { useWords } from "../useWords";
import { RunningSessions, useAsked, useWorkersKey, WorkersToClose } from "./CloseWorkers";
import { Dialog } from "./Dialog";
import { NeedsHost } from "./NeedsHost";
import { macOnly, onMacOnly } from "./OnTheMac";
import { useTouch } from "./touch";

/**
 * Puts `place` away as asked: what its button and its question do, what is asked meanwhile, and
 * whether the Mac is being asked. `onDone` is told once it went.
 */
function usePutAway(place: TaskPlace, onDone?: () => void) {
    const touch = useTouch();
    const [busy, setBusy] = useState(false);
    const [asking, setAsking] = useState<Descendant[] | null>(null);
    const came = async <T,>(asked: Promise<T | Came>) => {
        setBusy(true);
        const what = await asked;
        setBusy(false);
        if (what === "done") {
            onDone?.();
        }
        return what;
    };
    return {
        busy,
        asking,
        keep: () => setAsking(null),
        // Under a finger it can come up where something else was meant, and the phone screens have
        // no way to bring a task back.
        press: async () => {
            const what = await came<{ asks: Descendant[] }>(pressPutAway(place, touch));
            if (typeof what === "object") {
                setAsking(what.asks);
            }
        },
        // A refusal leaves the question to be answered again. A lost answer does not: it may be done.
        confirm: async (closeWorkers: boolean) => {
            if ((await came(confirmPutAway(place, closeWorkers))) !== "refused") {
                setAsking(null);
            }
        },
    };
}

/**
 * Puts a task away: its agents and its stack stopped, and listed with the done ones. Nothing is
 * deleted, so one that nothing goes on in goes at once under a pointer. It asks first while work
 * goes on in the task, which it stops, and while sessions of other tasks work for its sessions,
 * which it closes too if asked to (`putAwayAsks`); and always under a finger. `onDone` is told once
 * it went. Off while a pin keeps the task (`pinned.ts`), and says so, under a finger in a line
 * beside it. A member task is put away only with its group task, which takes every member: the
 * button puts that one away, and says so.
 */
export function PutAwayButton(
    props: TaskPlace & { label?: string; primary?: boolean; onDone?(): void },
) {
    const words = useWords();
    const touch = useTouch();
    const projects = useStore((state) => state.projects);
    const settings = useStore((state) => state.settings);
    const home = groupTaskOf(projects, props.task);
    const place = {
        project: home?.group.name ?? props.project,
        task: home?.task ?? props.task,
    };
    const { label, primary, onDone } = props;
    // Its members' pins keep a group's task too.
    const kept = kinKept(projects, place.task, words, !onMacOnly("task_pin"));
    const whole = home && groupPutAwaySaid(home, words);
    const does = [whole, putAwayDoes(settings)].filter((said) => said !== null).join(" ");
    const { busy, asking, keep, press, confirm } = usePutAway(place, onDone);
    return (
        <>
            <NeedsHost>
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
            </NeedsHost>
            {touch && kept !== null && <p className="put-away-said">{kept}.</p>}
            {asking && (
                <PutAwayAsk
                    {...place}
                    home={home}
                    under={asking}
                    busy={busy}
                    onPut={(closeWorkers) => void confirm(closeWorkers)}
                    onClose={keep}
                />
            )}
        </>
    );
}

interface AskProps extends TaskPlace {
    /** The group's task this is, where it was asked for on one of its members; else `null`. */
    home: GroupTask | null;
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
 * tasks working for them, and before any under a finger. The first are named with how they are
 * doing now, as long as the dialog is open. The others are listed, read again while it is open
 * whenever who works for whom changes, and a tick box, unticked to begin with, closes them too.
 * Their tasks stay. Asked for on a member of a group's task, it says that the whole of it goes.
 */
export function PutAwayAsk(props: AskProps) {
    const { project, task, home, under: first, busy, onPut, onClose } = props;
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
                <NeedsHost>
                    <button
                        type="button"
                        className="button button-primary"
                        onClick={() => onPut(ticked && rows.length > 0 && held === null)}
                    >
                        {busy ? "Putting away…" : "Put away"}
                    </button>
                </NeedsHost>
            }
        >
            <p className="dialog-subject">{task.name}</p>
            {home && <p>{groupPutAwaySaid(home, words)}</p>}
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
export function BringBackButton(place: TaskPlace) {
    const [busy, setBusy] = useState(false);
    const press = async () => {
        setBusy(true);
        await pressBringBack(place);
        setBusy(false);
    };
    return (
        <NeedsHost>
            <button
                type="button"
                className="button"
                disabled={busy}
                title="Not done: lists it with the others again. Nothing is started."
                onClick={() => void press()}
                {...macOnly("task_undone")}
            >
                Bring back
            </button>
        </NeedsHost>
    );
}

/**
 * In the task panel: when the task was put away and why, with the way back; the offer to put it
 * away once its pull request merged, or a group task's once every member's did; or else a quiet
 * way to put it away, which an open pull request holds in its own row of buttons
 * (`PullSection`), unless the part stands `alone`, where the pull request is not drawn.
 */
export function PutAwayPart({ project, task, alone = false }: TaskPlace & { alone?: boolean }) {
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
