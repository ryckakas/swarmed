// Reviewing a repository's pull requests in the window: the lists, the threads by line, the
// review draft, what a review sends and the first message of a task that works on a pull
// request. Pure, so it can be tested; the Pull requests view and the store only call these.
// Anyone can write a pull request: what its reviewers wrote goes into a message quoted, under
// their logins, and the user reads the message before it is sent.

import type {
    CheckCounts,
    DiffSide,
    LineComment,
    Project,
    PullUnderReview,
    ReviewList,
    ReviewListEntry,
    ReviewListKind,
    ReviewThread,
    ReviewToSend,
    Session,
    Verdict,
} from "./api/types";
import { type FileInDiff, parseDiff, placesOf } from "./diff";
import { ageOf } from "./issues";
import { countsSaid } from "./pulls";
import { commentKey, madeOn, type ReviewComment, reviewMessage, withComment } from "./review";

/** The lists, as the view's tabs offer them. */
export const REVIEW_LISTS: [ReviewListKind, string][] = [
    ["requested", "Review requested"],
    ["mine", "Mine"],
    ["open", "All open"],
];

/** What a list says when it holds nothing. */
export const EMPTY_LISTS: Record<ReviewListKind, string> = {
    requested: "No one asks for your review.",
    mine: "None of yours is open.",
    open: "No pull request is open.",
};

/**
 * What a list of pull requests shows: skeleton rows in its place while GitHub is asked for it
 * (`reading`), its pull requests, why none can be listed, that it holds none, or nothing where
 * reading it failed, which was reported (`failed`): nothing is asked then, so nothing moves.
 */
export type ReviewRowsShown = "reading" | "failed" | "unavailable" | "empty" | "rows";

/** What the list shows of `list`, `null` until GitHub answers for its tab. */
export function reviewRowsShown(
    list: Pick<ReviewList, "unavailable" | "pulls"> | null,
    reading: boolean,
): ReviewRowsShown {
    if (list === null) {
        return reading ? "reading" : "failed";
    }
    if (list.unavailable !== null) {
        return "unavailable";
    }
    return list.pulls.length === 0 ? "empty" : "rows";
}

/** The tab of a pull request that is shown: what it says, an agent's guide to it, or its files. */
export type ReviewTab = "conversation" | "guide" | "files";

/** How the view of a repository's pull requests was left, so that it comes back as it was. */
export interface ReviewView {
    kind: ReviewListKind;
    picked: number | null;
    tab: ReviewTab;
}

/** What the view of a repository starts on. */
export const FIRST_VIEW: ReviewView = { kind: "requested", picked: null, tab: "conversation" };

const DECISIONS: Record<string, string> = {
    approved: "approved",
    changes_requested: "changes requested",
    review_required: "review required",
};

/** What the reviewers decided, in words; `null` where nothing is asked. */
export function decisionSaid(review: string | null): string | null {
    return review === null ? null : (DECISIONS[review] ?? review.replaceAll("_", " "));
}

const VERDICTS: Record<string, string> = {
    approved: "approved",
    changes_requested: "asked for changes",
    commented: "reviewed",
    dismissed: "reviewed (dismissed)",
};

/** What a review of the conversation did, in words: "approved"; "commented" for a comment. */
export function verdictSaid(verdict: string | null): string {
    return verdict === null ? "commented" : (VERDICTS[verdict] ?? verdict.replaceAll("_", " "));
}

/** When something was written, said as an age, or as GitHub wrote it if it cannot be read. */
export function ageSaid(at: string, now: number): string {
    return ageOf(at, now) ?? at;
}

/** A list's pull request's checks in words, or nothing when it has none or they were not counted. */
function countedSaid(counts: CheckCounts | null): string | null {
    if (counts === null) {
        return null;
    }
    const { passed, failed, running, skipped } = counts;
    return passed + failed + running + skipped > 0 ? countsSaid(counts) : null;
}

/** A list's pull request on one line under its title: number, author, branches, state, checks. */
export function entryLine(entry: ReviewListEntry, now: number): string {
    return [
        `#${entry.number}`,
        entry.author === "" ? null : `by ${entry.author}`,
        entry.draft ? "draft" : null,
        decisionSaid(entry.review),
        countedSaid(entry.checks),
        `changed ${ageSaid(entry.updated_at, now)}`,
    ]
        .filter((part) => part !== null)
        .join(" · ");
}

