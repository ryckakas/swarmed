import {
    type CSSProperties,
    type Dispatch,
    memo,
    type ReactNode,
    type SetStateAction,
    useCallback,
    useMemo,
    useState,
} from "react";
import { api } from "../api";
import type { FileVersion, Project, Task, TaskFile } from "../api/types";
import {
    type CodeLine,
    type CodePart,
    codeLines,
    commentsByLine,
    languageOf,
    lineComment,
} from "../codeLines";
import { splitPath } from "../diff";
import { opensInEditor } from "../files";
import type { ReviewComment } from "../review";
import { useStore } from "../store";
import { useKeptRead } from "../useKeptRead";
import { versionSaid } from "../versions";
import { CommentBox, IgnoredNote, ReadingLines } from "./DiffRows";
import { BackIcon, EditorIcon, IconButton } from "./IconButton";
import { ReviewBar } from "./ReviewBar";

interface Props {
    project: Project;
    task: Task;
    /** The file shown, from the top of the worktree. */
    path: string;
    /** Goes back to the list of files. */
    onBack(): void;
    /** Opens the file in the user's editor. */
    onOpenFile(): void;
}

/**
 * One file of a task's worktree, read in the panel. Read-only: its lines numbered and coloured,
 * each number the way to comment on its line, as in a diff; the comments join the diff's and go
 * to the agent in the same one message (`ReviewBar`). A line of a file git ignores is commented
 * on without its text going along. An image is drawn, and anything else said in words, a file
 * gone from the worktree too. Read again when one of the task's agents changes files and on
 * Refresh, what is shown staying until the new read comes; not while a comment is written on one of
 * its lines, which would move away from under it, and whose box says so (`CommentBox`).
 */
export function FileView({ project, task, path, onBack, onOpenFile }: Props) {
    // Goes up when one of the task's agents finishes a tool call, which is when files change.
    const edits = useStore((state) => state.edits[task.id] ?? 0);
    const [manual, setManual] = useState(0);
    // The line whose comment is being written, by its number.
    const [writing, setWriting] = useState<number | null>(null);
    const version = edits + manual;
    const read = useKeptRead(
        `${project.name}/${task.name}:${path}`,
        version,
        async () => ({ at: version, file: await api.taskFile(project.name, task.name, path) }),
        writing !== null,
    );
    const { folder, name } = splitPath(path);
    // A file gone from the worktree has nothing to open; its button keeps its room.
    const kept = typeof read === "string" ? null : read;
    const gone = kept?.file.version.kind === "absent";
    return (
        <section className="changes" aria-label={path}>
            <div className="changes-head file-view-head">
                <IconButton label="Back to the files" onClick={onBack}>
                    <BackIcon />
                </IconButton>
                <span className="change-path file-view-path" title={path}>
                    {/* Kept left to right inside the right-to-left box that cuts the path's start. */}
                    <bdi>
                        <span className="change-folder">{folder}</span>
                        {name}
                    </bdi>
                </span>
                <IconButton label={opensInEditor(path)} onClick={onOpenFile} disabled={gone}>
                    <EditorIcon />
                </IconButton>
                <button
                    type="button"
                    className="changes-refresh"
                    onClick={() => setManual((count) => count + 1)}
                >
                    Refresh
                </button>
            </div>
            {/* Scrolls sideways as one, its bar at the pane's foot, as the changes do. */}
            <div className="changes-scroll changes-diffs">
                <div className="changes-wide">
                    <FileBody
                        read={typeof read === "string" ? read : (kept?.file ?? null)}
                        path={path}
                        taskId={task.id}
                        newer={kept !== null && kept.at !== version}
                        writing={writing}
                        onWriting={setWriting}
                    />
                </div>
            </div>
            <ReviewBar taskId={task.id} />
        </section>
    );
}

/** Where a comment on the file goes, and the line it is written on now. */
interface Commenting {
    path: string;
    taskId: number;
    /** Whether the file may have changed since what is shown was read. */
    newer: boolean;
    /** The number of the line whose comment is being written; `null` for none. */
    writing: number | null;
    onWriting: Dispatch<SetStateAction<number | null>>;
}

/** What was read of the file: a skeleton while first read, why it could not be, or the file. */
function FileBody(props: Commenting & { read: TaskFile | string | null }) {
    const { read, ...commenting } = props;
    if (read === null) {
        return <ReadingLines said="Reading the file…" className="diff file-code" />;
    }
    if (typeof read === "string") {
        return <p className="changes-note changes-error">{read}</p>;
    }
    const { version, ignored } = read;
    if (version.kind === "text") {
        return (
            <TextFile
                {...commenting}
                text={version.text}
                truncated={version.truncated}
                ignored={ignored}
            />
        );
    }
    if (version.kind === "image") {
        return (
            <div className="file-image">
                <img src={version.address} alt={commenting.path} />
                <p className="changes-note">{versionSaid(version, null)}</p>
            </div>
        );
    }
    return <p className="changes-note">{notShown(version)}</p>;
}

