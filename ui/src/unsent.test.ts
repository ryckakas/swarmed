import { describe, expect, it } from "vitest";
import type { Project } from "./api/types";
import { CHATS } from "./chats";
import { typeOwn, unanswered } from "./questions";
import type { ReviewComment } from "./review";
import { draftKey, emptyDraft } from "./reviewing";
import { type Draft, NO_DRAFT } from "./sending";
import { sideChatNew } from "./side";
import { useStore } from "./store";
import { type UnsentPlace, type UnsentState, unsentPlaces, unsentWhere } from "./unsent";

const NOTHING: UnsentState = {
    drafts: {},
    recalls: {},
    compactKeeps: {},
    sideChats: {},
    halfAnswers: {},
    queueEdits: {},
    titleDrafts: {},
    newTaskDrafts: {},
    newSessionDrafts: {},
    commitDrafts: {},
    reviews: {},
    reviewDrafts: {},
};

const QUESTIONS = [{ question: "Which?", header: "", options: [], multi: false }];
const ASKED = unanswered(QUESTIONS);
const typed = (text: string): Draft => ({ ...NO_DRAFT, text });
const comment: ReviewComment = { path: "a.ts", line: 3, side: "new", code: "x", text: "Why?" };
const image = { key: "k" } as unknown as Draft["images"][number];

/** Each kind of unsent thing: what holds it, the same emptied, and the place it is in. */
const KINDS: [string, Partial<UnsentState>, Partial<UnsentState>, UnsentPlace][] = [
    [
        "a message",
        { drafts: { 4: typed("half") } },
        { drafts: { 4: typed("  \n") } },
        { kind: "message", sessionId: 4 },
    ],
    [
        "a file in a message box",
        { drafts: { 4: { ...NO_DRAFT, files: ["/a"] } } },
        { drafts: { 4: NO_DRAFT } },
        { kind: "message", sessionId: 4 },
    ],
    [
        "an image in a message box",
        { drafts: { 4: { ...NO_DRAFT, images: [image] } } },
        { drafts: { 4: NO_DRAFT } },
        { kind: "message", sessionId: 4 },
    ],
    [
        "a photo being made for a message",
        { drafts: { 4: { ...NO_DRAFT, making: [{ id: 1 }] } } },
        { drafts: { 4: { ...NO_DRAFT, making: [] } } },
        { kind: "message", sessionId: 4 },
    ],
    [
        "what to keep when compacting",
        { compactKeeps: { 4: "the plan" } },
        { compactKeeps: { 4: " " } },
        { kind: "compact", sessionId: 4 },
    ],
    [
        "a side chat's box",
        { sideChats: { 4: { ...sideChatNew(1), draft: "why" } } },
        { sideChats: { 4: sideChatNew(1) } },
        { kind: "side", sessionId: 4 },
    ],
    [
        "an answer half given",
        { halfAnswers: { 4: { q1: typeOwn(QUESTIONS, ASKED, "this") } } },
        { halfAnswers: { 4: { q1: ASKED } } },
        { kind: "answer", sessionId: 4 },
    ],
    [
        "a waiting message whose edit changed something",
        { queueEdits: { 4: { 7: { draft: typed("next, then"), opened: typed("next") } } } },
        { queueEdits: { 4: { 7: { draft: typed("next"), opened: typed("next") } } } },
        { kind: "queued", sessionId: 4 },
    ],
    [
        "a title being typed",
        { titleDrafts: { 4: { typed: "Fix the login", was: "Fix it" } } },
        { titleDrafts: { 4: { typed: " Fix it ", was: "Fix it" } } },
        { kind: "title", sessionId: 4 },
    ],
    [
        "a commit message",
        { commitDrafts: { 9: "fix: it" } },
        { commitDrafts: { 9: "" } },
        { kind: "commit", taskId: 9 },
    ],
    [
        "a comment on a line",
        { reviews: { 9: [comment] } },
        { reviews: { 9: [] } },
        { kind: "comments", taskId: 9 },
    ],
    [
        "a task not started",
        { newTaskDrafts: { shop: typed("Add VAT") } },
        { newTaskDrafts: { shop: NO_DRAFT } },
        { kind: "new-task", project: "shop" },
    ],
    [
        "a session not started in a task",
        { newSessionDrafts: { 9: typed("Look at it again") } },
        { newSessionDrafts: { 9: NO_DRAFT } },
        { kind: "new-session", taskId: 9 },
    ],
    [
        "a review of a pull request",
        { reviewDrafts: { [draftKey("shop", 12)]: { ...emptyDraft("abc"), summary: "Good" } } },
        { reviewDrafts: { [draftKey("shop", 12)]: emptyDraft("abc") } },
        { kind: "review", project: "shop" },
    ],
];

