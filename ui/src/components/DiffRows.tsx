import {
    type Dispatch,
    memo,
    type ReactNode,
    type SetStateAction,
    useCallback,
    useEffect,
    useMemo,
    useRef,
    useState,
} from "react";
import { type DiffLine, parseDiff, placeOf, placesOf } from "../diff";
import type { AuthorMark, AuthorMarks } from "../lineAuthors";
import {
    boxHolds,
    commentKey,
    commentsByPlace,
    diffComment,
    madeOn,
    type ReviewComment,
} from "../review";
import { skeletonWidth } from "../skeleton";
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
    /**
     * Puts a comment on a line, changes it, or with empty text takes it away: with every letter
     * typed, so that what is half written is kept, counted and sent as any other.
     */
    onComment(comment: ReviewComment): void;
    /** The line whose comment is being written, by its key (`commentKey`); `null` for none. */
    writing: string | null;
    onWriting: Dispatch<SetStateAction<string | null>>;
    /**
     * Whether what is shown may have changed since, for the box to say (`CommentBox`). Left out
     * where what is shown is not held for it.
     */
    newer?: boolean;
    /** Whether git ignores the file: a comment on it goes without its line's text. */
    ignored?: boolean;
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
    writing,
    onWriting,
    newer,
    ignored = false,
    under = NOTHING_UNDER,
    authors,
    onGoToTurn,
}: DiffLinesProps) {
    const lines = useMemo(() => parseDiff(text), [text]);
    const made = useMemo(() => commentsByPlace(comments), [comments]);
    const onWrite = useCallback(
        (at: string) => onWriting((was) => (was === at ? null : at)),
        [onWriting],
    );
    const onDone = useCallback(() => onWriting(null), [onWriting]);
    const onSay = useCallback(
        (line: DiffLine, said: string) => {
            const comment = diffComment(path, line, said, ignored);
            if (comment) {
                onComment(comment);
            }
        },
        [path, ignored, onComment],
    );
    return (
        <>
            {ignored && <IgnoredNote />}
            {/* Comments under the lines are indented past the gutter while there is one. */}
            <div className="diff" data-authors={authors !== undefined || undefined}>
                <div className="diff-lines">
                    {lines.map((line, index) => {
                        const place = placeOf(line);
                        const at = place && commentKey({ path, ...place });
                        return (
                            <DiffRow
                                // biome-ignore lint/suspicious/noArrayIndexKey: the lines of one diff never reorder
                                key={index}
                                line={line}
                                at={at}
                                comment={
                                    at === null
                                        ? undefined
                                        : made.get(at)?.find((one) => madeOn(one, line.text))
                                }
                                writing={at !== null && at === writing}
                                newer={at !== null && at === writing ? newer : undefined}
                                onWrite={onWrite}
                                onSay={onSay}
                                onDone={onDone}
                                under={underLine(under, path, line)}
                                author={authorOf(authors, line)}
                                onGoToTurn={onGoToTurn}
                            />
                        );
                    })}
                </div>
            </div>
        </>
    );
});

/** Said above the lines of a file git ignores, such as `.env`: they may hold a secret. */
export function IgnoredNote() {
    return (
        <p className="changes-note">
            Git ignores this file: a comment on it goes to the agent without its line.
        </p>
    );
}

/** The most lines of skeleton that hold the room of a file or its diff while it is first read. */
const READING_LINES = 14;

/**
 * Lines as tall as a file's or a diff's, in the box of either (`className`), while it is first
 * read: as many as it will have where that is known (`lines`), up to a screenful. `said` is what it
 * waits for, in words.
 */
