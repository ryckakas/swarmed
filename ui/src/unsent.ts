import type { HalfAnswers } from "./pending";
import { begun } from "./questions";
import type { QueueEdits } from "./queue";
import { type Browsing, sameDraft } from "./recall";
import type { ReviewComment } from "./review";
import { draftEmpty, draftProject, type ReviewDraft } from "./reviewing";
import { type Draft, NO_DRAFT } from "./sending";
import type { SideChats } from "./side";

// Where the user typed or chose something that has not been sent, which loading the page would
// lose: it is all in memory only. Pure, and of the state it is handed alone, so that whoever asks
// can be any screen. What is sent already, or only shown, is no part of it: an app's context
// (`appContexts`), a side chat's answers, a plan opened for feedback (`planRevisions`), whose words
// are the message box's.

/** What of the store's state holds something unsent. A new kind goes here as well. */
export interface UnsentState {
    drafts: Record<number, Draft>;
    recalls: Record<number, Browsing>;
    compactKeeps: Record<number, string>;
    sideChats: SideChats;
    halfAnswers: HalfAnswers;
    queueEdits: QueueEdits;
    newTaskDrafts: Record<string, Draft>;
    commitDrafts: Record<number, string>;
    reviews: Record<number, ReviewComment[]>;
    reviewDrafts: Record<string, ReviewDraft>;
}

/**
 * A place that holds something unsent. Of a session: its message box, what was typed there before
 * a sent message was brought back, its Compact now line, its side chat's box, an answer half
 * given, a waiting message being edited. Of a task: its commit message, the comments on its lines.
 * Of a repository, by its name: its New task box, a review of one of its pull requests.
 */
export type UnsentPlace =
    | {
          kind: "message" | "recalled" | "compact" | "side" | "answer" | "queued";
          sessionId: number;
      }
    | { kind: "commit" | "comments"; taskId: number }
    | { kind: "new-task" | "review"; project: string };

/** Whether a box holds more than white space: words, a file, an image, or a drawing on one. */
function draftHolds({ text, files, images, drawing }: Draft): boolean {
    return written(text) || files.length > 0 || images.length > 0 || drawing !== undefined;
}

/** Whether `text` is more than white space, as each box that sends text alone asks before it does. */
function written(text: string): boolean {
    return text.trim() !== "";
}

/** The keys of `record` whose entry holds something, as `holds` says. */
function holding<T>(record: Record<string | number, T>, holds: (entry: T, key: string) => boolean) {
    return Object.entries(record)
        .filter(([key, entry]) => holds(entry, key))
        .map(([key]) => key);
}

/**
 * Whether going through the messages sent holds something typed before it began that is in no box:
 * only while the box still shows the message brought back, as ↓ brings nothing back after that.
 */
function recallHolds(browsing: Browsing, inBox: Draft): boolean {
    return browsing.at >= 0 && sameDraft(browsing.shown, inBox) && draftHolds(browsing.draft);
}

/** Every place that holds something unsent; none, and the page can be loaded again. */
export function unsentPlaces(state: UnsentState): UnsentPlace[] {
    const ofSession = (kind: Extract<UnsentPlace, { sessionId: number }>["kind"], ids: string[]) =>
        ids.map((id): UnsentPlace => ({ kind, sessionId: Number(id) }));
    const ofTask = (kind: Extract<UnsentPlace, { taskId: number }>["kind"], ids: string[]) =>
        ids.map((id): UnsentPlace => ({ kind, taskId: Number(id) }));
    const { drafts } = state;
    const recalled = holding(state.recalls, (browsing, id) =>
        recallHolds(browsing, drafts[Number(id)] ?? NO_DRAFT),
    );
    const answered = holding(state.halfAnswers, (asked) => Object.values(asked).some(begun));
    const queued = holding(state.queueEdits, (edits) =>
        Object.values(edits).some((edit) => draftHolds(edit.draft)),
    );
    return [
        ...ofSession("message", holding(drafts, draftHolds)),
        ...ofSession("recalled", recalled),
        ...ofSession("compact", holding(state.compactKeeps, written)),
        ...ofSession(
            "side",
            holding(state.sideChats, (chat) => written(chat.draft)),
        ),
        ...ofSession("answer", answered),
        ...ofSession("queued", queued),
        ...ofTask("commit", holding(state.commitDrafts, written)),
        ...ofTask(
            "comments",
            holding(state.reviews, (comments) => comments.length > 0),
        ),
        ...holding(state.newTaskDrafts, draftHolds).map(
            (project): UnsentPlace => ({ kind: "new-task", project }),
        ),
        ...holding(state.reviewDrafts, (draft) => !draftEmpty(draft)).map(
            (key): UnsentPlace => ({ kind: "review", project: draftProject(key) }),
        ),
    ];
}
