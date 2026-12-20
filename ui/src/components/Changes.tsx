import { useEffect, useMemo, useState } from "react";
import { sendOrQueue } from "../actions";
import { api } from "../api";
import type {
    FileChange,
    FileDiff,
    FileVersion,
    Project,
    SkippedFile,
    Task,
    Turn,
    VersionSide,
} from "../api/types";
import { splitPath } from "../diff";
import { openable, opensInEditor } from "../files";
import { type ReviewComment, reviewMessage } from "../review";
import { useStore } from "../store";
import {
    choiceOf,
    chosenTurn,
    type TurnChoice,
    turnNotes,
    turnOptions,
    WHOLE,
} from "../turnChanges";
import { useWords } from "../useWords";
import {
    type CompareMode,
    MODE_NAMES,
    modeShown,
    modesFor,
    type ShownAs,
    shownAs,
    sideThere,
    type Versions,
} from "../versions";
import { DiffLines } from "./DiffRows";
import { FilePreview } from "./FilePreview";
import { EditorIcon } from "./IconButton";
import { ImageCompare } from "./ImageCompare";
import { Picker } from "./Picker";
import { Segmented } from "./Segmented";

interface Props {
    project: Project;
    task: Task;
}

/**
 * The files a task has changed, each opening into its diff, or those one turn of the session on
 * screen changed: the worktree before its message went, against when it ended. Read-only.
 */
export function Changes({ project, task }: Props) {
    // Goes up when one of the task's agents finishes a tool call, which is when files change.
    const edits = useStore((state) => state.edits[task.id] ?? 0);
    const sessionId = useStore((state) => state.selectedSessionId);
    const [manual, setManual] = useState(0);
    const version = edits + manual;
    const turns = useTurns(sessionId, version);
    const [choice, setChoice] = useState<TurnChoice | null>(null);
    const turn = chosenTurn(choice, sessionId, turns);
    const source: Source =
        turn && sessionId !== null
            ? { kind: "turn", session: sessionId, message: turn.message }
            : { kind: "task", project: project.name, task: task.name };
    const read = useChanges(source, version);
    const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
    const changes = typeof read === "object" && read !== null ? read.files : read;
    const files = Array.isArray(changes) ? changes : [];
    const toggle = (path: string) => setOpen((current) => toggled(current, path));
    const report = useStore((state) => state.report);
    const openFile = (path: string) =>
        void api.taskOpenFile(project.name, task.name, path).catch(report);
    const words = useWords();

    return (
        <section className="changes" aria-label={words.changes}>
            {turns.length > 0 && (
                <div className="changes-pick">
                    <Picker
                        label="Show the changes of"
                        value={turn ? String(turn.message) : WHOLE}
                        onChange={(value) => setChoice(choiceOf(value, sessionId))}
                        options={turnOptions(turns, words.terms.task)}
                    />
                </div>
            )}
            <div className="changes-head">
                {Array.isArray(changes) && <Totals changes={changes} />}
                {files.length > 0 && (
                    <>
                        <button
                            type="button"
                            className="changes-refresh"
                            onClick={() => setOpen(new Set(files.map((file) => file.path)))}
                        >
                            {words.expandAll}
                        </button>
                        <button
                            type="button"
                            className="changes-refresh"
                            onClick={() => setOpen(new Set())}
                        >
                            {words.collapseAll}
                        </button>
                    </>
                )}
                <button
                    type="button"
                    className="changes-refresh"
                    onClick={() => setManual((count) => count + 1)}
                >
                    Refresh
                </button>
            </div>
            <ReviewBar taskId={task.id} />
            {/* Scrolls sideways as one, its bar at the pane's foot: no diff has a bar of its own. */}
            <div className="changes-scroll changes-diffs">
                <div className="changes-wide">
                    {turn && typeof read === "object" && read !== null && (
                        <TurnNotes turn={turn} skipped={read.skipped} ended={read.ended} />
                    )}
                    {changes === null && <p className="changes-note">{words.readingChanges}</p>}
                    {typeof changes === "string" && (
                        <p className="changes-note changes-error">{changes}</p>
                    )}
                    {Array.isArray(changes) && changes.length === 0 && (
                        <p className="changes-note">
                            {turn ? "This turn changed no files." : words.noChanges(task.base_ref)}
                        </p>
                    )}
                    {Array.isArray(changes) &&
                        changes.map((change) => (
                            <FileRow
                                key={change.path}
                                change={change}
                                open={open.has(change.path)}
                                onToggle={() => toggle(change.path)}
                                onOpenFile={() => openFile(change.path)}
                                target={{ source, taskId: task.id, version }}
                            />
                        ))}
                </div>
            </div>
        </section>
    );
}