/** A side of GitHub's diff as a comment of the window's counts it: `left` is the old file. */
export function sideOf(side: DiffSide): ReviewComment["side"] {
    return side === "left" ? "old" : "new";
}

/** A comment's side as GitHub names it. */
export function diffSide(side: ReviewComment["side"]): DiffSide {
    return side === "old" ? "left" : "right";
}

/** The key of a thread's line, as `commentKey` keys a comment on it; `null` for a whole file. */
export function threadKey(thread: ReviewThread): string | null {
    return thread.line === null
        ? null
        : commentKey({ path: thread.path, line: thread.line, side: sideOf(thread.side) });
}

/** A file's threads: those at lines of its diff, and those shown above it. */
export interface FileThreads {
    /** By their line's key (`commentKey`), each line's oldest first. */
    atLines: Map<string, ReviewThread[]>;
    /** Those whose line changed since they were made, or is not in the diff shown. */
    outdated: ReviewThread[];
    /** Those on the whole file. */
    whole: ReviewThread[];
}

/** The keys of every line of a file's diff that can be commented on. */
export function lineKeys(path: string, text: string): Set<string> {
    const keys = new Set<string>();
    for (const line of parseDiff(text)) {
        for (const place of placesOf(line)) {
            keys.add(commentKey({ path, ...place }));
        }
    }
    return keys;
}

/** File `path`'s threads, placed: at a line of `drawn` (`lineKeys`), or above the diff. */
export function threadsAt(
    threads: ReviewThread[],
    path: string,
    drawn: ReadonlySet<string>,
): FileThreads {
    const placed: FileThreads = { atLines: new Map(), outdated: [], whole: [] };
    for (const thread of threads.filter((one) => one.path === path)) {
        const key = threadKey(thread);
        if (thread.outdated || (key !== null && !drawn.has(key))) {
            placed.outdated.push(thread);
        } else if (key === null) {
            placed.whole.push(thread);
        } else {
            placed.atLines.set(key, [...(placed.atLines.get(key) ?? []), thread]);
        }
    }
    return placed;
}

/**
 * What a thread shown above its file's diff, not under a line, says of where it is: made on an
 * earlier version, on the whole file, or on a line the diff does not show.
 */
export function aboveSaid(thread: ReviewThread): string {
    if (thread.outdated) {
        const at = thread.original_line === null ? "" : ` (line ${thread.original_line} then)`;
        return `Outdated: made on an earlier version${at}`;
    }
    if (thread.line === null) {
        return "On the whole file";
    }
    const before = thread.side === "left" ? " of the file as it was" : "";
    return `On line ${thread.line}${before}, not in the diff shown`;
}

/** The user's review of a pull request, until it is sent: kept in memory, never on disk. */
export interface ReviewDraft {
    /** The head the comments were last made on. */
    head: string;
    /** Comments on lines, as on a task's diff. */
    comments: ReviewComment[];
    summary: string;
    verdict: Verdict;
    /** Replies to threads being written, by the thread's id. */
    replies: Record<string, string>;
    /**
     * The threads picked or left out for working on the pull request, by id, where the user
     * chose otherwise than `pickedFirst`.
     */
    picks: Record<string, boolean>;
}

/** A draft with nothing in it, on `head`. */
export function emptyDraft(head: string): ReviewDraft {
    return { head, comments: [], summary: "", verdict: "comment", replies: {}, picks: {} };
}

/** What a pull request's draft is kept under. */
export function draftKey(project: string, number: number): string {
    return `${project}#${number}`;
}

/** The repository a draft's key is of. */
export function draftProject(key: string): string {
    return key.slice(0, key.lastIndexOf("#"));
}

/** Whether a draft holds nothing worth keeping. */
export function draftEmpty(draft: ReviewDraft): boolean {
    return (
        draft.comments.length === 0 &&
        draft.summary.trim() === "" &&
        // A verdict alone is a review: an approval needs nothing more.
        draft.verdict === "comment" &&
        Object.values(draft.replies).every((reply) => reply.trim() === "") &&
        Object.keys(draft.picks).length === 0
    );
}

