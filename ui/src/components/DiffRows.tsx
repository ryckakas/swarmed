import { memo, type ReactNode, useMemo, useState } from "react";
import { type DiffLine, parseDiff, placeOf, placesOf } from "../diff";
import type { AuthorMark, AuthorMarks } from "../lineAuthors";
import { commentKey, madeOn, type ReviewComment } from "../review";
import type { TurnChoice } from "../turnChanges";
import { Skeleton } from "./Skeleton";

const SIGN = { added: "+", removed: "−", context: " " } as const;

/** Nothing drawn under any line. */
const NOTHING_UNDER: ReadonlyMap<string, ReactNode> = new Map();

interface DiffLinesProps {
    /** One file's diff, as `parseDiff` reads it. */
    text: string;
    path: string;
    /** The comments on this file's lines: a task's, or a pull request's review draft. */
    comments: ReviewComment[];
    /** Puts a comment on a line, changes it, or with empty text takes it away. */
    onComment(comment: ReviewComment): void;
    /** What is drawn under a line, by its key (`commentKey`), such as the threads on it. */
    under?: ReadonlyMap<string, ReactNode>;
    /**
     * Who wrote each added line, marked in a gutter of its own before the numbers (`authorMarks`);
     * `"reading"` holds the gutter's room while they are read, so nothing moves when they come.
     * Left out, there is no gutter.
     */
    authors?: AuthorMarks | "reading" | undefined;
    /** Goes to the turn a mark names, when it is pressed. */
    onGoToTurn?(turn: TurnChoice): void;
}

/**
 * One file's diff, line by line, each line's number the way to comment on it, its comment
 * under it, and whatever else belongs under it. Shared by a task's changes and a pull request
 * under review: what is commented comes in and goes out through the props. A task's changes
 * may also say who wrote each added line, beside its number.
 */
export const DiffLines = memo(function DiffLines({
    text,
    path,
    comments,
    onComment,
    under = NOTHING_UNDER,
    authors,
    onGoToTurn,
}: DiffLinesProps) {
    const lines = useMemo(() => parseDiff(text), [text]);
    // The line whose comment is being written, by its key.
    const [writing, setWriting] = useState<string | null>(null);
    const made = useMemo(
        () => new Map(comments.map((comment) => [commentKey(comment), comment])),
        [comments],
    );
    return (
        // Comments under the lines are indented past the gutter while there is one.
        <div className="diff" data-authors={authors !== undefined || undefined}>
            <div className="diff-lines">
                {lines.map((line, index) => {
                    const place = placeOf(line);
                    const key = place && commentKey({ path, ...place });
                    return (
                        <DiffRow
                            // biome-ignore lint/suspicious/noArrayIndexKey: the lines of one diff never reorder
                            key={index}
                            line={line}
                            comment={key ? madeOn(made.get(key), line.text) : undefined}
                            writing={key !== null && key === writing}
                            onWrite={() => setWriting(key === writing ? null : key)}
                            onSave={(said) => {
                                setWriting(null);
                                if (place) {
                                    onComment({ path, ...place, code: line.text, text: said });
                                }
                            }}
                            under={underLine(under, path, line)}
                            author={authorOf(authors, line)}
                            onGoToTurn={onGoToTurn}
                        />
                    );
                })}
            </div>
        </div>
    );
});

/**
 * What is drawn under a line: what belongs at each place it stands at, so a thread on the old
 * side of a line that did not change is under it as well as one on its new side.
 */
function underLine(under: ReadonlyMap<string, ReactNode>, path: string, line: DiffLine) {
    if (under.size === 0) {
        return undefined;
    }
    const nodes = placesOf(line).map((place) => under.get(commentKey({ path, ...place })));
    // Each is keyed by its place, so they can stand side by side.
    return nodes.some((node) => node !== undefined) ? nodes : undefined;
}

/**
 * What a line's gutter holds: `undefined` with no gutter, `null` for nothing in it (a line not
 * added, or written earlier than the checkpoints kept), `"reading"` for a skeleton, or its mark.
 */
type Gutter = AuthorMark | "reading" | null | undefined;

