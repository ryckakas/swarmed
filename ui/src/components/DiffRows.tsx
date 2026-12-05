import { memo, type ReactNode, useMemo, useState } from "react";
import { type DiffLine, parseDiff, placeOf, placesOf } from "../diff";
import { commentKey, madeOn, type ReviewComment } from "../review";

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
}

/**
 * One file's diff, line by line, each line's number the way to comment on it, its comment
 * under it, and whatever else belongs under it. Shared by a task's changes and a pull request
 * under review: what is commented comes in and goes out through the props.
 */
export const DiffLines = memo(function DiffLines({
    text,
    path,
    comments,
    onComment,
    under = NOTHING_UNDER,
}: DiffLinesProps) {
    const lines = useMemo(() => parseDiff(text), [text]);
    // The line whose comment is being written, by its key.
    const [writing, setWriting] = useState<string | null>(null);
    const made = useMemo(
        () => new Map(comments.map((comment) => [commentKey(comment), comment])),
        [comments],
    );
    return (
        <div className="diff">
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

interface DiffRowProps {
    line: DiffLine;
    comment: ReviewComment | undefined;
    writing: boolean;
    onWrite(): void;
    onSave(text: string): void;
    under: ReactNode;
}

function DiffRow({ line, comment, writing, onWrite, onSave, under }: DiffRowProps) {
    if (line.kind === "hunk" || line.kind === "note") {
        return <div className={`diff-line diff-${line.kind}`}>{line.text || "⋯"}</div>;
    }
    const number = line.kind === "removed" ? line.oldLine : line.newLine;
    return (
        <>
            <div className={`diff-line diff-${line.kind}`} data-commented={comment !== undefined}>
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

/** Where a comment is written. Saving it empty takes the comment away. */
function CommentBox({ said, onSave }: { said: string; onSave(text: string): void }) {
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
