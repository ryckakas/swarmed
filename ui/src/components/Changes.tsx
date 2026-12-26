import { useCallback, useMemo, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { api } from "../api";
import type {
    FileChange,
    FileVersion,
    Project,
    SkippedFile,
    Task,
    Turn,
    VersionSide,
} from "../api/types";
import { splitPath } from "../diff";
import { openable, opensInEditor } from "../files";
import { filesByRepository, type MemberTask } from "../groups";
import { type AuthorMarks, authorMarks } from "../lineAuthors";
import { commentsOn, type ReviewComment } from "../review";
import { skeletonWidth } from "../skeleton";
import { useStore } from "../store";
import { messageOf, type TurnChoice, turnNotes, turnOptions, WHOLE } from "../turnChanges";
import {
    type AuthorsRead,
    type ChangesRead,
    type DiffRead,
    type Shown,
    type Source,
    sourceKey,
    sourceOf,
    useChanges,
    useDiff,
    useFilesVersion,
    useTurnShown,
    useTurns,
} from "../useChanges";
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
import { DiffLines, ReadingLines } from "./DiffRows";
import { FilePreview } from "./FilePreview";
import { EditorIcon } from "./IconButton";
import { ImageCompare } from "./ImageCompare";
import { NeedsHost } from "./NeedsHost";
import { macOnly, onMacOnly } from "./OnTheMac";
import { Picker } from "./Picker";
import { ReviewBar } from "./ReviewBar";
import { Segmented } from "./Segmented";
import { Skeleton } from "./Skeleton";
import { Switch } from "./Switch";

interface Props {
    project: Project;
    task: Task;
    /**
     * Whether the turns of the session on screen are offered. Not for a member's changes in a
     * group task's panel, whose own picker offers its session's turns above them.
     */
    turns?: boolean;
}

/**
 * The files a task has changed, each opening into its diff, or those one turn of the session on
 * screen changed: the worktree before its message went, against when it ended. Read-only. In a
 * window elsewhere the changes are read and commented on as on the Mac; what else can be done with
 * a file there is greyed out (`macOnly`), and a picture is shown as its diff.
 */
export function Changes({ project, task, turns: offered = true }: Props) {
    const words = useWords();
    const selected = useStore((state) => state.selectedSessionId);
    const sessionId = offered ? selected : null;
    const { version, readAgain } = useFilesVersion(task);
    const turns = useTurns(sessionId, version);
    const shown = useTurnShown(sessionId, turns);
    return (
        <section className="changes" aria-label={words.changes}>
            <TurnPicker sessionId={sessionId} turns={turns} shown={shown} />
            <ChangesShown
                project={project}
                task={task}
                shown={shown}
                version={version}
                onRefresh={readAgain}
            />
        </section>
    );
}

interface ShownProps {
    /** The task whose changes, or whose session's turn's, are shown. */
    project: Project;
    task: Task;
    shown: Shown;
    /** Goes up whenever the files may have changed, which reads them again. */
    version: number;
    onRefresh(): void;
    /**
     * A group task's members, by whose repositories a turn of its session lists its files, each
     * path in the group task's folder (`filesByRepository`); none for any other task.
     */
    members?: MemberTask[];
}

/**
 * The changes of a task or of one turn of its session: their totals and what can be done to all
 * of them, what is said of the turn, the files, each opening into its diff, and at the foot the
 * review's comments. A group session's turn lists its files under a heading per repository.
 */
export function ChangesShown({ project, task, shown, version, onRefresh, members }: ShownProps) {
    const source = sourceOf(project.name, task.name, shown);
    const read = useChanges(source, version);
    const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
    const report = useStore((state) => state.report);
    const linesBy = useLinesBy();
    const onGoToTurn = useGoToTurn();
    const rows: Rows | null = source && {
        open,
        toggle: (path) => setOpen((current) => toggled(current, path)),
        openFile: (path) => void api.taskOpenFile(project.name, task.name, path).catch(report),
        target: {
            source,
            taskId: task.id,
            version,
            authors: linesBy && source.kind === "task",
            onGoToTurn,
        },
    };
    return (
        <>
            <Head
                changes={read !== null && typeof read === "object" ? read.files : read}
                onOpen={(paths) => setOpen(new Set(paths))}
                onRefresh={onRefresh}
                whole={shown === null}
            />
            {/* Scrolls sideways as one, its bar at the pane's foot: no diff has a bar of its own. */}
            <div className="changes-scroll changes-diffs">
                <div className="changes-wide">
                    {rows === null || read === null ? (
                        <ReadingRows />
                    ) : (
                        <ChangesBody
                            read={read}
                            turn={shown === null || shown === "reading" ? null : shown.turn}
                            base={task.base_ref}
                            members={members}
                            rows={rows}
                        />
                    )}
                </div>
            </div>
            <ReviewBar taskId={task.id} />
        </>
    );
}

/** How many rows of skeleton hold the list's room while it is first read. */
const READING_ROWS = 5;

/** Rows as tall as a changed file's, in the list's place while it is first read. */
function ReadingRows() {
    const words = useWords();
    return (
        <div className="changes-reading" aria-busy={true}>
            <p className="unseen">{words.readingChanges}</p>
            {Array.from({ length: READING_ROWS }, (_, at) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: the rows are alike and never move.
                <div key={at} className="change-line" aria-hidden="true">
                    <span className="change-row">
                        <span className="change-path">
                            <Skeleton width={skeletonWidth(at, 36, 14)} />
                        </span>
                        <span className="counts">
                            <Skeleton width="7ch" />
                        </span>
                    </span>
                    <span className="change-open-gap" />
                </div>
            ))}
        </div>
    );
}

