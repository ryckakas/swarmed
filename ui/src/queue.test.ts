import { describe, expect, it } from "vitest";
import {
    changesHeard,
    editsQueued,
    oneMoreHeard,
    queueEditUnchanged,
    queueHeading,
    queuesAnswered,
    withQueueEdit,
} from "./queue";
import { type Draft, NO_DRAFT } from "./sending";

const queue = [
    { id: 1, text: "first" },
    { id: 2, text: "second" },
];

const edit = { draft: { ...NO_DRAFT, text: "first, and more" }, opened: NO_DRAFT };

describe("queueHeading", () => {
    it("says when the waiting messages go", () => {
        expect(queueHeading(queue, true, {})).toBe(
            "2 messages waiting, sent when the agent is done",
        );
        expect(queueHeading(queue.slice(0, 1), false, {})).toBe("1 message waiting");
    });

    it("says the first waits for its edit while it is open", () => {
        expect(queueHeading(queue, true, { 1: edit })).toBe(
            "2 messages waiting, the first sent once you finish editing it",
        );
        // One further back holds nothing up.
        expect(queueHeading(queue, true, { 2: edit })).toBe(
            "2 messages waiting, sent when the agent is done",
        );
    });
});

describe("the edits of waiting messages", () => {
    it("are kept by session and message, and go as each is over", () => {
        const one = withQueueEdit({}, 7, 1, edit);
        // A box that closes after another opened leaves that one open.
        const two = withQueueEdit(one, 7, 2, edit);
        expect(two).toEqual({ 7: { 1: edit, 2: edit } });
        expect(withQueueEdit(two, 7, 1, null)).toEqual({ 7: { 2: edit } });
        expect(withQueueEdit(one, 7, 1, null)).toEqual({});
        expect(withQueueEdit({}, 7, 1, null)).toEqual({});
    });

    it("go with a message that left the queue, and no other", () => {
        const edits = { 7: { 1: edit, 2: edit }, 8: { 1: edit } };
        expect(editsQueued(edits, 7, queue)).toBe(edits);
        expect(editsQueued(edits, 7, queue.slice(1))).toEqual({ 7: { 2: edit }, 8: { 1: edit } });
        expect(editsQueued(edits, 7, [])).toEqual({ 8: { 1: edit } });
        expect(editsQueued(edits, 7, undefined)).toEqual({ 8: { 1: edit } });
    });
});

describe("queueEditUnchanged", () => {
    const opened: Draft = { ...NO_DRAFT, text: "first [Pasted #1: 40 lines]", files: ["/a", "/b"] };
    const edited = (change: Partial<Draft>) =>
        queueEditUnchanged({ draft: { ...opened, ...change }, opened });

    it("is an edit only opened, or whose change was taken back", () => {
        expect(edited({})).toBe(true);
        expect(edited({ text: `${opened.text}\n`, files: ["/a", "/b"] })).toBe(true);
    });

    it("is none whose words, files or images differ, emptied ones included", () => {
        expect(edited({ text: "first" })).toBe(false);
        expect(edited({ text: "" })).toBe(false);
        expect(edited({ files: ["/a"] })).toBe(false);
        expect(edited({ files: ["/b", "/a"] })).toBe(false);
        expect(edited({ files: ["/a", "/b", "/c"] })).toBe(false);
        expect(edited({ images: [{ key: "k" } as unknown as Draft["images"][number]] })).toBe(
            false,
        );
    });
});

describe("an answer about a queue", () => {
    const waiting = { 7: queue };

    it("is taken while no change of the queue was heard since it was asked", () => {
        const answer = { sessionId: 7, messages: [], asked: 2 };
        expect(queuesAnswered(waiting, { 7: 2 }, answer)).toEqual({ 7: [] });
    });

    it("is passed over once a change was heard since, which is as new or newer", () => {
        const answer = { sessionId: 7, messages: queue, asked: 2 };
        const now = { 7: [] };
        expect(queuesAnswered(now, { 7: 3 }, answer)).toBe(now);
    });

    it("counts each session's changes apart, from none", () => {
        expect(changesHeard({}, 7)).toBe(0);
        const heard = oneMoreHeard(oneMoreHeard({ 8: 4 }, 7), 7);
        expect(heard).toEqual({ 7: 2, 8: 4 });
        expect(queuesAnswered({}, heard, { sessionId: 8, messages: queue, asked: 4 })).toEqual({
            8: queue,
        });
    });
});
