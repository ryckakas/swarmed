import { useEffect, useRef, useState } from "react";
import { takeInSession } from "../actions";
import { api } from "../api";
import type { Changes, Older, OutsideSession, OutsideSessions } from "../api/types";
import { problemOf } from "../branchPrefix";
import {
    anyIntoNewTask,
    goesSaid,
    isCopy,
    noOutsideSaid,
    type OutsideScope,
    outsideCount,
    outsideHeading,
    outsideKey,
    outsideLead,
    outsideLine,
    outsideNote,
    outsideReading,
    outsideState,
    outsideTitle,
    scopeKey,
    scopeProject,
    takeInTitle,
    withOlder,
} from "../outside";
import { agentName, iconForAgent } from "../providerIcons";
import { skeletonWidth } from "../skeleton";
import { useStore } from "../store";
import { Dialog } from "./Dialog";
import { IconButton, ReloadIcon, TerminalIcon } from "./IconButton";
import { ProviderMark } from "./ProviderMark";
import { Skeleton } from "./Skeleton";

/** How many skeleton rows hold the list's room while a page of it is read. */
const SKELETON_ROWS = 3;

/**
 * The conversations started outside Swarmed that no session holds, such as in a terminal: a
 * repository's, opened from its row, or every one of Claude Code's on this machine, opened from
 * the new-task screen's From a terminal card. Each is listed by its agent, its title, when it
 * last changed, how many messages it holds, the folder it ran in and where it goes. Take in makes
 * a session of one: moved into the task whose worktree it ran in, or carried on as a copy, into a
 * new task with the folder's uncommitted changes unless the box leaves them out. The list is read
 * a page at a time, newest first, when it opens and on Refresh, which start from the first page,
 * and on Show older, which adds the next.
 */
export function OutsideSessionsDialog() {
    const scope = useStore((state) => state.outsideOf);
    if (scope === null) {
        return null;
    }
    // A key per list, so one's conversations never show under another's name.
    return <OutsideShown key={scopeKey(scope)} scope={scope} />;
}

/** Why taking in a conversation, known by its key, was refused. */
interface Refused {
    key: string;
    reason: string;
}

