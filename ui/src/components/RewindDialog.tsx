import { useEffect, useMemo, useState } from "react";
import { rewindSession } from "../actions";
import { api } from "../api";
import type { AgentEvent, FileChange, RewindCheck, SessionStatus } from "../api/types";
import {
    groupTaskOfSession,
    type MemberTask,
    membersOf,
    namedByRepository,
    type RepositoryFile,
} from "../groups";
import {
    commitsSaid,
    commitsStaySaid,
    filesSaid,
    type Lines,
    linesChanged,
    messageTyped,
    resumesSaid,
    rewindChoices,
    toolsSaid,
    turnsCounted,
    turnsGoing,
    worktreesSaid,
} from "../rewind";
import { type Rewinding, useStore } from "../store";
import { findSession } from "../tree";
import { useWords } from "../useWords";
import { capitalized, withArticle } from "../wording";
import { Dialog } from "./Dialog";

/** How many of the files that would go back are named; the rest are counted. */
const FILES_NAMED = 8;

/** How many of the turns that would go are listed; the rest are counted. */
const TURNS_NAMED = 8;

/** What becomes of a file as the files go back, by how it differs from then to now. */
const GOING: Record<FileChange["kind"], string> = {
    added: "comes back",
    deleted: "is deleted",
    modified: "changes back",
};

/** An arrow going round backwards, to before. */
const REWIND_ICON = (
    <>
        <path d="M2.5 3v3.5H6" />
        <path d="M2.8 6.5A5.5 5.5 0 1 1 3 10" />
    </>
);

/** Whether a session's agent is in a turn: at work, or waiting for the user within it. */
function inTurn(status: SessionStatus | null): boolean {
    return status === "working" || status === "waiting";
}

/** A reason as the start of a line, the core's words otherwise as they are. */
function capitalizedOrNull(reason: string | null): string | null {
    return reason === null ? null : capitalized(reason);
}

/** What went wrong, in the core's words. */
function said(error: unknown): string {
    return String(error).replace(/^Error: /, "");
}

/**
 * Asks how to take a session back to before one of its messages: the message in full, the turns
 * that go with it, and whether its files go back too. Opened from a message's Edit from here,
 * which names the message, or by `/rewind`, which leaves it to be chosen here. Says what cannot
 * be undone, and what the core refuses before anything is tried: a turn under way can be
 * stopped from here.
 */
export function RewindDialog() {
    const rewinding = useStore((state) => state.rewinding);
    if (!rewinding) {
        return null;
    }
    const key = `${rewinding.sessionId}-${rewinding.message ?? "choose"}`;
    return <RewindAsked key={key} rewinding={rewinding} />;
}