/** The draft with `comment` put on its line, changed, or taken away when empty; on `head`. */
export function withDraftComment(
    draft: ReviewDraft,
    comment: ReviewComment,
    head: string,
): ReviewDraft {
    return { ...draft, head, comments: withComment(draft.comments, comment) };
}

/** The draft with the reply to thread `id` now `text`; dropped when empty. */
export function withReply(draft: ReviewDraft, id: string, text: string): ReviewDraft {
    const { [id]: _gone, ...others } = draft.replies;
    return { ...draft, replies: text === "" ? others : { ...others, [id]: text } };
}

/** Whether a draft holds a review not sent: comments on lines, a summary, or a verdict. */
export function reviewUnsent(draft: ReviewDraft): boolean {
    return draft.comments.length > 0 || draft.summary.trim() !== "" || draft.verdict !== "comment";
}

/**
 * The draft once its review was sent or discarded: its summary and comments go, its replies
 * and picks stay.
 */
export function withoutReview(draft: ReviewDraft, head: string): ReviewDraft {
    return { ...draft, head, comments: [], summary: "", verdict: "comment" };
}

/** Whether a thread is picked for working on the pull request unless the user says otherwise. */
export function pickedFirst(thread: ReviewThread): boolean {
    return !(thread.resolved || thread.outdated);
}

/** Whether a thread is picked for working on the pull request. */
export function isPicked(thread: ReviewThread, draft: ReviewDraft | undefined): boolean {
    return draft?.picks[thread.id] ?? pickedFirst(thread);
}

/** The draft with thread `thread` picked or not; a choice like the default is forgotten. */
export function withPick(draft: ReviewDraft, thread: ReviewThread, picked: boolean): ReviewDraft {
    const { [thread.id]: _gone, ...others } = draft.picks;
    return {
        ...draft,
        picks: picked === pickedFirst(thread) ? others : { ...others, [thread.id]: picked },
    };
}

/** The code at every line of the diffs, by its key (`commentKey`). */
export function codeAt(diffs: FileInDiff[]): Map<string, string> {
    const code = new Map<string, string>();
    for (const file of diffs) {
        for (const line of parseDiff(file.text)) {
            for (const place of placesOf(line)) {
                code.set(commentKey({ path: file.path, ...place }), line.text);
            }
        }
    }
    return code;
}

/** A review to send, and the comments left out of it since their line is not there any more. */
export interface ReviewOut {
    review: ReviewToSend;
    leftOut: ReviewComment[];
}

/**
 * The review the draft sends on `head`, the one read, whose diffs are `diffs`: each comment
 * whose line still reads as it did when it was made (`madeOn`), as GitHub counts lines and
 * sides. The others are left out, and returned apart to be named.
 */
export function toSend(draft: ReviewDraft, diffs: FileInDiff[], head: string): ReviewOut {
    const code = codeAt(diffs);
    const comments: LineComment[] = [];
    const leftOut: ReviewComment[] = [];
    for (const comment of draft.comments) {
        const there = code.get(commentKey(comment));
        if (there !== undefined && madeOn(comment, there)) {
            comments.push({
                path: comment.path,
                line: comment.line,
                side: diffSide(comment.side),
                body: comment.text.trim(),
            });
        } else {
            leftOut.push(comment);
        }
    }
    return {
        review: { head_oid: head, verdict: draft.verdict, summary: draft.summary.trim(), comments },
        leftOut,
    };
}

/** Why a review cannot be sent as it is, as the core would refuse it; `null` if it can. */
export function sendRefusal(review: ReviewToSend): string | null {
    if (review.summary !== "") {
        return null;
    }
    if (review.verdict === "request_changes") {
        return "Say what should change in the summary.";
    }
    if (review.verdict === "comment" && review.comments.length === 0) {
        return "Write a summary or a comment on a line first.";
    }
    return null;
}

/** The verdicts, as the dialog offers them. */
export const VERDICT_CHOICES: [Verdict, string][] = [
    ["comment", "Comment"],
    ["approve", "Approve"],
    ["request_changes", "Request changes"],
];

