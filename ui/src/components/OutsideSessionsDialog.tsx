import { useEffect, useState } from "react";
import { takeInSession } from "../actions";
import { api } from "../api";
import type { OutsideSession, OutsideSessions } from "../api/types";
import { problemOf } from "../branchPrefix";
import {
    NO_OUTSIDE,
    outsideCount,
    outsideLine,
    outsideNote,
    outsideReading,
    outsideState,
    outsideTitle,
} from "../outside";
import { agentName, iconForAgent } from "../providerIcons";
import { skeletonWidth } from "../skeleton";
import { useStore } from "../store";
import { Dialog } from "./Dialog";
import { IconButton, ReloadIcon, TerminalIcon } from "./IconButton";
import { ProviderMark } from "./ProviderMark";
import { Skeleton } from "./Skeleton";

/** How many skeleton rows hold the list's room while the agents are asked. */
const SKELETON_ROWS = 3;

/**
 * The conversations of a repository's task worktrees that agents hold and no session does,
 * started outside Swarmed, such as in a terminal, opened from the repository's row: each by its
 * agent, its title, its task, when it last changed and how many messages it holds. Take in makes
 * a session of one in its task, which shows what was said and resumes it on its next message.
 * The agents are asked only when it opens and on Refresh.
 */
export function OutsideSessionsDialog() {
    const project = useStore((state) => state.outsideOf);
    if (project === null) {
        return null;
    }
    // A key per repository, so one's conversations never show under another's name.
    return <OutsideShown key={project} project={project} />;
}

/** Why taking in a conversation, known by its key, was refused. */
interface Refused {
    key: string;
    reason: string;
}

/** The key a conversation is known by in the list: two agents may give the same id. */
function keyOf(conversation: OutsideSession): string {
    return `${conversation.agent}/${conversation.id}`;
}

function OutsideShown({ project }: { project: string }) {
    const showOutside = useStore((state) => state.showOutside);
    const [asked, setAsked] = useState(0);
    // The conversation being taken in, by its key, while that runs.
    const [taking, setTaking] = useState<string | null>(null);
    // The last take-in refused, said under its row until the next is asked for or a Refresh.
    const [refused, setRefused] = useState<Refused | null>(null);
    const { list, reading, failed } = useOutsideList(project, asked);
    const subtitle = outsideReading(list, reading);
    const close = () => showOutside(null);
    const takeIn = (conversation: OutsideSession) => {
        const key = keyOf(conversation);
        setTaking(key);
        setRefused(null);
        const { agent, id, task } = conversation;
        // Refused, the dialog stays open and says why beside the row, so that the user can close
        // the conversation in the terminal and press Take in again.
        takeInSession(project, agent, id, task).then(close, (error: unknown) => {
            setTaking(null);
            setRefused({ key, reason: problemOf(error) });
        });
    };
    const refresh = () => {
        setRefused(null);
        setAsked((count) => count + 1);
    };
    return (
        <Dialog
            title="From a terminal"
            icon={<TerminalIcon />}
            badge={<OutsideCount list={list} />}
            // While the agents are asked again the list stays as it is, never dimmed: this says so.
            // The first time, the skeleton says it.
            {...(subtitle === null ? {} : { subtitle })}
            headActions={
                <IconButton label="Refresh" disabled={taking !== null} onClick={refresh}>
                    <ReloadIcon />
                </IconButton>
            }
            size="medium"
            fixedHeight={true}
            closeOnBackdrop={true}
            busy={taking !== null}
            // It closes itself once the session it takes in is open.
            keepOpenWhileBusy={true}
            onClose={close}
            problem={failed}
            className="outside-dialog"
        >
            <p className="outside-lead">
                Conversations started in a terminal or another app in {project}'s task worktrees,
                which no session here holds. One taken in shows what was said, and carries on in its
                task with your next message.
            </p>
            <OutsideRows
                list={list}
                reading={reading}
                taking={taking}
                refused={refused}
                onTakeIn={takeIn}
            />
        </Dialog>
    );
}

/** How many conversations there are, beside the heading; a skeleton in its place until read. */
function OutsideCount({ list }: { list: OutsideSessions | null }) {
    return (
        <span className="issues-count">
            {list === null ? <Skeleton width="13ch" /> : outsideCount(list)}
        </span>
    );
}

interface RowsProps {
    list: OutsideSessions | null;
    reading: boolean;
    taking: string | null;
    refused: Refused | null;
    onTakeIn(conversation: OutsideSession): void;
}

