import { describe, expect, it } from "vitest";
import {
    type SideChats,
    sideAnswered,
    sideAsked,
    sideChatNew,
    sideDrafted,
    sideKeepable,
    sideLoses,
    sideOpened,
    sideRefused,
} from "./side";

const OPEN: SideChats = { 4: sideChatNew(1) };

describe("side chats", () => {
    it("opens a session's side chat once, keeping one already open as it is", () => {
        const opened = sideOpened({}, 4, 7);
        expect(opened[4]).toEqual({ turns: [], asking: null, problem: null, draft: "", opened: 7 });
        const typed = sideDrafted(opened, 4, "why?");
        expect(sideOpened(typed, 4, 8)).toBe(typed);
    });

    it("asks one question at a time, with words, emptying the box", () => {
        const typed = sideDrafted(OPEN, 4, "why the cache?");
        const asking = sideAsked(typed, 4, "  why the cache?  ");
        expect(asking[4]).toMatchObject({ asking: "why the cache?", draft: "" });
        expect(sideAsked(asking, 4, "and then?")).toBe(asking);
        expect(sideAsked(OPEN, 4, "   ")).toBe(OPEN);
        expect(sideAsked(OPEN, 5, "not open")).toBe(OPEN);
    });

    it("takes an answer only into the chat it was asked in", () => {
        const asking = sideAsked(OPEN, 4, "why?");
        const answered = sideAnswered(asking, 4, 1, "Because.");
        expect(answered[4]?.turns).toEqual([{ question: "why?", answer: "Because." }]);
        expect(answered[4]?.asking).toBeNull();
        // Closed and opened again meanwhile: the answer belongs to the chat thrown away.
        const reopened = sideAsked({ 4: sideChatNew(2) }, 4, "other");
        expect(sideAnswered(reopened, 4, 1, "Because.")).toBe(reopened);
        expect(sideAnswered({}, 4, 1, "Because.")).toEqual({});
        expect(sideAnswered(OPEN, 4, 1, "nothing was asked")).toBe(OPEN);
    });

    it("says why a question was not answered, and puts it back to ask again", () => {
        const asking = sideAsked(OPEN, 4, "why?");
        const refused = sideRefused(asking, 4, 1, "no answer came back");
        expect(refused[4]).toMatchObject({ asking: null, problem: "no answer came back" });
        expect(refused[4]?.draft).toBe("why?");
        // Words typed meanwhile are the user's, and stay.
        const typed = sideDrafted(asking, 4, "and the queue?");
        expect(sideRefused(typed, 4, 1, "no")[4]?.draft).toBe("and the queue?");
        // A question asked again clears what was said of the last one.
        expect(sideAsked(refused, 4, "why?")[4]?.problem).toBeNull();
        expect(sideRefused(sideAsked({ 4: sideChatNew(2) }, 4, "x"), 4, 1, "no")[4]?.problem).toBe(
            null,
        );
    });

    it("keeps a draft only for a chat that is open", () => {
        expect(sideDrafted(OPEN, 4, "half a")[4]?.draft).toBe("half a");
        expect(sideDrafted(OPEN, 5, "half a")).toBe(OPEN);
    });

    it("is kept once something is answered and nothing is being asked", () => {
        const chat = sideChatNew(1);
        expect(sideKeepable(chat)).toBe(false);
        const answered = { ...chat, turns: [{ question: "q", answer: "a" }] };
        expect(sideKeepable(answered)).toBe(true);
        expect(sideKeepable({ ...answered, asking: "next" })).toBe(false);
    });

    it("loses something when closed once anything was asked, answered or typed", () => {
        const chat = sideChatNew(1);
        expect(sideLoses(chat)).toBe(false);
        expect(sideLoses({ ...chat, draft: "  " })).toBe(false);
        expect(sideLoses({ ...chat, draft: "why" })).toBe(true);
        expect(sideLoses({ ...chat, asking: "why" })).toBe(true);
        expect(sideLoses({ ...chat, turns: [{ question: "q", answer: "a" }] })).toBe(true);
    });
});