/** What was read of the changes: why they could not be, or the files, after what is said of a turn. */
function ChangesBody(props: {
    read: ChangesRead | string;
    /** The turn they are of; `null` for the whole task's. */
    turn: Turn | null;
    /** What the task's branch left, which its changes are counted from. */
    base: string;
    members: MemberTask[] | undefined;
    rows: Rows;
}) {
    const { read, turn, base, members, rows } = props;
    const words = useWords();
    if (typeof read === "string") {
        return <p className="changes-note changes-error">{read}</p>;
    }
    const { files, skipped, ended } = read;
    return (
        <>
            {turn && <TurnNotes turn={turn} skipped={skipped} ended={ended} />}
            {files.length === 0 && (
                <p className="changes-note">
                    {turn ? "This turn changed no files." : words.noChanges(base)}
                </p>
            )}
            <FileList changes={files} members={turn ? members : undefined} rows={rows} />
        </>
    );
}

/** What each file's row needs: which are open, and what opening one does. */
interface Rows {
    open: ReadonlySet<string>;
    toggle(path: string): void;
    openFile(path: string): void;
    target: Target;
}

/**
 * The files changed, a row each: one list, or with `members` a list under each repository's
 * name, each path without its folder; those under no member's folder last, as they are.
 */
function FileList(props: { changes: FileChange[]; members: MemberTask[] | undefined; rows: Rows }) {
    const { changes, members, rows } = props;
    const words = useWords();
    const row = (change: FileChange, shown?: string) => (
        <FileRow
            key={change.path}
            change={change}
            shown={shown}
            open={rows.open.has(change.path)}
            onToggle={() => rows.toggle(change.path)}
            onOpenFile={() => rows.openFile(change.path)}
            target={rows.target}
        />
    );
    if (!members) {
        return <>{changes.map((change) => row(change))}</>;
    }
    return (
        <>
            {filesByRepository(changes, members).map(({ repository, files }) => (
                <section key={repository ?? ""} className="changes-repository">
                    <h4 className="changes-repository-name">
                        {repository ?? `Outside every ${words.terms.repository}`}
                    </h4>
                    {files.map(({ file, shown }) => row(file, shown))}
                </section>
            ))}
        </>
    );
}

/**
 * The choice between the whole task's changes and one turn's of session `sessionId`: nothing
 * without a session or for one with no turn kept, and a skeleton while its turns are first read.
 */
export function TurnPicker(props: {
    sessionId: number | null;
    /** The session's turns; `null` while they are first read. */
    turns: Turn[] | null;
    shown: Shown;
}) {
    const { sessionId, turns, shown } = props;
    const words = useWords();
    const showTurn = useStore((state) => state.showTurn);
    if (sessionId === null || turns?.length === 0) {
        return null;
    }
    if (turns === null) {
        return (
            <div className="changes-pick" aria-busy={true}>
                <p className="unseen">Reading the turns…</p>
                <Skeleton className="changes-pick-skeleton" />
            </div>
        );
    }
    const chosen = shown === null || shown === "reading" ? WHOLE : String(shown.turn.message);
    return (
        <div className="changes-pick">
            <Picker
                label="Show the changes of"
                value={chosen}
                onChange={(value) => showTurn(sessionId, messageOf(value))}
                options={turnOptions(turns, words.terms.task)}
            />
        </div>
    );
}

