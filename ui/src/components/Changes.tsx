import { useEffect, useMemo, useState } from "react";
import { api } from "../api";
import type {
    FileChange,
    FileDiff,
    FileVersion,
    LineAuthors,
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
import type { ReviewComment } from "../review";
import { useStore } from "../store";
import {
    messageOf,
    shownTurn,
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
import { ReviewBar } from "./ReviewBar";
import { Segmented } from "./Segmented";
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
 * screen changed: the worktree before its message went, against when it ended. Read-only.
 */
export function Changes({ project, task, turns: offered = true }: Props) {
    const words = useWords();
    // Goes up when one of the task's agents finishes a tool call, which is when files change: a
    // member's files change by its group task's agents too.
    const edits = useStore(
        (state) =>
            (state.edits[task.id] ?? 0) +
            (task.group_task === null ? 0 : (state.edits[task.group_task] ?? 0)),
    );
    const sessionId = useStore((state) => state.selectedSessionId);
    const [manual, setManual] = useState(0);
    const version = edits + manual;
    const turns = useTurns(offered ? sessionId : null, version);
    const turn = useTurnShown(sessionId, turns);
    return (
        <section className="changes" aria-label={words.changes}>
            {sessionId !== null && turns.length > 0 && (
                <TurnPicker sessionId={sessionId} turns={turns} turn={turn} />
            )}
            <ChangesShown
                project={project}
                task={task}
                turn={turn && sessionId !== null ? { session: sessionId, turn } : null}
                version={version}
                onRefresh={() => setManual((count) => count + 1)}
            />
        </section>
    );
}

/** The turn of a session whose changes are shown in place of the whole task's. */
export interface TurnShown {
    session: number;
    turn: Turn;
}

interface ShownProps {
    /** The task whose changes, or whose session's turn's, are shown. */
    project: Project;
    task: Task;
    /** The turn shown; `null` for the whole task's changes. */
    turn: TurnShown | null;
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
 * of them, the review's comments, what is said of the turn, and the files, each opening into its
 * diff. A group session's turn lists its files under a heading per repository.
 */
export function ChangesShown({ project, task, turn, version, onRefresh, members }: ShownProps) {
    const source: Source = turn
        ? { kind: "turn", session: turn.session, message: turn.turn.message }
        : { kind: "task", project: project.name, task: task.name };
    const read = useChanges(source, version);
    const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
    const changes = typeof read === "object" && read !== null ? read.files : read;
    const report = useStore((state) => state.report);
    const words = useWords();
    const linesBy = useStore((state) => state.settings?.line_authors ?? false);
    const sessionId = useStore((state) => state.selectedSessionId);
    const rows: Rows = {
        open,
        toggle: (path) => setOpen((current) => toggled(current, path)),
        openFile: (path) => void api.taskOpenFile(project.name, task.name, path).catch(report),
        target: {
            source,
            taskId: task.id,
            version,
            authors: linesBy && source.kind === "task",
            onGoToTurn: useGoToTurn(sessionId),
        },
    };
    return (
        <>
            <Head
                changes={changes}
                onOpen={(paths) => setOpen(new Set(paths))}
                onRefresh={onRefresh}
                whole={source.kind === "task"}
            />
            <ReviewBar taskId={task.id} />
            {/* Scrolls sideways as one, its bar at the pane's foot: no diff has a bar of its own. */}
            <div className="changes-scroll changes-diffs">
                <div className="changes-wide">
                    {turn && typeof read === "object" && read !== null && (
                        <TurnNotes turn={turn.turn} skipped={read.skipped} ended={read.ended} />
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
                    {Array.isArray(changes) && (
                        <FileList
                            changes={changes}
                            members={turn ? members : undefined}
                            rows={rows}
                        />
                    )}
                </div>
            </div>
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

/** The choice between the whole task's changes and one turn's of the session on screen. */
export function TurnPicker(props: { sessionId: number; turns: Turn[]; turn: Turn | null }) {
    const { sessionId, turns, turn } = props;
    const words = useWords();
    const showTurn = useStore((state) => state.showTurn);
    return (
        <div className="changes-pick">
            <Picker
                label="Show the changes of"
                value={turn ? String(turn.message) : WHOLE}
                onChange={(value) => showTurn(sessionId, messageOf(value))}
                options={turnOptions(turns, words.terms.task)}
            />
        </div>
    );
}

/** The turn shown of session `sessionId`, as the store keeps it, while it is one of `turns`. */
export function useTurnShown(sessionId: number | null, turns: Turn[]): Turn | null {
    const message = useStore((state) =>
        sessionId === null ? undefined : state.turnShown[sessionId],
    );
    return shownTurn(message, turns);
}

/**
 * Shows one turn's changes, of the session on screen or of another, which is opened first: the
 * store keeps the turn for its session, which shows it once its turns are read, wherever the
 * panel then is (a group task's session's, from a member's line).
 */
function useGoToTurn(sessionId: number | null): (turn: TurnChoice) => void {
    const openSession = useStore((state) => state.open);
    const showTurn = useStore((state) => state.showTurn);
    const report = useStore((state) => state.report);
    return (turn) => {
        showTurn(turn.session, turn.message);
        if (turn.session !== sessionId) {
            openSession(api, turn.session).catch(report);
        }
    };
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

/** The totals of the changes shown, and what can be done to all of them at once. */
function Head({ changes, onOpen, onRefresh, whole }: HeadProps) {
    const words = useWords();
    const files = Array.isArray(changes) ? changes : [];
    return (
        <div className="changes-head">
            {Array.isArray(changes) && <Totals changes={changes} />}
            {files.length > 0 && (
                <>
                    <button
                        type="button"
                        className="changes-refresh"
                        onClick={() => onOpen(files.map((file) => file.path))}
                    >
                        {words.expandAll}
                    </button>
                    <button type="button" className="changes-refresh" onClick={() => onOpen([])}>
                        {words.collapseAll}
                    </button>
                </>
            )}
            <button type="button" className="changes-refresh" onClick={onRefresh}>
                Refresh
            </button>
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
    const on = useStore((state) => state.settings?.line_authors ?? false);
    const changeSettings = useStore((state) => state.changeSettings);
    return (
        <span className="changes-who" data-hidden={!shown || undefined} inert={!shown}>
            <span aria-hidden="true">{words.whoWroteIt}</span>
            <Switch
                label={words.whoWroteIt}
                checked={on}
                onChange={(line_authors) => void changeSettings(api, { line_authors })}
            />
        </span>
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
export function useTurns(sessionId: number | null, version: number): Turn[] {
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

const KIND_MARK = { added: "A", modified: "M", deleted: "D" } as const;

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

/** Who wrote a diff's added lines, as read: what the core said, or why it could not say. */
type AuthorsRead = LineAuthors | { failed: string };

/** A file's diff and who wrote its added lines, as last read together for one source. */
interface Shown {
    /** The source and the path they were read for. */
    of: string;
    diff: FileDiff | string;
    /** Left out until read, and while not asked for. */
    authors?: AuthorsRead;
}

/**
 * `path`'s diff as `source` changed it, and who wrote its added lines when `wanted`: `null`
 * while first reading, a message in place of either that failed. The diff first read is shown
 * at once, its gutter held while who wrote it is read. Read again for a new version, the two are
 * taken together, so marks never stand beside the lines of another version.
 */
function useDiff(source: Source, path: string, version: number, wanted: boolean): Shown | null {
    const [shown, setShown] = useState<Shown | null>(null);
    const key = sourceKey(source);
    // biome-ignore lint/correctness/useExhaustiveDependencies: the key stands for the source; a new version means read again
    useEffect(() => {
        let current = true;
        const of = `${key}:${path}`;
        const diff = readDiff(source, path).catch((error: unknown) => String(error));
        const authors =
            wanted && source.kind === "task"
                ? readAuthors(source.project, source.task, path)
                : Promise.resolve(undefined);
        diff.then(
            (read) => current && setShown((was) => (was?.of === of ? was : { of, diff: read })),
        );
        Promise.all([diff, authors]).then(
            ([read, by]) =>
                current &&
                setShown(by === undefined ? { of, diff: read } : { of, diff: read, authors: by }),
        );
        return () => {
            current = false;
        };
    }, [key, path, version, wanted]);
    return shown;
}

function readAuthors(project: string, task: string, path: string): Promise<AuthorsRead> {
    return api
        .taskLineAuthors(project, task, path)
        .catch((error: unknown) => ({ failed: String(error) }));
}

/** No marks: who wrote the lines could not be read. The gutter still holds its room. */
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

function Diff({ path, target }: { path: string; target: Target }) {
    const { source, taskId, version, authors: wanted, onGoToTurn } = target;
    const all = useStore((state) => state.reviews[taskId]);
    const comments = useMemo(
        () => all?.filter((comment) => comment.path === path) ?? NO_COMMENTS,
        [all, path],
    );
    const comment = useStore((state) => state.comment);
    const shown = useDiff(source, path, version, wanted);
    const read = wanted ? (shown?.authors ?? "reading") : undefined;
    const marks = useMarks(read);
    const words = useWords();

    if (shown === null) {
        return <p className="changes-note">Reading the diff…</p>;
    }
    const { diff } = shown;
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
                authors={marks}
                onGoToTurn={onGoToTurn}
            />
            {diff.truncated && (
                <p className="changes-note">The diff is longer; the rest is not shown.</p>
            )}
            {typeof read === "object" && "failed" in read && (
                <p className="changes-note changes-error">
                    {words.lineAuthors.failed(read.failed)}
                </p>
            )}
        </>
    );
}