/** What is said of a turn before its files: who else was at work, and what is not known. */
function TurnNotes({
    turn,
    skipped,
    ended,
}: {
    turn: Turn;
    skipped: SkippedFile[];
    ended: boolean;
}) {
    return (
        <>
            {turnNotes(turn, skipped, ended).map((note) => (
                <p key={note} className="changes-note changes-turn-note">
                    {note}
                </p>
            ))}
        </>
    );
}

/** `open` with `path` added if it was missing, removed if it was there. */
function toggled(open: ReadonlySet<string>, path: string): ReadonlySet<string> {
    const next = new Set(open);
    if (!next.delete(path)) {
        next.add(path);
    }
    return next;
}

/** Whose changes are read: the whole task's, or one turn's of a session. */
type Source =
    | { kind: "task"; project: string; task: string }
    | { kind: "turn"; session: number; message: number };

/** The files changed, with what a turn left out and whether its end is known. */
interface Read {
    files: FileChange[];
    skipped: SkippedFile[];
    ended: boolean;
}

/**
 * The files `source` changed: `null` while first reading, a message if that failed. What was
 * read of another source is not shown in its place: under a turn's heading the whole task's
 * files would look like that turn's. A new version of the same source keeps what is shown
 * until it is read again.
 */
function useChanges(source: Source, version: number) {
    const [read, setRead] = useState<{ key: string; said: Read | string } | null>(null);
    const key = sourceKey(source);
    // biome-ignore lint/correctness/useExhaustiveDependencies: the key stands for the source; a new version means read again
    useEffect(() => {
        let current = true;
        readChanges(source)
            .then((said) => current && setRead({ key, said }))
            .catch((error: unknown) => current && setRead({ key, said: String(error) }));
        return () => {
            current = false;
        };
    }, [key, version]);
    return read?.key === key ? read.said : null;
}

function sourceKey(source: Source): string {
    return source.kind === "task"
        ? `task:${source.project}/${source.task}`
        : `turn:${source.session}/${source.message}`;
}

async function readChanges(source: Source): Promise<Read> {
    if (source.kind === "task") {
        const files = await api.taskChanges(source.project, source.task);
        return { files, skipped: [], ended: true };
    }
    return api.sessionTurnChanges(source.session, source.message);
}

/** The turns of the session on screen whose checkpoints are kept; none while reading. */
function useTurns(sessionId: number | null, version: number): Turn[] {
    const [turns, setTurns] = useState<Turn[]>([]);
    // biome-ignore lint/correctness/useExhaustiveDependencies: a new version means read again
    useEffect(() => {
        let current = true;
        if (sessionId === null) {
            setTurns([]);
            return;
        }
        api.sessionTurns(sessionId)
            .then((read) => current && setTurns(read))
            // Without its turns the tab still shows the whole task.
            .catch(() => current && setTurns([]));
        return () => {
            current = false;
        };
    }, [sessionId, version]);
    return turns;
}

function Totals({ changes }: { changes: FileChange[] }) {
    const sum = (pick: (change: FileChange) => number | null) =>
        changes.reduce((total, change) => total + (pick(change) ?? 0), 0);
    return (
        <p className="changes-totals">
            {changes.length} {changes.length === 1 ? "file" : "files"}
            <Counts added={sum((c) => c.added)} removed={sum((c) => c.removed)} />
        </p>
    );
}