describe("unsentPlaces", () => {
    it("finds nothing in a window nobody typed in", () => {
        expect(unsentPlaces(NOTHING)).toEqual([]);
    });

    it.each(KINDS)(
        "counts %s, and no longer once it is emptied or as it was",
        (_, held, emptied, place) => {
            expect(unsentPlaces({ ...NOTHING, ...held })).toEqual([place]);
            expect(unsentPlaces({ ...NOTHING, ...emptied })).toEqual([]);
        },
    );

    it("counts a waiting message whose edit emptied it, which saving takes out", () => {
        const queueEdits = { 4: { 7: { draft: typed(""), opened: typed("next") } } };
        expect(unsentPlaces({ ...NOTHING, queueEdits })).toEqual([
            { kind: "queued", sessionId: 4 },
        ]);
    });

    it("counts what was typed before ↑ only while ↓ can bring it back", () => {
        const sent = typed("sent before");
        const browsing = { sent: [sent], at: 0, draft: typed("half"), shown: sent };
        const at = (box: Draft, now = browsing) =>
            unsentPlaces({ ...NOTHING, drafts: { 4: box }, recalls: { 4: now } }).map(
                ({ kind }) => kind,
            );
        expect(at(sent)).toEqual(["message", "recalled"]);
        // Typed over, sent or emptied, nothing brings it back.
        expect(at(typed("sent before, changed"))).toEqual(["message"]);
        expect(at(NO_DRAFT)).toEqual([]);
        // Back in the box, it is the box's.
        expect(at(typed("half"), { ...browsing, at: -1, shown: typed("half") })).toEqual([
            "message",
        ]);
    });

    it("counts a comment from its first letter, and no longer once it is emptied or sent", () => {
        const { comment: write, takeReview } = useStore.getState();
        const places = () => unsentPlaces(useStore.getState());
        write(9, { ...comment, text: "W" });
        expect(places()).toEqual([{ kind: "comments", taskId: 9 }]);
        write(9, { ...comment, text: "" });
        expect(places()).toEqual([]);
        write(9, comment);
        expect(takeReview(9)).toEqual([comment]);
        expect(places()).toEqual([]);
        // Sent once: a second press finds nothing.
        expect(takeReview(9)).toEqual([]);
    });

    it("names every place, whichever session or task it is of", () => {
        const places = unsentPlaces({
            ...NOTHING,
            drafts: { 4: typed("one"), 5: typed("two") },
            reviews: { 9: [comment] },
        });
        expect(places).toEqual([
            { kind: "message", sessionId: 4 },
            { kind: "message", sessionId: 5 },
            { kind: "comments", taskId: 9 },
        ]);
    });
});

describe("unsentWhere", () => {
    /** A repository or the chats, its sessions by id and title in one task. */
    const project = (name: string, id: number, task: string, titles: Record<number, string>) => ({
        name,
        chats: name === CHATS,
        tasks: [
            {
                id,
                name: task,
                sessions: Object.entries(titles).map(([one, title]) => ({
                    id: Number(one),
                    title,
                })),
            },
        ],
    });
    const PROJECTS = [
        project(CHATS, 1, "chat-1", { 3: "What is a monad" }),
        project("shop", 9, "vat", { 4: "Fix the login", 5: "Tidy the docs", 6: "", 7: " " }),
    ] as unknown as Project[];
    const message = (sessionId: number): UnsentPlace => ({ kind: "message", sessionId });
    const where = (...places: UnsentPlace[]) => unsentWhere(places, PROJECTS);

    it("names a session and a task by their title, and a repository by its name", () => {
        expect(where(message(3))).toBe("“What is a monad”");
        expect(where({ kind: "commit", taskId: 9 })).toBe("“vat”");
        expect(where({ kind: "new-task", project: "shop" })).toBe("“shop”");
    });

    it("names each once, whatever it holds", () => {
        expect(where(message(4), { kind: "answer", sessionId: 4 }, message(5))).toBe(
            "“Fix the login” and “Tidy the docs”",
        );
    });

    it("names two at most, and counts the rest", () => {
        const two = [message(4), message(5)];
        expect(where(...two, message(3))).toBe("“Fix the login”, “Tidy the docs” and 1 more");
        expect(where(...two, message(3), { kind: "comments", taskId: 9 })).toBe(
            "“Fix the login”, “Tidy the docs” and 2 more",
        );
    });

    it("counts one with no title, and names nothing where none has one", () => {
        const closed = message(99);
        const chats: UnsentPlace = { kind: "new-task", project: CHATS };
        expect(where(message(6), message(4), closed)).toBe("“Fix the login” and 2 more");
        expect(where(message(6), message(7), closed, chats)).toBeNull();
        expect(where({ kind: "commit", taskId: 99 }, { kind: "comments", taskId: 1 })).toBeNull();
        expect(where()).toBeNull();
    });

    it("cuts a long title, between characters", () => {
        const titled = (title: string) =>
            unsentWhere([message(4)], [
                project("shop", 9, "vat", { 4: title }),
            ] as unknown as Project[]);
        expect(titled("a".repeat(40))).toBe(`“${"a".repeat(40)}”`);
        expect(titled("a".repeat(41))).toBe(`“${"a".repeat(39)}…”`);
        expect(titled("🙂".repeat(41))).toBe(`“${"🙂".repeat(39)}…”`);
    });
});
