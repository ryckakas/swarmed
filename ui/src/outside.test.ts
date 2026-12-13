import { describe, expect, it } from "vitest";
import type { OutsideSession } from "./api/types";
import {
    OPEN_ELSEWHERE,
    outsideCount,
    outsideLine,
    outsideNote,
    outsideReading,
    outsideState,
    outsideTitle,
    takenInSaid,
} from "./outside";

const NOW = 1_800_000_000;

const conversation = (over: Partial<OutsideSession> = {}): OutsideSession => ({
    agent: "claude",
    id: "5f0c2a8e",
    task: "invoice-export",
    title: "Speed up the CSV export",
    first_message: "The CSV export is slow.",
    changed_at: NOW - 25 * 60,
    messages: 8,
    open_elsewhere: false,
    ...over,
});

describe("a conversation started outside Swarmed", () => {
    it("is called by its title, else its first message on one line, else its id", () => {
        expect(outsideTitle(conversation())).toBe("Speed up the CSV export");
        expect(outsideTitle(conversation({ title: null }))).toBe("The CSV export is slow.");
        expect(
            outsideTitle(conversation({ title: "  ", first_message: "Fix\n\n  the  loop" })),
        ).toBe("Fix the loop");
        expect(outsideTitle(conversation({ title: null, first_message: null }))).toBe("5f0c2a8e");
        expect(outsideTitle(conversation({ title: null, first_message: " \n " }))).toBe("5f0c2a8e");
    });

    it("cuts a long first message short", () => {
        const title = outsideTitle(
            conversation({ title: null, first_message: "word ".repeat(60) }),
        );
        expect(title.length).toBeLessThanOrEqual(120);
        expect(title.endsWith("…")).toBe(true);
    });

    it("says its agent by name, its task, when it changed and its count, where known", () => {
        const parts = (over: Partial<OutsideSession>) =>
            outsideLine(conversation(over), NOW).split("\u00a0· ");
        expect(parts({})).toEqual([
            "Claude Code",
            "invoice-export",
            "changed 25 min ago",
            "8 messages",
        ]);
        expect(parts({ messages: 1, changed_at: NOW - 10 })).toEqual([
            "Claude Code",
            "invoice-export",
            "changed just now",
            "1 message",
        ]);
        expect(parts({ agent: "codex", changed_at: null, messages: null })).toEqual([
            "Codex",
            "invoice-export",
        ]);
        expect(parts({ agent: "my-own", messages: null })[0]).toBe("my-own");
    });

    it("can be taken in only where it is not open elsewhere, and says so", () => {
        expect(outsideState(conversation())).toBe("free");
        expect(outsideNote(conversation())).toBeNull();
        expect(outsideState(conversation({ open_elsewhere: true }))).toBe("open");
        expect(outsideNote(conversation({ open_elsewhere: true }))).toBe(OPEN_ELSEWHERE);
        // An ACP agent cannot tell: the user is asked to close it there first.
        const unknown = conversation({ agent: "codex", open_elsewhere: null });
        expect(outsideState(unknown)).toBe("unknown");
        expect(outsideNote(unknown)).toBe(
            "Codex cannot say whether it is still open in a terminal: close it there first.",
        );
    });
});

describe("the list of conversations started outside Swarmed", () => {
    it("counts them", () => {
        expect(outsideCount({ sessions: [], problems: [] })).toBe("0 conversations");
        expect(outsideCount({ sessions: [conversation()], problems: [] })).toBe("1 conversation");
        expect(outsideCount({ sessions: [conversation(), conversation()], problems: ["x"] })).toBe(
            "2 conversations",
        );
    });

    it("says when the agents are asked again, the skeleton saying it the first time", () => {
        const list = { sessions: [], problems: [] };
        expect(outsideReading(list, true)).toBe("Asking again…");
        expect(outsideReading(null, true)).toBeNull();
        expect(outsideReading(list, false)).toBeNull();
        expect(outsideReading(null, false)).toBeNull();
    });

    it("names the agent where a session's transcript says it was taken in", () => {
        expect(takenInSaid("claude")).toBe(
            "Taken in from Claude Code. What stands above was said outside Swarmed; your next message carries it on here.",
        );
        expect(takenInSaid("my-own")).toContain("Taken in from my-own.");
    });
});