function Counts({ added, removed }: { added: number | null; removed: number | null }) {
    if (added === null || removed === null) {
        return <span className="counts">binary</span>;
    }
    return (
        <span className="counts">
            {/* A count of none is muted: nothing came or went that way. */}
            <span className="count-added" data-none={added === 0 || undefined}>
                +{added}
            </span>
            <span className="count-removed" data-none={removed === 0 || undefined}>
                −{removed}
            </span>
        </span>
    );
}

interface Target {
    source: Source;
    taskId: number;
    version: number;
}

/** The comments made so far, with the way to send them to the session on screen. */
function ReviewBar({ taskId }: { taskId: number }) {
    const words = useWords();
    const comments = useStore((state) => state.reviews[taskId]);
    const clearReview = useStore((state) => state.clearReview);
    const sessionId = useStore((state) => state.selectedSessionId);
    const report = useStore((state) => state.report);
    if (!comments || comments.length === 0) {
        return null;
    }
    const send = () => {
        if (sessionId === null) {
            return;
        }
        sendOrQueue(sessionId, reviewMessage(comments))
            .then(() => clearReview(taskId))
            .catch(report);
    };
    return (
        <div className="review-bar">
            <span>
                {comments.length} {comments.length === 1 ? "comment" : "comments"}
            </span>
            <button type="button" className="changes-refresh" onClick={() => clearReview(taskId)}>
                Discard
            </button>
            <button type="button" className="button" title={words.sendToSessionHint} onClick={send}>
                {words.sendToSession}
            </button>
        </div>
    );
}

interface FileRowProps {
    change: FileChange;
    open: boolean;
    onToggle(): void;
    /** Opens the file in the user's editor; not offered for a deleted one. */
    onOpenFile(): void;
    target: Target;
}

const KIND_MARK = { added: "A", modified: "M", deleted: "D" } as const;

function FileRow({ change, open, onToggle, onOpenFile, target }: FileRowProps) {
    const { folder, name } = splitPath(change.path);
    // Kept while the row is folded, as the tab keeps which rows are open.
    const [chosen, setChosen] = useState<CompareMode | null>(null);
    return (
        <div className="change">
            {/* Two buttons side by side: one button cannot hold another. */}
            <div className="change-line" data-open={open}>
                <button
                    type="button"
                    className="change-row"
                    aria-expanded={open}
                    onClick={onToggle}
                >
                    <svg className="change-chevron" viewBox="0 0 10 10" aria-hidden="true">
                        <path d="M3.5 1.5 7 5 3.5 8.5" />
                    </svg>
                    <span className={`change-kind change-${change.kind}`} title={change.kind}>
                        {KIND_MARK[change.kind]}
                    </span>
                    <span className="change-path" title={change.path}>
                        {/* Kept left to right inside the right-to-left box that cuts the path's start. */}
                        <bdi>
                            <span className="change-folder">{folder}</span>
                            {name}
                        </bdi>
                    </span>
                    <Counts added={change.added} removed={change.removed} />
                </button>
                {openable(change) ? (
                    <button
                        type="button"
                        className="change-open"
                        aria-label={opensInEditor(change.path)}
                        title={opensInEditor(change.path)}
                        onClick={onOpenFile}
                    >
                        <svg viewBox="0 0 16 16" aria-hidden="true">
                            <EditorIcon />
                        </svg>
                    </button>
                ) : (
                    // Keeps the counts of every row in one column.
                    <span className="change-open-gap" />
                )}
            </div>
            {open && (
                <FileBody change={change} target={target} chosen={chosen} onChoose={setChosen} />
            )}
        </div>
    );
}

interface FileBodyProps {
    change: FileChange;
    target: Target;
    /** The way chosen to look at the file, kept by its row; `null` for the first offered. */
    chosen: CompareMode | null;
    onChoose(mode: CompareMode): void;
}

/**
 * An open file: its diff, or another way to look at it chosen above it (`modesFor`): a changed
 * image compared, a page or Markdown previewed. A PDF, or an image the window does not draw,
 * offers the system's viewer beside its diff: the version there is, the old one if deleted.
 */