/**
 * The conversations listed, newest changed first, then what could not be asked. While the agents
 * are first asked, skeleton rows as tall as conversation rows stand in the list's place.
 */
function OutsideRows({ list, reading, taking, refused, onTakeIn }: RowsProps) {
    if (list === null) {
        // Where the first reading failed, the dialog says why above its footer.
        return reading ? <SkeletonRows /> : null;
    }
    return (
        <>
            {list.sessions.length === 0 ? (
                <p className="outside-none">{NO_OUTSIDE}</p>
            ) : (
                <ul className="outside-list" aria-busy={reading}>
                    {list.sessions.map((conversation) => (
                        <OutsideRow
                            key={keyOf(conversation)}
                            conversation={conversation}
                            taking={taking}
                            refusal={refused?.key === keyOf(conversation) ? refused.reason : null}
                            onTakeIn={onTakeIn}
                        />
                    ))}
                </ul>
            )}
            {list.problems.length > 0 && (
                <ul className="outside-problems">
                    {list.problems.map((problem) => (
                        <li key={problem}>{problem}</li>
                    ))}
                </ul>
            )}
        </>
    );
}

/**
 * One conversation: its agent's mark, what it is called, the rest on a quieter line, and Take
 * in, with why its last take-in was refused under it. Take in is offered also where it was open
 * elsewhere when the agents were asked: the core asks again, and says so if it still is.
 */
function OutsideRow(props: {
    conversation: OutsideSession;
    taking: string | null;
    /** Why its last take-in was refused; `null` if it was not. */
    refusal: string | null;
    onTakeIn(conversation: OutsideSession): void;
}) {
    const { conversation, taking, refusal, onTakeIn } = props;
    const state = outsideState(conversation);
    const note = outsideNote(conversation);
    const now = Math.floor(Date.now() / 1000);
    const mine = taking === keyOf(conversation);
    return (
        <li className="outside-item">
            <ProviderMark
                icon={iconForAgent(conversation.agent)}
                label={agentName(conversation.agent)}
            />
            <span className="outside-text">
                <span className="outside-title">{outsideTitle(conversation)}</span>
                <span className="outside-line">{outsideLine(conversation, now)}</span>
                {note !== null && (
                    <span className="outside-note" data-state={state}>
                        {note}
                    </span>
                )}
                {refusal !== null && (
                    <span className="outside-refused" role="alert">
                        {refusal}
                    </span>
                )}
            </span>
            <button
                type="button"
                className="button outside-take"
                disabled={taking !== null}
                title={takeInTitle(conversation)}
                onClick={() => onTakeIn(conversation)}
            >
                {mine ? "Taking in…" : "Take in"}
            </button>
        </li>
    );
}

/** What Take in says it does, where the pointer rests on it. */
function takeInTitle(conversation: OutsideSession): string {
    const into = `Take it in as a session in ${conversation.task}`;
    return outsideState(conversation) === "open"
        ? `${into}, if it is no longer open in a terminal`
        : into;
}

/** Rows as tall as a conversation's, in the list's place while the agents are asked. */
function SkeletonRows() {
    return (
        <ul className="outside-list outside-list-skeleton" aria-busy={true}>
            {Array.from({ length: SKELETON_ROWS }, (_, at) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: the rows are alike and never move.
                <li key={at} className="outside-item" aria-hidden="true">
                    <Skeleton className="outside-mark-skeleton" />
                    <span className="outside-text">
                        <span className="outside-title">
                            <Skeleton width={skeletonWidth(at, 46, 14)} />
                        </span>
                        <span className="outside-line">
                            <Skeleton width={skeletonWidth(at, 62, -8)} />
                        </span>
                    </span>
                    <span className="button outside-take outside-take-skeleton">Take in</span>
                </li>
            ))}
        </ul>
    );
}

/** The repository's conversations as last read, whether they are read now, and why they could not be. */
function useOutsideList(project: string, asked: number) {
    const [list, setList] = useState<OutsideSessions | null>(null);
    const [reading, setReading] = useState(true);
    const [failed, setFailed] = useState<string | null>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked exists to trigger a re-read
    useEffect(() => {
        let current = true;
        setReading(true);
        api.outsideSessions(project)
            .then((read) => {
                if (current) {
                    setList(read);
                    setFailed(null);
                }
            })
            .catch((error: unknown) => current && setFailed(problemOf(error)))
            .finally(() => current && setReading(false));
        return () => {
            current = false;
        };
    }, [project, asked]);
    return { list, reading, failed };
}