export function ReadingLines(props: { said: string; className: string; lines?: number }) {
    const { said, className, lines = READING_LINES } = props;
    return (
        <div className={className} aria-busy={true}>
            <p className="unseen">{said}</p>
            <div className="diff-lines">
                {Array.from({ length: Math.min(lines, READING_LINES) }, (_, at) => (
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
    /** What its place is known by (`commentKey`); `null` for what is no line of code. */
    at: string | null;
    comment: ReviewComment | undefined;
    writing: boolean;
    /** As `CommentBox` takes it, on the line written on alone: no other is drawn again for it. */
    newer: boolean | undefined;
    /** Opens the box for the comment at a place, or closes it there. */
    onWrite(at: string): void;
    onSay(line: DiffLine, said: string): void;
    onDone(): void;
    under: ReactNode;
    author: Gutter;
    onGoToTurn: ((turn: TurnChoice) => void) | undefined;
}

/**
 * One line of a diff, with what stands under it. Only the line whose comment is written, or whose
 * comment changed, is drawn again as someone types: a long diff stays quick.
 */
const DiffRow = memo(function DiffRow(props: DiffRowProps) {
    const { line, at, comment, writing, newer, onWrite, onSay, onDone } = props;
    const { under, author, onGoToTurn } = props;
    if (at === null || line.kind === "hunk" || line.kind === "note") {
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
                    onClick={() => onWrite(at)}
                >
                    {number}
                </button>
                <span className="diff-sign">{SIGN[line.kind]}</span>
                <span className="diff-text">{line.text}</span>
            </div>
            {under}
            {writing && (
                <CommentBox
                    said={comment?.text ?? ""}
                    newer={newer}
                    onSay={(said) => onSay(line, said)}
                    onDone={onDone}
                />
            )}
            {!writing && comment && (
                <button type="button" className="diff-comment" onClick={() => onWrite(at)}>
                    {comment.text}
                </button>
            )}
        </>
    );
});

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

/** That it changed is not known: an agent of the task finished something, or Refresh was pressed. */
export const NEWER = "Changed since? Read again after Done.";

interface CommentBoxProps {
    /** What the comment says by now; empty while there is none. */
    said: string;
    /**
     * Whether the file may have changed since what is shown was read, which is held while the box
     * is open: said in a line whose room is always there. Left out, there is no such line.
     */
    newer?: boolean | undefined;
    /** Has the comment say what was typed, with every letter: emptied, it is no comment. */
    onSay(text: string): void;
    /** Closes the box. The comment is kept already. */
    onDone(): void;
}

/**
 * Where a comment is written. It holds the comment itself, so there is nothing to save, and what is
 * typed outlasts the box; once the comment was sent or discarded, the box closes. ⌘↩ and ⌘⌫ are its
 * own while it has the keyboard, never an answer to the agent (`useHotkeys.ts`).
 */
export function CommentBox({ said, newer, onSay, onDone }: CommentBoxProps) {
    const [typed, setTyped] = useState(said);
    const { text, gone } = boxHolds(said, typed);
    useEffect(() => {
        if (gone) {
            onDone();
        }
    }, [gone, onDone]);
    const box = useRef<HTMLFormElement>(null);
    const counted = said !== "";
    // The bar that counts it comes with the first letter, and can cover the box on a low panel.
    // biome-ignore lint/correctness/useExhaustiveDependencies: looked at again as the bar comes or goes
    useEffect(() => {
        // Nothing is given back: newer browsers answer with a promise, which is no clean-up.
        void box.current?.scrollIntoView({ block: "nearest" });
    }, [counted]);
    return (
        <form
            ref={box}
            className="diff-comment-box"
            data-keeps-answer-keys={true}
            onSubmit={(event) => {
                event.preventDefault();
                onDone();
            }}
        >
            <div className="diff-comment-write">
                <textarea
                    // biome-ignore lint/a11y/noAutofocus: opened by a click on the line it belongs to
                    autoFocus
                    aria-label="Comment"
                    placeholder="What should change here? ⌘↩ when done."
                    rows={2}
                    value={text}
                    onChange={(event) => {
                        setTyped(event.target.value);
                        onSay(event.target.value);
                    }}
                    onKeyDown={(event) => {
                        if (event.key === "Enter" && event.metaKey) {
                            event.preventDefault();
                            onDone();
                        }
                    }}
                />
                {newer !== undefined && (
                    <p
                        className="diff-comment-newer"
                        role="status"
                        title={newer ? NEWER : undefined}
                    >
                        {newer && NEWER}
                    </p>
                )}
            </div>
            <button type="submit" className="button">
                Done
            </button>
        </form>
    );
}