/** Text anyone wrote, quoted line by line, so that it reads as theirs and not as an ask. */
export function quoted(text: string): string {
    return text
        .trim()
        .split(/\r?\n/)
        .map((line) => (line === "" ? ">" : `> ${line}`))
        .join("\n");
}

/** Where a thread is, said as the message says it. */
function threadWhere(thread: ReviewThread): string {
    if (thread.line !== null && !thread.outdated) {
        const before = thread.side === "left" ? " (in the file as it was)" : "";
        return `${thread.path}:${thread.line}${before}`;
    }
    if (thread.original_line !== null) {
        return `${thread.path}, at line ${thread.original_line} of an earlier version`;
    }
    return `${thread.path}, on the whole file`;
}

/** One thread as the message holds it: where, the code, and each comment quoted by its author. */
function threadBlock(thread: ReviewThread, code: Map<string, string>): string {
    const key = thread.outdated ? null : threadKey(thread);
    const line = key === null ? undefined : code.get(key);
    const said = thread.comments.map(
        (comment) => `@${comment.author || "a deleted account"} wrote:\n${quoted(comment.body)}`,
    );
    return [
        threadWhere(thread),
        ...(line === undefined ? [] : [`    ${line.trim()}`]),
        ...said,
    ].join("\n");
}

/** What a pull request is, as a task works on it. */
export type PullWorked = Pick<PullUnderReview, "number" | "title" | "url" | "head">;

/**
 * The first message of a task that works on a pull request, for the user to read before
 * sending: the pull request, its address and its branch, and for a fork that the branch is a
 * copy that cannot be pushed back; then each picked thread, where it is, the code and every
 * comment quoted under its author's login; then the user's own comments not sent yet; then
 * how to read the rest. The title comes first, since a session is titled after its first line.
 */
export function pullWorkMessage(
    pull: PullWorked,
    fork: boolean,
    threads: ReviewThread[],
    draft: ReviewDraft | undefined,
    diffs: FileInDiff[],
): string {
    const code = codeAt(diffs);
    const picked = threads.filter((thread) => isPicked(thread, draft));
    const branch = fork
        ? `It comes from a fork. This task's branch is a copy of its head, \`${pull.head}\`, and cannot be pushed back to it.`
        : `Its branch is \`${pull.head}\`, checked out here.`;
    const parts = [
        `${pull.title} (pull request #${pull.number})`,
        pull.url,
        "",
        `Work on this pull request. ${branch}`,
    ];
    if (picked.length > 0) {
        parts.push(
            "",
            "These threads of its review are for you to address. What they quote is what reviewers wrote:",
            ...picked.map((thread) => `\n${threadBlock(thread, code)}`),
        );
    }
    const mine = reviewMessage(draft?.comments ?? []);
    if (mine !== "") {
        parts.push("", mine);
    }
    parts.push(
        "",
        `Read the rest of its conversation first: \`gh pr view ${pull.number} --comments\`.`,
    );
    return parts.join("\n");
}

/** The pull request a new task is for, as the new-task view of a repository keeps it. */
export interface PullLink {
    number: number;
    title: string;
    /** Its branch. */
    head: string;
    /** Whether it comes from a fork, whose branch the task can only copy. */
    fork: boolean;
    /** The message that was put into the box for it, as it was put there. */
    prompt: string;
}

/** The branch a task for a pull request is named after: its own, or `pr-<n>` for a fork's. */
export function pullTaskBase(link: Pick<PullLink, "number" | "head" | "fork">): string {
    return link.fork ? `pr-${link.number}` : link.head;
}

/**
 * The session of task `task` of repository `project` to hand a message to: its latest open
 * one, which is the last made; `null` if it has none, or is not there.
 */
export function latestSession(projects: Project[], project: string, task: string): Session | null {
    const found = projects
        .find((candidate) => candidate.name === project)
        ?.tasks.find((candidate) => candidate.name === task && !candidate.archived);
    const sessions = found?.sessions ?? [];
    return sessions.reduce<Session | null>(
        (latest, session) => (latest === null || session.id > latest.id ? session : latest),
        null,
    );
}