function authorOf(authors: AuthorMarks | "reading" | undefined, line: DiffLine): Gutter {
    if (authors === undefined) {
        return undefined;
    }
    if (line.kind !== "added") {
        return null;
    }
    return authors === "reading" ? "reading" : (authors.get(line.newLine) ?? null);
}

interface DiffRowProps {
    line: DiffLine;
    comment: ReviewComment | undefined;
    writing: boolean;
    onWrite(): void;
    onSave(text: string): void;
    under: ReactNode;
    author: Gutter;
    onGoToTurn: ((turn: TurnChoice) => void) | undefined;
}

function DiffRow(props: DiffRowProps) {
    const { line, comment, writing, onWrite, onSave, under, author, onGoToTurn } = props;
    if (line.kind === "hunk" || line.kind === "note") {
        return <div className={`diff-line diff-${line.kind}`}>{line.text || "⋯"}</div>;
    }
    const number = line.kind === "removed" ? line.oldLine : line.newLine;
    return (
        <>
            <div className={`diff-line diff-${line.kind}`} data-commented={comment !== undefined}>
                {author !== undefined && <AuthorCell author={author} onGoToTurn={onGoToTurn} />}
                <button
                    type="button"
                    className="diff-number"
                    title="Comment on this line"
                    aria-label={`Comment on line ${number}`}
                    onClick={onWrite}
                >
                    {number}
                </button>
                <span className="diff-sign">{SIGN[line.kind]}</span>
                <span className="diff-text">{line.text}</span>
            </div>
            {under}
            {writing && <CommentBox said={comment?.text ?? ""} onSave={onSave} />}
            {!writing && comment && (
                <button type="button" className="diff-comment" onClick={onWrite}>
                    {comment.text}
                </button>
            )}
        </>
    );
}

/**
 * A line's cell in the gutter that says who wrote it, always as wide, so the diff stays where it
 * is whatever it holds: a skeleton while read, a mark that goes to its turn when pressed, a plain
 * one for outside any turn, or nothing. Pointing at a mark says it, over the diff.
 */
function AuthorCell({
    author,
    onGoToTurn,
}: {
    author: Exclude<Gutter, undefined>;
    onGoToTurn: ((turn: TurnChoice) => void) | undefined;
}) {
    if (author === null) {
        return <span className="diff-author" />;
    }
    if (author === "reading") {
        return (
            <span className="diff-author">
                <Skeleton className="diff-author-dot skeleton-dot" />
            </span>
        );
    }
    const { goTo, label } = author;
    const dot = <AuthorDot mark={author} />;
    if (goTo === null || onGoToTurn === undefined) {
        return (
            <span className="diff-author" role="img" aria-label={label} title={label}>
                {dot}
            </span>
        );
    }
    return (
        <button
            type="button"
            className="diff-author"
            title={label}
            aria-label={label}
            onClick={() => onGoToTurn(goTo)}
        >
            {dot}
        </button>
    );
}

/** A mark's dot: a stripe of each session's colour, or a plain ring outside any turn. */
function AuthorDot({ mark }: { mark: AuthorMark }) {
    return (
        <span className="diff-author-dot" data-kind={mark.kind} aria-hidden="true">
            {mark.colours.map((colour, index) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: a mark's stripes never reorder, and a colour may come twice
                <span key={index} className={`diff-author-stripe mark-${colour}`} />
            ))}
        </span>
    );
}

/** Where a comment is written. Saving it empty takes the comment away. */
export function CommentBox({ said, onSave }: { said: string; onSave(text: string): void }) {
    const [text, setText] = useState(said);
    return (
        <form
            className="diff-comment-box"
            onSubmit={(event) => {
                event.preventDefault();
                onSave(text);
            }}
        >
            <textarea
                // biome-ignore lint/a11y/noAutofocus: opened by a click on the line it belongs to
                autoFocus
                aria-label="Comment"
                placeholder="What should change here? ⌘↩ saves."
                rows={2}
                value={text}
                onChange={(event) => setText(event.target.value)}
                onKeyDown={(event) => {
                    if (event.key === "Enter" && event.metaKey) {
                        event.preventDefault();
                        onSave(text);
                    }
                }}
            />
            <button type="submit" className="button">
                {said !== "" && text.trim() === "" ? "Remove" : "Save"}
            </button>
        </form>
    );
}