function RewindAsked({ rewinding }: { rewinding: Rewinding }) {
    const { sessionId } = rewinding;
    const words = useWords();
    const askToRewind = useStore((state) => state.askToRewind);
    const events = useStore((state) => state.events[sessionId]);
    const status = useStore((state) => findSession(state.projects, sessionId)?.status ?? null);
    const members = useGroupMembers(sessionId);
    const choices = useMemo(() => rewindChoices(events ?? []), [events]);
    const [message, setMessage] = useState(rewinding.message ?? choices[0]?.number ?? null);
    const [files, setFiles] = useState(false);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const check = useCheck(sessionId, message, status, setProblem);
    // Files a message cannot take back are not taken back, whatever was ticked before it.
    const withFiles = files && check?.files_refused === null;
    const close = () => askToRewind(null);
    // Why one message was refused says nothing of another.
    const choose = (number: number) => {
        setProblem(null);
        setMessage(number);
    };
    const go = () => {
        if (message === null) {
            return;
        }
        setBusy(true);
        setProblem(null);
        rewindSession(sessionId, message, withFiles)
            .then(close)
            .catch((error: unknown) => {
                setProblem(said(error));
                setBusy(false);
            });
    };
    const refused = check?.refused ?? null;
    return (
        <Dialog
            title={
                rewinding.message === null
                    ? `Take the ${words.session} back to before which message?`
                    : `${words.editHere}?`
            }
            icon={REWIND_ICON}
            size="medium"
            onClose={close}
            dismiss="Keep it as it is"
            busy={busy}
            problem={capitalizedOrNull(problem)}
            actions={
                <button
                    type="button"
                    className="button button-primary"
                    disabled={busy || check === null || refused !== null}
                    onClick={go}
                >
                    {withFiles ? "Take back, files too" : "Take back"}
                </button>
            }
        >
            {rewinding.message === null && (
                <MessagePicker choices={choices} message={message} onMessage={choose} />
            )}
            {message === null && <p>Nothing has been sent to this {words.session} yet.</p>}
            {message !== null && (
                <>
                    <blockquote className="rewind-quote">
                        {messageTyped(events ?? [], message) || "(a message with files only)"}
                    </blockquote>
                    <p className="rewind-intro">
                        The {words.session} goes back to just before this message. The message and
                        what followed it no longer count: they stay in the conversation, folded, and
                        the message goes back into the box to edit and send again.
                        {check !== null &&
                            refused === null &&
                            ` ${resumesSaid(check.resumes, words.terms.agent)}`}
                    </p>
                    <WhatGoes
                        sessionId={sessionId}
                        events={events ?? []}
                        message={message}
                        busy={inTurn(status)}
                    />
                </>
            )}
            {refused !== null && (
                <Refused sessionId={sessionId} refused={refused} stoppable={inTurn(status)} />
            )}
            {check !== null && refused === null && (
                <RewindChoices
                    check={check}
                    members={members}
                    files={withFiles}
                    onFiles={setFiles}
                />
            )}
        </Dialog>
    );
}

/**
 * The members of the group task session `sessionId` works in, whose files its rewind takes back
 * together, listed by repository; `null` for any other session.
 */
function useGroupMembers(sessionId: number): MemberTask[] | null {
    const projects = useStore((state) => state.projects);
    return useMemo(() => {
        const home = groupTaskOfSession(projects, sessionId);
        return home ? membersOf(projects, home.task.id) : null;
    }, [projects, sessionId]);
}

/**
 * What taking the session back to before `message` would do, read again as it changes and as
 * the session's status does: a turn that ends, or is stopped, lifts the refusal it caused.
 */
function useCheck(
    sessionId: number,
    message: number | null,
    status: SessionStatus | null,
    onProblem: (problem: string | null) => void,
): RewindCheck | null {
    // Kept with the message it was read for: another message's is never shown meanwhile, and
    // the same one's stays on screen while it is read again.
    const [read, setRead] = useState<{ message: number; check: RewindCheck } | null>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: `status` asks for it again
    useEffect(() => {
        if (message === null) {
            return;
        }
        let current = true;
        api.sessionRewindCheck(sessionId, message)
            .then((check) => current && setRead({ message, check }))
            .catch((error: unknown) => current && onProblem(said(error)));
        return () => {
            current = false;
        };
    }, [sessionId, message, status, onProblem]);
    return read !== null && read.message === message ? read.check : null;
}

/**
 * The lines each of `messages`' turns added and removed, where the session keeps their
 * checkpoints; none for a turn whose are not kept, or cannot be read.
 */
function useTurnLines(sessionId: number, messages: number[]): Record<number, Lines> {
    const wanted = messages.join(" ");
    const [lines, setLines] = useState<Record<number, Lines>>({});
    useEffect(() => {
        let current = true;
        const asked = wanted.split(" ").filter(Boolean).map(Number);
        api.sessionTurns(sessionId)
            .then((turns) => {
                const kept = new Set(turns.map((turn) => turn.message));
                for (const message of asked.filter((one) => kept.has(one))) {
                    api.sessionTurnChanges(sessionId, message)
                        .then((changes) => {
                            if (current) {
                                setLines((was) => ({ ...was, [message]: linesChanged(changes) }));
                            }
                        })
                        .catch(() => undefined);
                }
            })
            // Only the counts of lines are left out: the turns are listed all the same.
            .catch(() => undefined);
        return () => {
            current = false;
        };
    }, [sessionId, wanted]);
    return lines;
}