/**
 * Shows one turn's changes, of the session on screen or of another, which is opened first: the
 * store keeps the turn for its session, which shows it once its turns are read, wherever the
 * panel then is (a group task's session's, from a member's line).
 */
function useGoToTurn(): (turn: TurnChoice) => void {
    const sessionId = useStore((state) => state.selectedSessionId);
    return useCallback(
        (turn) => {
            const { showTurn, open, report } = useStore.getState();
            showTurn(turn.session, turn.message);
            if (turn.session !== sessionId) {
                open(api, turn.session).catch(report);
            }
        },
        [sessionId],
    );
}

/**
 * Whether the whole task's diffs say who wrote each line they add, as the settings have it: never
 * in a window elsewhere, which is not told who did, whatever the Mac's own window shows.
 */
function useLinesBy(): boolean {
    const on = useStore((state) => state.settings?.line_authors ?? false);
    return on && !onMacOnly("task_line_authors");
}

interface HeadProps {
    /** The files changed, `null` while read, or why they could not be. */
    changes: FileChange[] | string | null;
    /** Opens the diffs of these files, and folds every other. */
    onOpen(paths: string[]): void;
    onRefresh(): void;
    /** Whether the whole task's changes are shown, whose diffs can say who wrote each line. */
    whole: boolean;
}

/**
 * The totals of the changes shown, and what can be done to all of them at once: as tall and as
 * wide while they are first read as with files to unfold.
 */
function Head({ changes, onOpen, onRefresh, whole }: HeadProps) {
    const words = useWords();
    const files = Array.isArray(changes) ? changes : [];
    const reading = changes === null;
    return (
        <div className="changes-head">
            {reading && (
                <p className="changes-totals" aria-hidden="true">
                    <Skeleton width="11ch" />
                </p>
            )}
            {Array.isArray(changes) && <Totals changes={changes} />}
            {(reading || files.length > 0) && (
                <>
                    <button
                        type="button"
                        className="changes-refresh"
                        disabled={reading}
                        onClick={() => onOpen(files.map((file) => file.path))}
                    >
                        {words.expandAll}
                    </button>
                    <button
                        type="button"
                        className="changes-refresh"
                        disabled={reading}
                        onClick={() => onOpen([])}
                    >
                        {words.collapseAll}
                    </button>
                </>
            )}
            <NeedsHost>
                <button type="button" className="changes-refresh" onClick={onRefresh}>
                    Refresh
                </button>
            </NeedsHost>
            <WhoWroteIt shown={whole} />
        </div>
    );
}

/**
 * The switch that marks who wrote each line the whole task's diff adds, kept in the settings
 * (`line_authors`) so it stays as the user left it. One turn's own diff needs no marks: there it
 * is not `shown`, but keeps its room, so the head is as tall for a turn as for the whole task.
 */
function WhoWroteIt({ shown }: { shown: boolean }) {
    const words = useWords();
    const on = useLinesBy();
    const changeSettings = useStore((state) => state.changeSettings);
    return (
        <span className="changes-who" data-hidden={!shown || undefined} inert={!shown}>
            <span aria-hidden="true">{words.whoWroteIt}</span>
            <Switch
                label={words.whoWroteIt}
                checked={on}
                onChange={(line_authors) => void changeSettings(api, { line_authors })}
                {...macOnly("task_line_authors")}
            />
        </span>
    );
}