function OutsideShown({ scope }: { scope: OutsideScope }) {
    const showOutside = useStore((state) => state.showOutside);
    const [asked, setAsked] = useState(0);
    // The conversation being taken in, by its key, while that runs.
    const [taking, setTaking] = useState<string | null>(null);
    // The last take-in refused, said under its row until the next is asked for or a Refresh.
    const [refused, setRefused] = useState<Refused | null>(null);
    const [leaveOut, setLeaveOut] = useState(false);
    const pages = useOutsidePages(scopeProject(scope), asked);
    const { list, failed } = pages;
    const subtitle = outsideReading(list, pages.reading === "first");
    const changes: Changes = leaveOut ? "left_out" : "copied";
    const close = () => showOutside(null);
    const takeIn = (conversation: OutsideSession) => {
        const key = outsideKey(conversation);
        setTaking(key);
        setRefused(null);
        // Refused, the dialog stays open and says why beside the row, so that the user can close
        // the conversation in the terminal and press Take in again.
        takeInSession(conversation, changes).then(close, (error: unknown) => {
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
            title={outsideHeading(scope)}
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
            // In the footer, so that it coming once the list is read moves none of the list.
            aside={
                list !== null &&
                anyIntoNewTask(list.sessions) && (
                    <label className="outside-leave-out">
                        {/* The footer's fieldset disables it while one is taken in. */}
                        <input
                            type="checkbox"
                            checked={leaveOut}
                            onChange={(event) => setLeaveOut(event.target.checked)}
                        />
                        Leave out uncommitted changes
                    </label>
                )
            }
            className="outside-dialog"
        >
            <p className="outside-lead">{outsideLead(scope)}</p>
            <OutsideRows
                scope={scope}
                pages={pages}
                taking={taking}
                refused={refused}
                changes={changes}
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
    scope: OutsideScope;
    pages: OutsidePages;
    taking: string | null;
    refused: Refused | null;
    changes: Changes;
    onTakeIn(conversation: OutsideSession): void;
}

/**
 * The conversations listed, newest changed first, then Show older while there are older ones,
 * then what could not be asked. While the first page is read, skeleton rows as tall as
 * conversation rows stand in the list's place; while an older one is, they stand where it comes.
 */
function OutsideRows({ scope, pages, taking, refused, changes, onTakeIn }: RowsProps) {
    const { list, reading } = pages;
    if (list === null) {
        // Where the first reading failed, the dialog says why above its footer.
        return reading === "first" ? <SkeletonRows /> : null;
    }
    return (
        <>
            {list.sessions.length === 0 ? (
                <p className="outside-none">{noOutsideSaid(scope)}</p>
            ) : (
                <ul className="outside-list" aria-busy={reading !== null}>
                    {list.sessions.map((conversation) => (
                        <OutsideRow
                            key={outsideKey(conversation)}
                            conversation={conversation}
                            taking={taking}
                            refusal={
                                refused?.key === outsideKey(conversation) ? refused.reason : null
                            }
                            changes={changes}
                            onTakeIn={onTakeIn}
                        />
                    ))}
                </ul>
            )}
            <ShowOlder pages={pages} />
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
 * Show older, under the list while older conversations are left to read; skeleton rows in its
 * place while the next page is read, which the rows read then take.
 */
function ShowOlder({ pages }: { pages: OutsidePages }) {
    if (pages.reading === "older") {
        return <SkeletonRows />;
    }
    if ((pages.list?.older ?? null) === null) {
        return null;
    }
    return (
        <div className="outside-older">
            <button
                type="button"
                className="button"
                // While the first page is read again, the one shown is about to go.
                disabled={pages.reading !== null}
                onClick={pages.showOlder}
            >
                Show older
            </button>
        </div>
    );
}

/**
 * One conversation: its agent's mark, what it is called, the rest on quieter lines, the folder it
 * ran in and where it goes, and Take in, with why its last take-in was refused under it. Take in
 * is offered also where a move was open elsewhere when the agents were asked: the core asks
 * again, and says so if it still is. A copy is never refused for being open.
 */
function OutsideRow(props: {
    conversation: OutsideSession;
    taking: string | null;
    /** Why its last take-in was refused; `null` if it was not. */
    refusal: string | null;
    changes: Changes;
    onTakeIn(conversation: OutsideSession): void;
}) {
    const { conversation, taking, refusal, changes, onTakeIn } = props;
    const note = outsideNote(conversation);
    const now = Math.floor(Date.now() / 1000);
    const mine = taking === outsideKey(conversation);
    return (
        <li className="outside-item">
            <ProviderMark
                icon={iconForAgent(conversation.agent)}
                label={agentName(conversation.agent)}
            />
            <span className="outside-text">
                <span className="outside-title">{outsideTitle(conversation)}</span>
                <span className="outside-line">{outsideLine(conversation, now)}</span>
                <span className="outside-where">
                    <span className="outside-folder">{conversation.folder}</span>
                    <span className="outside-goes"> → {goesSaid(conversation.goes)}</span>
                </span>
                {note !== null && (
                    <span
                        className="outside-note"
                        data-state={isCopy(conversation.goes) ? "copy" : outsideState(conversation)}
                    >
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
                title={takeInTitle(conversation, changes)}
                onClick={() => onTakeIn(conversation)}
            >
                {mine ? "Taking in…" : "Take in"}
            </button>
        </li>
    );
}

/** Rows as tall as a conversation's, in the list's place while a page of it is read. */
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
                            <Skeleton width={skeletonWidth(at, 38, -6)} />
                        </span>
                        <span className="outside-where">
                            <Skeleton width={skeletonWidth(at, 62, -8)} />
                        </span>
                    </span>
                    <span className="button outside-take outside-take-skeleton">Take in</span>
                </li>
            ))}
        </ul>
    );
}

/** The pages of a list read so far, and how more are read. */
interface OutsidePages {
    /** The conversations of every page read, as one list; `null` until the first is read. */
    list: OutsideSessions | null;
    /** Which page is being read: the first, on opening or Refresh, or an older one. */
    reading: "first" | "older" | null;
    /** Why the last page could not be read. */
    failed: string | null;
    /** Reads the page after those read, and adds it to the list. */
    showOlder(): void;
}

/** What is done with a page once read, while it is still wanted. */
interface PageRead {
    /** Whether the page is still wanted: no list was read again since it was asked for. */
    current(): boolean;
    took(page: OutsideSessions): void;
    failed(problem: string): void;
    done(): void;
}

/** Reads the page of `project`'s conversations from `before`, and hands it on while wanted. */
function readPage(project: string | null, before: Older | null, read: PageRead) {
    api.outsideSessions(project, before)
        .then((page) => read.current() && read.took(page))
        .catch((error: unknown) => read.current() && read.failed(problemOf(error)))
        .finally(() => read.current() && read.done());
}

/**
 * The conversations of `project`, or of the whole machine for `null`, a page at a time: the
 * first when it opens and again each time `asked` changes, which drops the older pages read; and
 * the next on `showOlder`. An older page read for a list since read again is dropped.
 */
function useOutsidePages(project: string | null, asked: number): OutsidePages {
    const [list, setList] = useState<OutsideSessions | null>(null);
    const [reading, setReading] = useState<OutsidePages["reading"]>("first");
    const [failed, setFailed] = useState<string | null>(null);
    // Which reading of the first page the list is of now: what answers for another is dropped.
    const reads = useRef(0);
    const handling = (took: (page: OutsideSessions) => void): PageRead => {
        const at = reads.current;
        return {
            current: () => reads.current === at,
            took: (page) => {
                took(page);
                setFailed(null);
            },
            failed: setFailed,
            done: () => setReading(null),
        };
    };
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked exists to trigger a re-read
    useEffect(() => {
        reads.current += 1;
        setReading("first");
        readPage(project, null, handling(setList));
        return () => {
            reads.current += 1;
        };
    }, [project, asked]);
    const showOlder = () => {
        const before = list?.older ?? null;
        if (before === null || reading !== null) {
            return;
        }
        setReading("older");
        readPage(
            project,
            before,
            handling((page) => setList((was) => (was === null ? page : withOlder(was, page)))),
        );
    };
    return { list, reading, failed, showOlder };
}