/** The lines a turn added and removed, in their colours. */
function LinesSaid({ lines }: { lines: Lines | undefined }) {
    if (!lines || (lines.added === 0 && lines.removed === 0)) {
        return null;
    }
    return (
        <span className="rewind-turn-lines">
            {lines.added > 0 && <span className="rewind-added">+{lines.added}</span>}
            {lines.removed > 0 && <span className="rewind-removed">−{lines.removed}</span>}
        </span>
    );
}

/**
 * The turns that go with the message: each by its number, with how many tools its agent called
 * and the lines it changed; one under way is drawn moving.
 */
function WhatGoes(props: {
    sessionId: number;
    events: AgentEvent[];
    message: number;
    busy: boolean;
}) {
    const { sessionId, events, message, busy } = props;
    const words = useWords();
    const turns = useMemo(() => turnsGoing(events, message, busy), [events, message, busy]);
    const named = turns.slice(0, TURNS_NAMED);
    const lines = useTurnLines(
        sessionId,
        named.filter((turn) => !turn.running).map((turn) => turn.message),
    );
    if (turns.length === 0) {
        return null;
    }
    const more = turns.length - named.length;
    return (
        <div className="rewind-going">
            <span className="rewind-label">
                What no longer counts: {turnsCounted(turns.length, words.turn, words.turns)}
            </span>
            <ol className="rewind-turns">
                {named.map((turn) => (
                    <li key={turn.message} className="rewind-turn" data-running={turn.running}>
                        <span className="rewind-turn-name">
                            {capitalized(words.turn)} {turn.message + 1}
                        </span>
                        <span className="rewind-turn-said">{toolsSaid(turn.tools)}</span>
                        {turn.running ? (
                            <span className="rewind-turn-running">{words.status.working[0]}…</span>
                        ) : (
                            <LinesSaid lines={lines[turn.message]} />
                        )}
                    </li>
                ))}
                {more > 0 && <li className="rewind-turn rewind-turn-more">and {more} more</li>}
            </ol>
        </div>
    );
}

/** Why the session cannot be taken back now, and a way to stop the turn that holds it. */
function Refused(props: { sessionId: number; refused: string; stoppable: boolean }) {
    const { sessionId, refused, stoppable } = props;
    const words = useWords();
    const report = useStore((state) => state.report);
    const [stopping, setStopping] = useState(false);
    const stop = () => {
        setStopping(true);
        api.sessionInterrupt(sessionId)
            .catch(report)
            .finally(() => setStopping(false));
    };
    return (
        <div className="rewind-refused" role="alert">
            <svg className="rewind-refused-icon" viewBox="0 0 16 16" aria-hidden="true">
                <path d="M8 2l6.5 11.5h-13z" />
                <path d="M8 6.5v3M8 11.5v.01" />
            </svg>
            <span className="rewind-refused-said">{capitalized(refused)}</span>
            {stoppable && (
                <button type="button" className="button" disabled={stopping} onClick={stop}>
                    <svg className="rewind-stop-icon" viewBox="0 0 16 16" aria-hidden="true">
                        <rect x="3.5" y="3.5" width="9" height="9" rx="1.5" />
                    </svg>
                    Stop the {words.turn}
                </button>
            )}
        </div>
    );
}

/** The messages `/rewind` can take the session back to before, the latest first. */
function MessagePicker(props: {
    choices: { number: number; text: string }[];
    message: number | null;
    onMessage(message: number): void;
}) {
    const { choices, message, onMessage } = props;
    return (
        <fieldset className="rewind-messages">
            <legend>Back to before</legend>
            {choices.map((choice) => (
                <label key={choice.number} className="rewind-choice">
                    <input
                        type="radio"
                        name="rewind-message"
                        checked={choice.number === message}
                        onChange={() => onMessage(choice.number)}
                    />
                    {choice.text || "(a message with files only)"}
                </label>
            ))}
        </fieldset>
    );
}

