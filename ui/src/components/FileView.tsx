import { type CSSProperties, memo, type ReactNode, useCallback, useMemo, useState } from "react";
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
import { skeletonWidth } from "../skeleton";
import { useStore } from "../store";
import { useKeptRead } from "../useKeptRead";
import { versionSaid } from "../versions";
import { CommentBox } from "./DiffRows";
import { BackIcon, EditorIcon, IconButton } from "./IconButton";
import { ReviewBar } from "./ReviewBar";
import { Skeleton } from "./Skeleton";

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
 * Refresh, what is shown staying until the new read comes.
 */
export function FileView({ project, task, path, onBack, onOpenFile }: Props) {
    // Goes up when one of the task's agents finishes a tool call, which is when files change.
    const edits = useStore((state) => state.edits[task.id] ?? 0);
    const [manual, setManual] = useState(0);
    const read = useKeptRead(`${project.name}/${task.name}:${path}`, edits + manual, () =>
        api.taskFile(project.name, task.name, path),
    );
    const { folder, name } = splitPath(path);
    // A file gone from the worktree has nothing to open; its button keeps its room.
    const gone = typeof read === "object" && read !== null && read.version.kind === "absent";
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
            <ReviewBar taskId={task.id} />
            {/* Scrolls sideways as one, its bar at the pane's foot, as the changes do. */}
            <div className="changes-scroll changes-diffs">
                <div className="changes-wide">
                    <FileBody read={read} path={path} taskId={task.id} />
                </div>
            </div>
        </section>
    );
}

/** What was read of the file: a skeleton while first read, why it could not be, or the file. */
function FileBody(props: { read: TaskFile | string | null; path: string; taskId: number }) {
    const { read, path, taskId } = props;
    if (read === null) {
        return <Reading />;
    }
    if (typeof read === "string") {
        return <p className="changes-note changes-error">{read}</p>;
    }
    const { version, ignored } = read;
    if (version.kind === "text") {
        return (
            <TextFile
                path={path}
                text={version.text}
                truncated={version.truncated}
                ignored={ignored}
                taskId={taskId}
            />
        );
    }
    if (version.kind === "image") {
        return (
            <div className="file-image">
                <img src={version.address} alt={path} />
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

/** How many lines of skeleton hold the file's room while it is first read. */
const READING_LINES = 14;

/** Lines as tall as the file's, in its box, while it is first read. */
function Reading() {
    return (
        <div className="diff file-code" aria-busy={true}>
            <p className="unseen">Reading the file…</p>
            <div className="diff-lines">
                {Array.from({ length: READING_LINES }, (_, at) => (
                    // biome-ignore lint/suspicious/noArrayIndexKey: the lines are alike and never move.
                    <div key={at} className="diff-line" aria-hidden="true">
                        <span className="diff-number" />
                        <span className="diff-text">
                            <Skeleton width={skeletonWidth(at, 16, 9, "ch")} />
                        </span>
                    </div>
                ))}
            </div>
        </div>
    );
}

/** A reference that stays the same, so no line is drawn again for want of comments. */
const NO_COMMENTS: ReviewComment[] = [];

interface TextProps {
    path: string;
    text: string;
    /** Whether the core read only the start of it, as it reads a long diff. */
    truncated: boolean;
    /** Whether git ignores the file: a comment on it goes without its line's text. */
    ignored: boolean;
    taskId: number;
}

/**
 * A text file's lines, numbered and coloured, each comment under its line. Only the line whose
 * comment is written, or whose comment changed, is drawn again: a long file stays quick.
 */
function TextFile({ path, text, truncated, ignored, taskId }: TextProps) {
    const lines = useMemo(() => codeLines(text, languageOf(path)), [text, path]);
    const all = useStore((state) => state.reviews[taskId]) ?? NO_COMMENTS;
    const placed = useMemo(() => commentsByLine(all, path, lines), [all, path, lines]);
    const comment = useStore((state) => state.comment);
    // The line whose comment is being written, by its number.
    const [writing, setWriting] = useState<number | null>(null);
    const onWrite = useCallback(
        (number: number) => setWriting((was) => (was === number ? null : number)),
        [],
    );
    const onSave = useCallback(
        (number: number, said: string) => {
            setWriting(null);
            comment(taskId, lineComment(path, number, lines, said, ignored));
        },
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
            {ignored && (
                <p className="changes-note">
                    Git ignores this file: a comment on it goes to the agent without its line.
                </p>
            )}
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
                            onWrite={onWrite}
                            onSave={onSave}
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
    onWrite(number: number): void;
    onSave(number: number, said: string): void;
}

/** One line of a file: its number, which comments on it, its code, and its comment under it. */
const CodeRow = memo(function CodeRow(props: RowProps) {
    const { number, line, comment, writing, onWrite, onSave } = props;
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
                <CommentBox said={comment?.text ?? ""} onSave={(said) => onSave(number, said)} />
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
