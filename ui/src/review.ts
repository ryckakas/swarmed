import { type DiffLine, placeOf } from "./diff";

// The user's comments on a task's diff and files, gathered before they are sent to an agent as
// one message. What is typed on a line is its comment from the first letter, kept in the store and
// nowhere else, so whatever is there is counted, sent and waited for like any other. They leave as
// they are sent, which a second press then finds nothing of, and come back if that failed. Pure, so
// it can be tested; `components/useReview.ts` does the sending.

/** One comment on one line of a diff, or of a file as it is. */
export interface ReviewComment {
    path: string;
    /** The line's number: in the new file, or in the old one for a line that was removed. */
    line: number;
    /** Whether `line` counts in the file as it is now, or as it was. */
    side: "new" | "old";
    /** The line itself, so the agent finds it even after the numbers moved. */
    code: string;
    /** What the user has to say about it. */
    text: string;
    /**
     * A line of a file git ignores, such as `.env`, which may hold a secret: its `code` is kept
     * to place the comment, and never sent.
     */
    unquoted?: boolean;
    /**
     * It went in a message whose answer was lost, so the agent may have it already. It keeps this
     * however its words change, until it is sent, discarded or emptied.
     */
    maybeSent?: boolean;
}

/**
 * `comment`, made at the place of a line that reads `code`, if it was made on that line. One
 * turn's diff of a file and the whole task's count their lines alike and hold other code
 * there: a comment shows only where the line it was made on stands.
 */
export function madeOn(comment: ReviewComment | undefined, code: string) {
    return comment?.code === code ? comment : undefined;
}

/** What tells one commented line from another. */
export function commentKey(comment: Pick<ReviewComment, "path" | "line" | "side">): string {
    return `${comment.path}:${comment.side}:${comment.line}`;
}

/**
 * Whether two comments are on the very same line. One place can be that of several lines: a turn's
 * diff has other code there than the whole task's, and an agent may have changed the line since. A
 * comment on one of them never takes the place of one on another, which is not on screen then.
 */
function onOneLine(one: ReviewComment, other: ReviewComment): boolean {
    return commentKey(one) === commentKey(other) && one.code === other.code;
}

/**
 * The comments with `comment` put in: in place of the one on the same line if there is one,
 * and with nothing in its place if its text is empty. One the agent may have already stays marked
 * so as it is changed.
 */
export function withComment(comments: ReviewComment[], comment: ReviewComment): ReviewComment[] {
    const others = comments.filter((other) => !onOneLine(other, comment));
    if (comment.text.trim() === "") {
        return others;
    }
    const was = comments.find((other) => onOneLine(other, comment));
    return [...others, was?.maybeSent ? { ...comment, maybeSent: true } : comment];
}

/**
 * The comments once `back` come back to them, as they could not be sent. One written on the same
 * line meanwhile (`now`) stays, after what came back, which was written first.
 */
export function withCommentsBack(now: ReviewComment[], back: ReviewComment[]): ReviewComment[] {
    return back.reduce((all, comment) => {
        const since = all.find((other) => onOneLine(other, comment));
        const text = since ? `${comment.text}\n\n${since.text}` : comment.text;
        return withComment(all, { ...comment, ...since, text });
    }, now);
}

/** `comments`, marked as ones the agent may have already. */
export function asMaybeSent(comments: ReviewComment[]): ReviewComment[] {
    return comments.map((comment) => ({ ...comment, maybeSent: true }));
}

/** `now` once it is known that `sent` arrived: without them, but for one that was changed since. */
export function onceSent(now: ReviewComment[], sent: ReviewComment[]): ReviewComment[] {
    return now.filter(
        (comment) => !sent.some((one) => onOneLine(one, comment) && one.text === comment.text),
    );
}

/** `now` once it is known that `sent` did not arrive: with none of them marked any more. */
export function onceNotSent(now: ReviewComment[], sent: ReviewComment[]): ReviewComment[] {
    return now.map((comment) => {
        const { maybeSent: _, ...unmarked } = comment;
        return sent.some((one) => onOneLine(one, comment)) ? unmarked : comment;
    });
}

/** The comments on the file at `path`. */
export function commentsOn(comments: ReviewComment[] | undefined, path: string): ReviewComment[] {
    return comments?.filter((comment) => comment.path === path) ?? [];
}

/** The comments by the place of their line (`commentKey`), each with all that were made there. */
export function commentsByPlace(comments: ReviewComment[]): ReadonlyMap<string, ReviewComment[]> {
    const placed = new Map<string, ReviewComment[]>();
    for (const comment of comments) {
        const key = commentKey(comment);
        placed.set(key, [...(placed.get(key) ?? []), comment]);
    }
    return placed;
}

/**
 * The comment `said` on `line` of the diff of the file at `path`; `null` on what is no line of
 * code. A file git ignores now (`ignored`) can still have a diff: a turn's from before it was, or
 * the task's where the branch stopped tracking it. Its line is kept only to place the comment.
 */
export function diffComment(
    path: string,
    line: DiffLine,
    said: string,
    ignored: boolean,
): ReviewComment | null {
    const place = placeOf(line);
    if (place === null) {
        return null;
    }
    const made: ReviewComment = { path, ...place, code: line.text, text: said };
    return ignored ? { ...made, unquoted: true } : made;
}

/**
 * What the box a comment is written in holds, of what the comment says (`said`) and what was typed
 * there last: the comment's own words, or blanks, which are no comment yet. `gone` once the comment
 * is no more though nobody emptied the box: it was sent or discarded, and the box closes.
 */
export function boxHolds(said: string, typed: string): { text: string; gone: boolean } {
    if (said !== "") {
        return { text: said, gone: false };
    }
    const gone = typed.trim() !== "";
    return { text: gone ? "" : typed, gone };
}

/** The comments in the order to read them, which is that of their message: by file, then by line. */
export function ordered(comments: ReviewComment[]): ReviewComment[] {
    return [...comments].sort((a, b) => a.path.localeCompare(b.path) || a.line - b.line);
}

/**
 * The message that hands the comments to an agent. Nothing if there are none. `folder` stands
 * before each path: where the files are, seen from where the agent works, such as `api/`.
 */
export function reviewMessage(comments: ReviewComment[], folder = ""): string {
    if (comments.length === 0) {
        return "";
    }
    return [
        "My comments on this worktree's code, each under the line it is about:",
        ...ordered(comments).map((comment) => commentBlock(comment, folder)),
        "Address each one, then tell me what you changed.",
    ].join("\n\n");
}

/** One comment as the message says it: where, the line itself unless it is left out, then it. */
function commentBlock(comment: ReviewComment, folder: string): string {
    const where = `${folder}${comment.path}:${comment.line}${comment.side === "old" ? " (a line you removed)" : ""}`;
    if (comment.unquoted) {
        return `${where} (its text left out: git ignores this file)\n${comment.text.trim()}`;
    }
    return `${where}\n> ${comment.code.trim()}\n${comment.text.trim()}`;
}