/**
 * What goes back and what does not: the conversation only, or the files too, which are named
 * with what becomes of each, by repository for a group task's session (`members`); and what
 * never comes back.
 */
function RewindChoices(props: {
    check: RewindCheck;
    /** The members of the group task the session works in; `null` for any other session. */
    members: MemberTask[] | null;
    files: boolean;
    onFiles(files: boolean): void;
}) {
    const { check, members, files, onFiles } = props;
    const words = useWords();
    const { push, pullRequest } = words.terms;
    const filesOut = check.files_refused;
    const group = members !== null;
    const commits = commitsSaid(check.commits_since, words.terms, group);
    const where = worktreesSaid(words.terms, group);
    return (
        <>
            <fieldset className="rewind-ways">
                <legend className="rewind-label">What goes back</legend>
                <label className="rewind-way">
                    <input
                        type="radio"
                        className="rewind-way-input"
                        name="rewind-files"
                        checked={!files}
                        onChange={() => onFiles(false)}
                    />
                    <span>
                        <strong>Conversation only</strong>: the files stay as they are now.
                    </span>
                </label>
                <label className="rewind-way">
                    <input
                        type="radio"
                        className="rewind-way-input"
                        name="rewind-files"
                        checked={files}
                        disabled={filesOut !== null}
                        onChange={() => onFiles(true)}
                    />
                    <span>
                        <strong>Conversation and files</strong>: {where.goesBack} goes back to how
                        it was before this message, and the files can be put back afterwards.
                    </span>
                </label>
            </fieldset>
            {filesOut === null ? (
                <div className="rewind-files-box">
                    <span className="rewind-files-said">{filesSaid(check.files.length)}</span>
                    <FilesGoingBack check={check} members={members} />
                </div>
            ) : (
                <p className="aside rewind-files-out">The files cannot go back: {filesOut}.</p>
            )}
            <p className="aside rewind-aside">
                {commits ?? commitsStaySaid(words.terms, group)} Nothing outside {where.outside}{" "}
                comes back: {withArticle(push)}, {withArticle(pullRequest)}, a database, a package
                installed elsewhere. Files git ignores are left as they are.
            </p>
        </>
    );
}

/**
 * The files that would go back, each by its path with what becomes of it, named up to a few: for
 * a group task's session (`members`) under each repository's name, each path without its folder.
 */
function FilesGoingBack({ check, members }: { check: RewindCheck; members: MemberTask[] | null }) {
    const words = useWords();
    if (check.files.length === 0) {
        return null;
    }
    if (members === null) {
        const named = check.files.slice(0, FILES_NAMED);
        const more = check.files.length - named.length;
        return <FileLines files={named.map((file) => ({ file, shown: file.path }))} more={more} />;
    }
    // Chosen once grouped, so a repository is never left out for another's files.
    const { lists, more } = namedByRepository(check.files, members, FILES_NAMED);
    return (
        <>
            {lists.map(({ repository, files }) => (
                <div key={repository ?? ""} className="rewind-repository">
                    <span className="rewind-repository-name">
                        {repository ?? `Outside every ${words.terms.repository}`}
                    </span>
                    <FileLines files={files} more={0} />
                </div>
            ))}
            {/* After every list, as it counts the files of any of them. */}
            {more > 0 && <p className="rewind-files-more">and {more} more</p>}
        </>
    );
}

/** Files that would go back, each by the path shown with what becomes of it, and how many more. */
function FileLines({ files, more }: { files: RepositoryFile<FileChange>[]; more: number }) {
    return (
        <ul className="rewind-files">
            {files.map(({ file, shown }) => (
                <li key={file.path} className="rewind-file">
                    <span className="rewind-file-path" title={file.path}>
                        {shown}
                    </span>
                    <span className="rewind-file-going" data-kind={file.kind}>
                        {GOING[file.kind]}
                    </span>
                </li>
            ))}
            {more > 0 && <li className="rewind-file rewind-file-more">and {more} more</li>}
        </ul>
    );
}