/** What is said of a file the window does not draw. */
function notShown(version: Exclude<FileVersion, { kind: "text" | "image" }>): string {
    return version.kind === "absent"
        ? "The file is no longer in the worktree."
        : `Not shown here: ${versionSaid(version, null)}.`;
}

/** A reference that stays the same, so no line is drawn again for want of comments. */
const NO_COMMENTS: ReviewComment[] = [];

interface TextProps extends Commenting {
    text: string;
    /** Whether the core read only the start of it, as it reads a long diff. */
    truncated: boolean;
    /** Whether git ignores the file: a comment on it goes without its line's text. */
    ignored: boolean;
}

/**
 * A text file's lines, numbered and coloured, each comment under its line. Only the line whose
 * comment is written, or whose comment changed, is drawn again: a long file stays quick.
 */
function TextFile(props: TextProps) {
    const { path, text, truncated, ignored, taskId, newer, writing, onWriting } = props;
    const lines = useMemo(() => codeLines(text, languageOf(path)), [text, path]);
    const all = useStore((state) => state.reviews[taskId]) ?? NO_COMMENTS;
    const placed = useMemo(() => commentsByLine(all, path, lines), [all, path, lines]);
    const comment = useStore((state) => state.comment);
    const onWrite = useCallback(
        (number: number) => onWriting((was) => (was === number ? null : number)),
        [onWriting],
    );
    const onDone = useCallback(() => onWriting(null), [onWriting]);
    const onSay = useCallback(
        (number: number, said: string) =>
            comment(taskId, lineComment(path, number, lines, said, ignored)),
        [lines, path, ignored, taskId, comment],
    );
    if (lines.length === 0) {
        return <p className="changes-note">The file is empty.</p>;
    }
    // The numbers' column is as wide as the last number, so every line's code starts together,
    // and never narrower than a diff's.
    const digits = { "--digits": Math.max(3, String(lines.length).length) } as CSSProperties;
    return (
        <>
            {ignored && <IgnoredNote />}
            <div className="diff file-code" style={digits}>
                <div className="diff-lines">
                    {lines.map((line, at) => (
                        <CodeRow
                            // biome-ignore lint/suspicious/noArrayIndexKey: a line is its place in the file
                            key={at}
                            number={at + 1}
                            line={line}
                            comment={placed.get(at + 1)}
                            writing={writing === at + 1}
                            newer={writing === at + 1 ? newer : undefined}
                            onWrite={onWrite}
                            onSay={onSay}
                            onDone={onDone}
                        />
                    ))}
                </div>
            </div>
            {truncated && (
                <p className="changes-note">The file is longer; the rest is not shown.</p>
            )}
        </>
    );
}

interface RowProps {
    number: number;
    line: CodeLine;
    comment: ReviewComment | undefined;
    writing: boolean;
    /** As `CommentBox` takes it, on the line written on alone: no other is drawn again for it. */
    newer: boolean | undefined;
    onWrite(number: number): void;
    onSay(number: number, said: string): void;
    onDone(): void;
}

/** One line of a file: its number, which comments on it, its code, and its comment under it. */
const CodeRow = memo(function CodeRow(props: RowProps) {
    const { number, line, comment, writing, newer, onWrite, onSay, onDone } = props;
    return (
        <>
            <div className="diff-line" data-commented={comment !== undefined}>
                <button
                    type="button"
                    className="diff-number"
                    title="Comment on this line"
                    aria-label={`Comment on line ${number}`}
                    onClick={() => onWrite(number)}
                >
                    {number}
                </button>
                <span className="diff-text">{line.parts.map(drawn)}</span>
            </div>
            {writing && (
                <CommentBox
                    said={comment?.text ?? ""}
                    newer={newer}
                    onSay={(said) => onSay(number, said)}
                    onDone={onDone}
                />
            )}
            {!writing && comment && (
                <button type="button" className="diff-comment" onClick={() => onWrite(number)}>
                    {comment.text}
                </button>
            )}
        </>
    );
});

/**
 * A run of code inside the highlighter's spans, outermost first, so it is coloured as a code
 * block of Markdown is: an inner span's colour over an outer one's. `key` is its place in its
 * line; a run outside any span is its text alone.
 */
function drawn(part: CodePart, key: number): ReactNode {
    const [outer, ...inner] = part.classes;
    if (outer === undefined) {
        return part.text;
    }
    let inside: ReactNode = part.text;
    for (const className of inner.reverse()) {
        inside = <span className={className}>{inside}</span>;
    }
    return (
        <span key={key} className={outer}>
            {inside}
        </span>
    );
}