/** What is said of a turn before its files: who else was at work, and what is not known. */
export function TurnNotes({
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

export function Counts({ added, removed }: { added: number | null; removed: number | null }) {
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
    /** Whether the diffs say who wrote each line they add: the whole task's, with the switch on. */
    authors: boolean;
    /** Shows one turn's changes, of the session on screen or another, which it opens. */
    onGoToTurn(turn: TurnChoice): void;
}

interface FileRowProps {
    change: FileChange;
    /** Its path as shown, if not as read: a group session's turn's, without its folder. */
    shown?: string | undefined;
    open: boolean;
    onToggle(): void;
    /** Opens the file in the user's editor; not offered for a deleted one. */
    onOpenFile(): void;
    target: Target;
}

/** The letter that says what happened to a file. */
export const KIND_MARK = { added: "A", modified: "M", deleted: "D" } as const;

function FileRow({ change, shown, open, onToggle, onOpenFile, target }: FileRowProps) {
    const { folder, name } = splitPath(shown ?? change.path);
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
                        {...macOnly("task_open_file")}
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
 * offers the system's viewer beside its diff: the version there is, the old one if deleted. A
 * window elsewhere is sent no version of a file: there it is its diff, and the rest greyed out.
 */
function FileBody({ change, target, chosen, onChoose }: FileBodyProps) {
    const shown = shownAs(change.path);
    const modes = modesFor(shown, change.kind);
    const commands = VERSION_COMMANDS[target.source.kind];
    const mode = modeShown(modes, onMacOnly(commands.read) ? "diff" : chosen);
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
                            inert={(each) => (each === "diff" ? {} : macOnly(commands.read))}
                        />
                    )}
                    {shown === "viewer" && (
                        <button
                            type="button"
                            className="changes-refresh"
                            onClick={() => versions.open(sideThere(change.kind))}
                            {...macOnly(commands.open)}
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
        return <Diff change={change} target={target} />;
    }
    if (mode === "preview") {
        const kind = shown === "html" ? "html" : "markdown";
        return <FilePreview path={change.path} kind={kind} versions={versions} />;
    }
    return <ImageCompare mode={mode} kind={change.kind} versions={versions} />;
}

/** What reads one side of a changed file, and opens it in the system's viewer, of either source. */
const VERSION_COMMANDS = {
    task: { read: "task_change_version", open: "task_change_open" },
    turn: { read: "session_turn_version", open: "session_turn_open" },
} as const;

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

/** Who wrote the lines of the diff `read`: nothing while not `asked` for, `"reading"` till known. */
function authorsIn(read: DiffRead | string | null, asked: boolean) {
    if (!asked) {
        return undefined;
    }
    return (read !== null && typeof read === "object" && read.authors) || "reading";
}

/** No marks: who wrote the lines could not be read, or is not yet. The gutter holds its room. */
const NO_MARKS: AuthorMarks = new Map();

/** What the gutter of a diff shows: nothing asked, still reading, or the marks of what was read. */
function useMarks(read: AuthorsRead | "reading" | undefined): AuthorMarks | "reading" | undefined {
    const words = useWords();
    const sessionId = useStore((state) => state.selectedSessionId);
    return useMemo(() => {
        if (read === undefined || read === "reading") {
            return read;
        }
        if ("failed" in read) {
            return NO_MARKS;
        }
        return authorMarks(read, sessionId, words.lineAuthors);
    }, [read, sessionId, words]);
}

/**
 * How many lines at least the diff of `change` has, to hold its room while it is read: those it
 * counts and the heading of the first part, and one for a file that is not text.
 */
function linesOf(change: FileChange): number {
    return (change.added ?? 0) + (change.removed ?? 0) + 1;
}

/**
 * One file's diff, its comments under their lines. It stays as it is while one is written, whose box
 * says so once the files may have changed since. Marks not read by then come after it: the gutter
 * is empty meanwhile, as nothing is being read.
 */
function Diff({ change, target }: { change: FileChange; target: Target }) {
    const { path } = change;
    const { source, taskId, version, authors, onGoToTurn } = target;
    // The very same while those of this file are: what is typed on another draws it not again.
    const comments = useStore(useShallow((state) => commentsOn(state.reviews[taskId], path)));
    const comment = useStore((state) => state.comment);
    const onComment = useCallback(
        (made: ReviewComment) => comment(taskId, made),
        [comment, taskId],
    );
    const [writing, setWriting] = useState<string | null>(null);
    const held = writing !== null;
    const read = useDiff(source, path, { version, authors, held });
    const by = authorsIn(read, authors);
    const marks = useMarks(by);
    const words = useWords();

    if (read === null) {
        return <ReadingLines said="Reading the diff…" className="diff" lines={linesOf(change)} />;
    }
    if (typeof read === "string") {
        return <p className="changes-note changes-error">{read}</p>;
    }
    return (
        <>
            <DiffLines
                text={read.diff.text}
                path={path}
                comments={comments}
                onComment={onComment}
                writing={writing}
                onWriting={setWriting}
                newer={read.version !== version}
                ignored={read.diff.ignored}
                authors={held && marks === "reading" ? NO_MARKS : marks}
                onGoToTurn={onGoToTurn}
            />
            {read.diff.truncated && (
                <p className="changes-note">The diff is longer; the rest is not shown.</p>
            )}
            {typeof by === "object" && "failed" in by && (
                <p className="changes-note changes-error">{words.lineAuthors.failed(by.failed)}</p>
            )}
        </>
    );
}
