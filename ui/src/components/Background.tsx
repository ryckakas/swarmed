import { Suspense, useCallback, useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { BackgroundTask } from "../api/types";
import { kindLabel, stopOffered, stopRow, unstoppableSaid } from "../background";
import { useStore } from "../store";
import { useCutShort } from "../useCutShort";
import { useWords } from "../useWords";
import { lazyPart, type MissingPart } from "./lazyPart";
import { onMacOnly } from "./OnTheMac";
import { ReloadOffer } from "./ReloadOffer";
import { Skeleton } from "./Skeleton";

// Drawn by the terminal's own code, loaded when first wanted, as the session's terminal is.
const BackgroundOutput = lazyPart<{ task: BackgroundTask }>(
    async () => (await import("./BackgroundOutput")).BackgroundOutput,
    MissingOutput,
);

/** How often the list is read again: something left running can end at any moment. */
const POLL_MS = 4000;

/**
 * What the task's agents left running, and its background actions' runs, read again from time
 * to time and whenever one of them starts or ends. `null` until it has been read, a string if
 * it could not be. A window elsewhere that is not served them never asks.
 */
export function useBackground(project: string, task: string) {
    const [tasks, setTasks] = useState<BackgroundTask[] | string | null>(null);
    const heard = useStore((state) => state.backgroundHeard);
    const read = useCallback(
        () => api.taskBackground(project, task).then(setTasks, (error) => setTasks(String(error))),
        [project, task],
    );
    // biome-ignore lint/correctness/useExhaustiveDependencies: a new report means read again
    useEffect(() => {
        if (onMacOnly("task_background")) {
            return;
        }
        void read();
        const timer = setInterval(read, POLL_MS);
        return () => clearInterval(timer);
    }, [read, heard]);
    return { tasks, read };
}

/** How many of them still run. */
export function runningCount(tasks: BackgroundTask[] | string | null): number {
    return Array.isArray(tasks) ? tasks.filter((task) => task.state === "running").length : 0;
}

interface Props {
    tasks: BackgroundTask[] | string | null;
    /** Reads the list again, after one of them was asked to stop. */
    onChanged(): void;
}

/**
 * The list of what was left running, each with how it stands and a way to stop it: what the
 * agents left, and the background actions' runs. Until it is first read, a skeleton row stands
 * where the first will be.
 */
export function Background({ tasks, onChanged }: Props) {
    const words = useWords();
    if (tasks === null) {
        return <SkeletonRow />;
    }
    if (typeof tasks === "string") {
        return <p className="changes-note changes-error">{tasks}</p>;
    }
    if (tasks.length === 0) {
        return <p className="changes-note">{words.noBackground}</p>;
    }
    return (
        <ul className="background-list">
            {tasks.map((task) => (
                <Row key={`${task.session_id}-${task.task_id}`} task={task} onChanged={onChanged} />
            ))}
        </ul>
    );
}

/** A row as tall as one with what it is and how it stands, in the list's place while it is read. */
function SkeletonRow() {
    return (
        <ul className="background-list" aria-busy={true}>
            <li className="background-row">
                <p className="unseen">Reading…</p>
                <p className="background-what" aria-hidden="true">
                    <Skeleton width="62%" />
                </p>
                {/* Each in a span of its own, so that the line is a line of words tall. */}
                <p className="background-facts" aria-hidden="true">
                    <span>
                        <Skeleton width="7ch" />
                    </span>
                    <span>
                        <Skeleton width="7ch" />
                    </span>
                    <span>
                        <Skeleton width="18ch" />
                    </span>
                </p>
            </li>
        </ul>
    );
}

/**
 * The terminal's room, at its size, while its code loads the first time: a line of what was
 * printed stands in it, so nothing under it moves when the terminal comes.
 */
function OutputRoom() {
    return (
        <div className="background-output" aria-busy={true}>
            <p className="unseen">Reading…</p>
            <div className="background-output-terminal">
                <Skeleton width="58%" />
            </div>
        </div>
    );
}

function MissingOutput(part: MissingPart) {
    return (
        <div className="background-output">
            <div className="background-output-terminal">
                <ReloadOffer said="What it printed could not be shown." {...part} />
            </div>
        </div>
    );
}

function Row({ task, onChanged }: { task: BackgroundTask; onChanged(): void }) {
    const words = useWords();
    const report = useStore((state) => state.report);
    const open = useStore((state) => state.open);
    const openSub = useStore((state) => state.openSub);
    // A sub-agent tied to the call that started it can be followed in its own conversation.
    const call = task.kind === "local_agent" ? task.tool_use_id : null;
    const offered = stopOffered(task);
    const [stopping, setStopping] = useState(false);
    const [showing, setShowing] = useState(false);
    const stop = () => {
        setStopping(true);
        stopRow(api, task)
            .then(onChanged, report)
            .finally(() => setStopping(false));
    };
    return (
        <li className="background-row" data-state={task.state}>
            {call === null ? (
                <p className="background-what">{task.description || task.task_id}</p>
            ) : (
                <button
                    type="button"
                    className="background-what background-open"
                    title={`Show what this ${words.subAgent} says and does`}
                    onClick={() => void openSub(api, task.session_id, call)}
                >
                    {task.description || task.task_id}
                </button>
            )}
            <p className="background-facts">
                <span className="background-state">{words.backgroundState[task.state]}</span>
                <span>{kindLabel(task, words)}</span>
                <button
                    type="button"
                    className="background-session"
                    title={words.backgroundOwner}
                    onClick={() => void open(api, task.session_id)}
                >
                    {task.session_title || words.sessionNumbered(task.session_id)}
                </button>
            </p>
            {task.summary && task.state !== "running" && <Summary text={task.summary} />}
            {task.output && (
                <button
                    type="button"
                    className="button background-show"
                    aria-expanded={showing}
                    onClick={() => setShowing((shown) => !shown)}
                >
                    {showing ? "Hide what it printed" : "Show what it printed"}
                </button>
            )}
            {showing && (
                <Suspense fallback={<OutputRoom />}>
                    <BackgroundOutput task={task} />
                </Suspense>
            )}
            {offered === "cannot" && (
                <p className="background-summary">{unstoppableSaid(task, words)}</p>
            )}
            {offered === "button" && (
                <button
                    type="button"
                    className="button background-stop"
                    disabled={stopping}
                    onClick={stop}
                >
                    {words.stopBackground}
                </button>
            )}
        </li>
    );
}

/**
 * What a finished one said of itself. A long one shows its first lines and a way to read the
 * rest, which then scrolls inside the row: a few long summaries would make the list hard to scan.
 */
function Summary({ text }: { text: string }) {
    const said = useRef<HTMLParagraphElement>(null);
    const [open, setOpen] = useState(false);
    const long = useCutShort(said, text, !open);
    return (
        <>
            <p ref={said} className="background-said" data-folded={!open}>
                {text}
            </p>
            {(long || open) && (
                <button
                    type="button"
                    className="button background-show"
                    aria-expanded={open}
                    onClick={() => setOpen((was) => !was)}
                >
                    {open ? "Show less" : "Show all"}
                </button>
            )}
        </>
    );
}
