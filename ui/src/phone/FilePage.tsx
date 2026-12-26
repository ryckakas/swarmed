import { type ReactNode, useCallback, useMemo, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import type { FileDiff, Project, Session, Task } from "../api/types";
import { useClosedByBack } from "../back";
import { IgnoredNote, ReadingLines } from "../components/DiffRows";
import { SafePresses } from "../components/SafePresses";
import { StatusMark } from "../components/StatusMark";
import { standing } from "../deciding";
import { parseDiff, splitPath } from "../diff";
import { groupNamed } from "../groups";
import { commentsOn, type ReviewComment } from "../review";
import { type FileShown, useStore } from "../store";
import { type Source, sourceKey, useFilesVersion } from "../useChanges";
import { useWords } from "../useWords";
import { CommentPanel } from "./CommentPanel";
import { FileLines, type Place } from "./FileLines";
import {
    commentOn,
    commentSaid,
    neighbours,
    type Picked,
    type Rows,
    rowOf,
    rowsOf,
    type WrittenOn,
} from "./picked";
import { ReviewFoot } from "./ReviewFoot";
import { useFocusBack } from "./useFocusBack";
import { useMovedBy } from "./useHold";
import { useShownDiff } from "./useShownDiff";
import "./file.css";

interface Props {
    /** The session on screen, whose conversation it lies over. */
    session: Session;
    file: FileShown;
}

/**
 * A changed file, open over the whole conversation it was opened from: whose it is and the way
 * back, its diff, whose lines are picked by a tap (`FileLines`), and at the foot the comment being
 * written on one (`CommentPanel`), or else what sends them all (`ReviewFoot`).
 *
 * It is one layer for Back whichever file it shows, and only the user closes it: one that leaves
 * the list of changes meanwhile stays, and says so. Its line picked, where it was left and what was
 * typed are in the store, so that they outlast it.
 */
export function FilePage({ session, file }: Props) {
    const words = useWords();
    const close = () => useStore.getState().showOnPhone(session.id, { file: null });
    useClosedByBack(close);
    useFocusBack();
    const task = useStore((state) =>
        state.projects.flatMap(({ tasks }) => tasks).find(({ id }) => id === file.taskId),
    );
    return (
        <section className="phone-file" aria-label={file.path} data-writing={file.at !== null}>
            <Head session={session} path={file.path} onClose={close} />
            {task === undefined ? (
                <p className="phone-file-aside">This {words.terms.task} is no longer there.</p>
            ) : (
                <Opened key={keyOf(file)} session={session} task={task} file={file} />
            )}
        </section>
    );
}

/** What a file is known by among those a session changed, as `useDiff` reads it. */
function keyOf({ source, path }: FileShown): string {
    return `${sourceKey(source)}:${path}`;
}

/** The way back, the file's name and folder, and whether the agent needs the user meanwhile. */
function Head({ session, path, onClose }: { session: Session; path: string; onClose: () => void }) {
    const { folder, name } = splitPath(path);
    return (
        <header className="phone-file-head">
            <button
                type="button"
                className="phone-icon-button"
                aria-label="Close the file"
                onClick={onClose}
            >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M13 8H3.5M7.5 3.5 3 8l4.5 4.5" />
                </svg>
            </button>
            <div className="phone-file-name">
                <h1>{name}</h1>
                {folder !== "" && (
                    <p>
                        {/* Kept left to right inside the right-to-left box that cuts its start. */}
                        <bdi>{folder}</bdi>
                    </p>
                )}
            </div>
            <Needs session={session} onPress={onClose} />
        </header>
    );
}

/**
 * How the session stands, and in its place, once it waits for the user, the way to what it asks:
 * that is docked right under the file. The room for the words is there all along, so that nothing
 * moves as they come, and they take no press in their first moment.
 */
function Needs({ session, onPress }: { session: Session; onPress: () => void }) {
    const words = useWords();
    const said = words.status.waiting[0] ?? "Needs you";
    const waits = standing(session) === "waiting";
    return (
        <div className="phone-file-needs">
            <span className="phone-file-needs-room" aria-hidden="true">
                {said}
            </span>
            {!waits && (
                <StatusMark
                    status={standing(session)}
                    unread={session.unread}
                    background={session.background}
                />
            )}
            {/* There from the start, so that a screen reader tells what comes into it. */}
            <div role="status">
                {waits && (
                    <SafePresses>
                        <button type="button" className="phone-file-needs-button" onClick={onPress}>
                            {said}
                        </button>
                    </SafePresses>
                )}
            </div>
        </div>
    );
}

/** One file, from when it is opened until another is: its diff, and what is at its foot. */
function Opened({ session, task, file }: { session: Session; task: Task; file: FileShown }) {
    const { taskId, source, path, at } = file;
    const { version } = useFilesVersion(task);
    const { shown, ignored, onTake } = useShownDiff(source, path, version, at !== null);
    const comments = useStore(useShallow((state) => commentsOn(state.reviews[taskId], path)));
    const turnless = useStore(({ projects }) => isTurnless(projects, source));
    const read = turnless || typeof shown === "string" ? null : shown;
    const text = read?.diff.text ?? "";
    const rows = useMemo(() => rowsOf(path, parseDiff(text)), [path, text]);
    const shows = useShows(session.id, keyOf(file));
    // What is under the finger is another thing once a line was tapped, as that is scrolled into
    // view and the panel comes, once that goes, and once the newer diff was taken.
    const [moves, setMoves] = useState(0);
    useMovedBy(`${moves} ${at !== null}`);
    const onPick = useCallback(
        (line: Picked) => {
            setMoves((count) => count + 1);
            shows.pick(line);
        },
        [shows],
    );
    const take = () => {
        setMoves((count) => count + 1);
        onTake?.();
    };
    return (
        <>
            {read === null ? (
                <Unread said={typeof shown === "string" ? shown : null} turnless={turnless} />
            ) : (
                <FileLines
                    rows={rows}
                    picked={at}
                    comments={comments}
                    onPick={onPick}
                    left={shows.left}
                    onLeft={shows.keep}
                    // The panel says it while a comment is written, and offers it once that is done.
                    onTake={onTake && at === null ? take : null}
                    after={<Under diff={read.diff} lines={rows.lines.length} of={source.kind} />}
                >
                    {read.diff.ignored && <IgnoredNote />}
                </FileLines>
            )}
            {at === null ? (
                <ReviewFoot sessionId={session.id} taskId={taskId} source={source} />
            ) : (
                <Writing
                    taskId={taskId}
                    path={path}
                    picked={at}
                    rows={read && rows}
                    comments={comments}
                    ignored={ignored}
                    newer={read !== null && read.version !== version}
                    onPick={shows.pick}
                    onClose={shows.close}
                />
            )}
        </>
    );
}

interface WritingProps {
    /** Whose comments they are. */
    taskId: number;
    path: string;
    picked: Picked;
    /** The diff shown; `null` while there is none. */
    rows: Rows | null;
    comments: ReviewComment[];
    ignored: boolean | null;
    newer: boolean;
    onPick(line: Picked): void;
    onClose(): void;
}

/** The comment on the line picked, kept in the store with every letter. */
function Writing(props: WritingProps) {
    const { taskId, path, picked, rows, comments, ignored, newer, onPick, onClose } = props;
    const comment = useStore((state) => state.comment);
    const row = rows && rowOf(rows, picked);
    const on: WrittenOn = {
        path,
        picked,
        line: row === null ? undefined : rows?.lines[row],
        was: commentOn(comments, path, picked),
        ignored,
    };
    return (
        <CommentPanel
            on={on}
            beside={neighbours(rows?.lines ?? [], row)}
            gone={rows !== null && row === null}
            newer={newer}
            onSay={(said) => comment(taskId, commentSaid(on, said))}
            onPick={onPick}
            onClose={onClose}
        />
    );
}

/**
 * What the store keeps of the file `key` open over session `sessionId`: the line picked in it, and
 * where it is left. The functions stay the same, as every line is drawn with one of them.
 */
function useShows(sessionId: number, key: string) {
    return useMemo(() => {
        const shows = () => useStore.getState().phoneShows[sessionId];
        const { showOnPhone } = useStore.getState();
        const picked = (at: Picked | null) => {
            const file = shows()?.file;
            if (file) {
                showOnPhone(sessionId, { file: { ...file, at } });
            }
        };
        return {
            pick: (line: Picked) => picked(line),
            close: () => picked(null),
            left: shows()?.left[key],
            keep: (place: Place) => {
                // A session closed on the Mac takes the file with it, and nothing is kept of it.
                const left = shows()?.left;
                if (left) {
                    showOnPhone(sessionId, { left: { ...left, [key]: place } });
                }
            },
        };
    }, [sessionId, key]);
}

/**
 * Whether `source` stands for a turn that is not known. A group has no repository, and so its task no
 * diff of its own: a comment opens from that only where it was made on one of its turns, and none
 * could be told (`CommentsSheet`).
 */
function isTurnless(projects: Project[], source: Source): boolean {
    return source.kind === "task" && groupNamed(projects, source.project) !== undefined;
}

/** In place of a diff that is not there: that it is read, or why it could not be. */
function Unread({ said, turnless }: { said: string | null; turnless: boolean }) {
    if (turnless) {
        return (
            <p className="phone-file-aside">
                Which turn this comment was made on is not known, so there is no diff to show. The
                comment is kept until you send it.
            </p>
        );
    }
    if (said === null) {
        return <ReadingLines said="Reading the diff…" className="phone-file-reading" />;
    }
    return <p className="phone-file-aside changes-error">{said}</p>;
}

/** That a file has no change at all, by whose changes are shown. */
const UNCHANGED: Record<Source["kind"], string> = {
    task: "Nothing is changed in this file any more.",
    // It may never have: a comment made on one turn opens the latest.
    turn: "This turn changed nothing in this file.",
};

/** What is said under a file's lines, or in their place where it has none. */
function Under(props: { diff: FileDiff; lines: number; of: Source["kind"] }): ReactNode {
    const { diff, lines, of } = props;
    if (diff.truncated) {
        return <p className="changes-note">The diff is longer; the rest is not shown.</p>;
    }
    if (lines > 0) {
        return null;
    }
    return (
        <p className="changes-note">
            {diff.text === "" ? UNCHANGED[of] : "This change has no lines to show."}
        </p>
    );
}
