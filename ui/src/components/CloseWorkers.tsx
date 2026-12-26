import { type CSSProperties, useEffect, useState } from "react";
import type { Descendant, Project, Session } from "../api/types";
import {
    atWorkSaid,
    helpersClosedSaid,
    type RunningRow,
    runningHeading,
    runningStoppedSaid,
    type WorkerRow,
} from "../closing";
import { standing } from "../deciding";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { workersKey } from "../workers";
import { StatusMark, useStatusLabel } from "./StatusMark";

/** How far down the list draws a session nested; those deeper are drawn as deep as that. */
const DRAWN_DEPTH = 4;

/**
 * What the core lists of the session or task `key` names, by `ask`, once it has answered: those
 * the dialog offers to close. Asked again whenever `again` changes (`useWorkersKey`), so that
 * the list follows who works for whom while the dialog is open; what was read stays drawn
 * meanwhile. Until the first answer, `known` if the caller read it already, else nothing; and
 * nothing if asking failed, so that the dialog still closes the one asked about alone.
 */
export function useAsked(
    key: string,
    again: string,
    ask: () => Promise<Descendant[]>,
    known?: Descendant[],
): Descendant[] {
    const [found, setFound] = useState(known === undefined ? null : { key, under: known });
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked again for another key, or when `again` changes
    useEffect(() => {
        let current = true;
        const keep = (under: Descendant[]) => {
            if (current) {
                setFound({ key, under });
            }
        };
        ask().then(keep, () => keep([]));
        return () => {
            current = false;
        };
    }, [key, again]);
    return found?.key === key ? found.under : [];
}

/**
 * What of the repository `find` picks out decides whom the core lists under its sessions
 * (`workersKey`), for `useAsked` to read its list again when it changes; empty if there is
 * none.
 */
export function useWorkersKey(find: (projects: Project[]) => Project | undefined): string {
    return useStore((state) => {
        const project = find(state.projects);
        return project ? workersKey(project) : "";
    });
}

interface Props {
    /** What stands over the list. */
    heading: string;
    rows: WorkerRow[];
    /** What the tick box says. */
    label: string;
    ticked: boolean;
    disabled: boolean;
    /** Why they cannot be taken along, such as one of them pinned: the tick box is then off. */
    held?: string | null;
    onTick(ticked: boolean): void;
}

/**
 * The sessions that closing would take along, each with its status and its task where that is
 * another, nested as they work for one another, and the tick box that takes them along,
 * unticked until the user ticks it. Those at work are named: closing them stops their agents in
 * the middle of a turn.
 */
export function WorkersToClose(props: Props) {
    const { heading, rows, label, ticked, disabled, held = null, onTick } = props;
    const words = useWords();
    const atWork = atWorkSaid(rows, words);
    return (
        <div className="close-workers">
            <p className="close-workers-heading">{heading}</p>
            <ul className="close-workers-list">
                {rows.map((row) => (
                    <Worker key={row.session.id} row={row} />
                ))}
            </ul>
            <label className="close-workers-tick">
                <input
                    type="checkbox"
                    checked={ticked && held === null}
                    disabled={disabled || held !== null}
                    onChange={(event) => onTick(event.target.checked)}
                />
                {label}
            </label>
            {held !== null && <p className="close-workers-note">{held}</p>}
            {atWork && <p className="close-workers-note">{atWork}</p>}
        </div>
    );
}

/** One session of the list: its status, its title, its task if another, and whether at work. */
function Worker({ row }: { row: WorkerRow }) {
    const { session, depth, task, atWork } = row;
    const status = useStatusLabel(standing(session), session.unread, session.background);
    return (
        <li className="worker-row" style={nestedBy(depth)}>
            <WorkerParts session={session} task={task} label={status} />
            {atWork && <span className="close-workers-status">{status}</span>}
        </li>
    );
}

/**
 * The sessions work goes on in as their task is put away (`runningRows`), each with its status,
 * that their agents are stopped, and which are closed for good. Nothing while there are none.
 */
export function RunningSessions({ rows }: { rows: RunningRow[] }) {
    const words = useWords();
    if (rows.length === 0) {
        return null;
    }
    const helpers = helpersClosedSaid(rows, words);
    return (
        <div className="close-workers">
            <p className="close-workers-heading">{runningHeading(rows, words)}</p>
            <ul className="close-workers-list">
                {rows.map((row) => (
                    <Running key={row.session.id} row={row} />
                ))}
            </ul>
            <p className="close-workers-note">{runningStoppedSaid(rows, words)}</p>
            {helpers !== null && <p className="close-workers-note">{helpers}</p>}
        </div>
    );
}

/** One of them: its status, in words too, its title, and its repository in a group's task. */
function Running({ row }: { row: RunningRow }) {
    const { session, repository } = row;
    const status = useStatusLabel(standing(session), session.unread, session.background);
    return (
        <li className="worker-row">
            <WorkerParts session={session} task={repository} label={status} />
            <span className="close-workers-status">{status}</span>
        </li>
    );
}

/** How far in a list of those who work for a session draws one `depth` down: at most so far. */
export function nestedBy(depth: number): CSSProperties {
    return { "--depth": Math.min(depth, DRAWN_DEPTH) - 1 } as CSSProperties;
}

interface PartsProps {
    session: Session;
    /**
     * The name of its task, where that is another, or of its repository in the list of a group's
     * task; else `null`.
     */
    task: string | null;
    /** What its status mark says, where not its own; none for a closed one. */
    label?: string;
    closed?: boolean;
}

/**
 * A session that works for another, as every list of them draws it: how it is doing (not for a
 * closed one), its title, and its task where that is another.
 */
export function WorkerParts({ session, task, label, closed = false }: PartsProps) {
    const words = useWords();
    return (
        <>
            {!closed && (
                <StatusMark
                    status={standing(session)}
                    unread={session.unread}
                    background={session.background}
                    {...(label === undefined ? {} : { label })}
                />
            )}
            <span className="worker-title">{session.title || words.untitled}</span>
            {task !== null && <span className="worker-task">{task}</span>}
        </>
    );
}