function FileBody({ change, target, chosen, onChoose }: FileBodyProps) {
    const shown = shownAs(change.path);
    const modes = modesFor(shown, change.kind);
    const mode = modeShown(modes, chosen);
    const versions = versionsOf(target, change.path);
    return (
        <>
            {(modes.length > 1 || shown === "viewer") && (
                <div className="change-modes">
                    {modes.length > 1 && (
                        <Segmented
                            label={`How to show ${change.path}`}
                            value={mode}
                            onChange={(value) => {
                                const picked = modes.find((each) => each === value);
                                if (picked) {
                                    onChoose(picked);
                                }
                            }}
                            options={modes.map((each) => [each, MODE_NAMES[each]])}
                        />
                    )}
                    {shown === "viewer" && (
                        <button
                            type="button"
                            className="changes-refresh"
                            onClick={() => versions.open(sideThere(change.kind))}
                        >
                            Open in viewer
                        </button>
                    )}
                </div>
            )}
            <ModeBody
                mode={mode}
                shown={shown}
                change={change}
                target={target}
                versions={versions}
            />
        </>
    );
}

/** The file drawn the way chosen: the bodies themselves are `ImageCompare` and `FilePreview`. */
function ModeBody(props: {
    mode: CompareMode;
    shown: ShownAs;
    change: FileChange;
    target: Target;
    versions: Versions;
}) {
    const { mode, shown, change, target, versions } = props;
    if (mode === "diff") {
        return <Diff path={change.path} target={target} />;
    }
    if (mode === "preview") {
        const kind = shown === "html" ? "html" : "markdown";
        return <FilePreview path={change.path} kind={kind} versions={versions} />;
    }
    return <ImageCompare mode={mode} kind={change.kind} versions={versions} />;
}

/** A reference that stays the same, so a file without comments is not drawn again. */
const NO_COMMENTS: ReviewComment[] = [];

function readDiff(source: Source, path: string): Promise<FileDiff> {
    return source.kind === "task"
        ? api.taskDiff(source.project, source.task, path)
        : api.sessionTurnDiff(source.session, source.message, path);
}

/** One side of a changed file, as the whole task or one turn changed it. */
function readVersion(source: Source, path: string, side: VersionSide): Promise<FileVersion> {
    return source.kind === "task"
        ? api.taskChangeVersion(source.project, source.task, path, side)
        : api.sessionTurnVersion(source.session, source.message, path, side);
}

/** Opens one side of a changed file in the system's viewer. */
function openVersion(source: Source, path: string, side: VersionSide): Promise<void> {
    return source.kind === "task"
        ? api.taskChangeOpen(source.project, source.task, path, side)
        : api.sessionTurnOpen(source.session, source.message, path, side);
}

/** How the versions of `path` are read and opened, from where the tab reads its changes. */
function versionsOf(target: Target, path: string): Versions {
    const { source, version } = target;
    return {
        key: `${sourceKey(source)}:${path}`,
        version,
        read: (side) => readVersion(source, path, side),
        open: (side) => {
            openVersion(source, path, side).catch(useStore.getState().report);
        },
    };
}

function Diff({ path, target }: { path: string; target: Target }) {
    const { source, taskId, version } = target;
    const key = sourceKey(source);
    const all = useStore((state) => state.reviews[taskId]);
    const comments = useMemo(
        () => all?.filter((comment) => comment.path === path) ?? NO_COMMENTS,
        [all, path],
    );
    const comment = useStore((state) => state.comment);
    const [diff, setDiff] = useState<FileDiff | string | null>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: the key stands for the source; a new version means read again
    useEffect(() => {
        let current = true;
        readDiff(source, path)
            .then((read) => current && setDiff(read))
            .catch((error: unknown) => current && setDiff(String(error)));
        return () => {
            current = false;
        };
    }, [key, path, version]);

    if (diff === null) {
        return <p className="changes-note">Reading the diff…</p>;
    }
    if (typeof diff === "string") {
        return <p className="changes-note changes-error">{diff}</p>;
    }
    return (
        <>
            <DiffLines
                text={diff.text}
                path={path}
                comments={comments.length > 0 ? comments : NO_COMMENTS}
                onComment={(made) => comment(taskId, made)}
            />
            {diff.truncated && (
                <p className="changes-note">The diff is longer; the rest is not shown.</p>
            )}
        </>
    );
}
