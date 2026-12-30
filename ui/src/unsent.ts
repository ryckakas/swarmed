import type { Project } from "./api/types";
import { isChats, placesOf } from "./chats";
import { namesSaid } from "./groups";
import type { HalfAnswers } from "./pending";
import { begun } from "./questions";
import { type QueueEdits, queueEditUnchanged } from "./queue";
import { type Browsing, sameDraft } from "./recall";
import type { ReviewComment } from "./review";
import { draftEmpty, draftProject, type ReviewDraft } from "./reviewing";
import { type Draft, isEmpty, NO_DRAFT } from "./sending";
import type { SideChats } from "./side";
import { type TitleDraft, titleUnchanged } from "./titles";
import { findSession } from "./tree";

// Where the user typed or chose something that has not been sent, which loading the page would
// lose: it is all in memory only, but for the text that the phone app keeps (`unsentWaits.ts` tells
// that apart). And what those places are called, for the line that says so.
// Pure, and of the state it is handed alone, so that whoever asks can be any screen. What is sent
// already, or only shown, is no part of it: an app's context (`appContexts`), a side chat's
// answers, a plan opened for feedback (`planRevisions`), whose words are the message box's.

/** What of the store's state holds something unsent. A new kind goes here as well. */
export interface UnsentState {
    drafts: Record<number, Draft>;
    recalls: Record<number, Browsing>;
    compactKeeps: Record<number, string>;
    sideChats: SideChats;
    halfAnswers: HalfAnswers;
    queueEdits: QueueEdits;
    titleDrafts: Record<number, TitleDraft>;
    newTaskDrafts: Record<string, Draft>;
    newSessionDrafts: Record<number, Draft>;
    commitDrafts: Record<number, string>;
    reviews: Record<number, ReviewComment[]>;
    reviewDrafts: Record<string, ReviewDraft>;
}

/**
 * A place that holds something unsent. Of a session: its message box, what was typed there before
 * a sent message was brought back, its Compact now line, its side chat's box, an answer half
 * given, a waiting message whose edit changed something, another title. Of a task: its commit
 * message, the comments on its lines, the box for a new session in it. Of a repository, by its
 * name: its New task box, a review of one of its pull requests.
 */
export type UnsentPlace =
    | {
          kind: "message" | "recalled" | "compact" | "side" | "answer" | "queued" | "title";
          sessionId: number;
      }
    | { kind: "commit" | "comments" | "new-session"; taskId: number }
    | { kind: "new-task" | "review"; project: string };

/**
 * Whether a box holds more than white space: words, a file, an image, a drawing on one, or a photo
 * that is still being made.
 */
function draftHolds(draft: Draft): boolean {
    return !isEmpty({ ...draft, text: draft.text.trim() });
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
        Object.values(edits).some((edit) => !queueEditUnchanged(edit)),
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
        ...ofSession(
            "title",
            holding(state.titleDrafts, (draft) => !titleUnchanged(draft)),
        ),
        ...ofTask("commit", holding(state.commitDrafts, written)),
        ...ofTask(
            "comments",
            holding(state.reviews, (comments) => comments.length > 0),
        ),
        ...ofTask("new-session", holding(state.newSessionDrafts, draftHolds)),
        ...holding(state.newTaskDrafts, draftHolds).map(
            (project): UnsentPlace => ({ kind: "new-task", project }),
        ),
        ...holding(state.reviewDrafts, (draft) => !draftEmpty(draft)).map(
            (key): UnsentPlace => ({ kind: "review", project: draftProject(key) }),
        ),
    ];
}

/** How many places are named; the others are only counted. */
const NAMED = 2;

/** How long a title may be where a place is named by it. */
const TITLE_CHARS = 40;

/** `title`, cut short if long. By whole characters, as a title can hold an emoji. */
function shortened(title: string): string {
    const characters = Array.from(title);
    if (characters.length <= TITLE_CHARS) {
        return title;
    }
    const start = characters.slice(0, TITLE_CHARS - 1).join("");
    return `${start.trimEnd()}…`;
}

/**
 * What the session, the task or the repository of `place` is called in the window; empty for one
 * with no title yet or no longer listed, and for the chats, whose name is the core's own.
 */
function titleOf(place: UnsentPlace, projects: Project[]): string {
    if ("sessionId" in place) {
        return findSession(projects, place.sessionId)?.title.trim() ?? "";
    }
    if ("taskId" in place) {
        const tasks = placesOf(projects).flatMap((project) => project.tasks);
        return tasks.find((task) => task.id === place.taskId)?.name ?? "";
    }
    return isChats(place.project) ? "" : place.project;
}

/**
 * Where `places` are, in words: “Fix the login”, “Tidy the docs” and 2 more. Each title is named
 * once, whatever its session, task or repository holds, and one without a title is only counted.
 * `null` where none has one: there is then nothing to name.
 */
export function unsentWhere(places: UnsentPlace[], projects: Project[]): string | null {
    const titles = new Map(
        places.map((place): [string, string] => {
            const title = titleOf(place, projects);
            const { kind: _kind, ...home } = place;
            return [title || JSON.stringify(home), title];
        }),
    );
    const named = Array.from(titles.values())
        .filter((title) => title !== "")
        .slice(0, NAMED)
        .map((title) => `“${shortened(title)}”`);
    if (named.length === 0) {
        return null;
    }
    const more = titles.size - named.length;
    return namesSaid(more === 0 ? named : [...named, `${more} more`]);
}
