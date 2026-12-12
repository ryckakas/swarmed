import { describe, expect, it } from "vitest";
import {
    type SideAnswered,
    type SideChats,
    sideAnswered,
    sideAsked,
    sideChatNew,
    sideDrafted,
    sideKeepable,
    sideKeeping,
    sideLoses,
    sideOpened,
    sideRefused,
    sideTurnsSaid,
} from "./side";

const OPEN: SideChats = { 4: sideChatNew(1) };

/** What the core answers on the sample Claude Code, on Haiku. */
const said = (answer: string) => ({ answer, agent: "claude", model: "haiku" });

const ANSWERED: SideAnswered = { question: "q", answer: "a", agent: "claude", model: null };

describe("side chats", () => {
    it("opens a session's side chat once, keeping one already open as it is", () => {
        const opened = sideOpened({}, 4, 7);
        expect(opened[4]).toEqual({
            turns: [],
            asking: null,
            problem: null,
            draft: "",
            opened: 7,
            keeping: false,
        });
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

    it("takes an answer only into the chat it was asked in, with who answered it", () => {
        const asking = sideAsked(OPEN, 4, "why?");
        const answered = sideAnswered(asking, 4, 1, said("Because."));
        expect(answered[4]?.turns).toEqual([
            { question: "why?", answer: "Because.", agent: "claude", model: "haiku" },
        ]);
        expect(answered[4]?.asking).toBeNull();
        // Closed and opened again meanwhile: the answer belongs to the chat thrown away.
        const reopened = sideAsked({ 4: sideChatNew(2) }, 4, "other");
        expect(sideAnswered(reopened, 4, 1, said("Because."))).toBe(reopened);
        expect(sideAnswered({}, 4, 1, said("Because."))).toEqual({});
        expect(sideAnswered(OPEN, 4, 1, said("nothing was asked"))).toBe(OPEN);
    });

    it("hands the core back only what was asked and answered", () => {
        const turns = [ANSWERED, { ...ANSWERED, question: "q2", model: "opus" }];
        expect(sideTurnsSaid(turns)).toEqual([
            { question: "q", answer: "a" },
            { question: "q2", answer: "a" },
        ]);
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

    it("is kept once something is answered and nothing is being asked or kept", () => {
        const chat = sideChatNew(1);
        expect(sideKeepable(chat)).toBe(false);
        const answered = { ...chat, turns: [ANSWERED] };
        expect(sideKeepable(answered)).toBe(true);
        expect(sideKeepable({ ...answered, asking: "next" })).toBe(false);
        expect(sideKeepable({ ...answered, keeping: true })).toBe(false);
    });

    it("is marked while it is kept, asks nothing meanwhile, and is free again if keeping failed", () => {
        const chats: SideChats = { 4: { ...sideChatNew(1), turns: [ANSWERED], draft: "next?" } };
        const keeping = sideKeeping(chats, 4, 1, true);
        expect(keeping[4]?.keeping).toBe(true);
        // A question asked now would go with the chat once the fork is made.
        expect(sideAsked(keeping, 4, "next?")).toBe(keeping);
        const failed = sideKeeping(keeping, 4, 1, false);
        expect(failed[4]?.keeping).toBe(false);
        expect(sideAsked(failed, 4, "next?")[4]?.asking).toBe("next?");
        // A chat opened again meanwhile is not the one being kept.
        expect(sideKeeping({ 4: sideChatNew(2) }, 4, 1, true)[4]?.keeping).toBe(false);
        expect(sideKeeping({}, 4, 1, true)).toEqual({});
    });

    it("loses something when closed once anything was asked, answered or typed", () => {
        const chat = sideChatNew(1);
        expect(sideLoses(chat)).toBe(false);
        expect(sideLoses({ ...chat, draft: "  " })).toBe(false);
        expect(sideLoses({ ...chat, draft: "why" })).toBe(true);
        expect(sideLoses({ ...chat, asking: "why" })).toBe(true);
        expect(sideLoses({ ...chat, turns: [ANSWERED] })).toBe(true);
    });
});
