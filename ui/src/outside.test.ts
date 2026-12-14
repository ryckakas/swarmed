import { describe, expect, it } from "vitest";
import type { Goes, OutsideSession, OutsideSessions } from "./api/types";
import {
    anyIntoNewTask,
    goesSaid,
    intoNewTask,
    isCopy,
    NO_OUTSIDE,
    NO_OUTSIDE_ANYWHERE,
    noOutsideSaid,
    OPEN_COPIED,
    OPEN_ELSEWHERE,
    outsideCount,
    outsideHeading,
    outsideKey,
    outsideLead,
    outsideLine,
    outsideNote,
    outsideReading,
    outsideState,
    outsideTitle,
    scopeKey,
    scopeProject,
    takeInTitle,
    takenInSaid,
    takenInto,
    withOlder,
} from "./outside";

const NOW = 1_800_000_000;

const MOVED: Goes = { kind: "task", project: "storefront", task: "invoice-export" };
const NEW_TASK: Goes = { kind: "new_task", project: "storefront" };
const IN_TASK: Goes = { kind: "in_task", project: "storefront", task: "invoice-export" };
const NEW_REPOSITORY: Goes = { kind: "new_repository", repository: "/Users/you/code/recipe-box" };
const CHAT: Goes = { kind: "chat" };

const conversation = (over: Partial<OutsideSession> = {}): OutsideSession => ({
    agent: "claude",
    id: "5f0c2a8e",
    title: "Speed up the CSV export",
    first_message: "The CSV export is slow.",
    changed_at: NOW - 25 * 60,
    messages: 8,
    open_elsewhere: false,
    folder: "/Users/you/swarmed/storefront/invoice-export",
    goes: MOVED,
    ...over,
});

const list = (over: Partial<OutsideSessions> = {}): OutsideSessions => ({
    sessions: [],
    problems: [],
    older: null,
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

    it("says its agent by name, when it changed and its count, where known", () => {
        const parts = (over: Partial<OutsideSession>) =>
            outsideLine(conversation(over), NOW).split(" · ");
        expect(parts({})).toEqual(["Claude Code", "changed 25 min ago", "8 messages"]);
        expect(parts({ messages: 1, changed_at: NOW - 10 })).toEqual([
            "Claude Code",
            "changed just now",
            "1 message",
        ]);
        expect(parts({ agent: "codex", changed_at: null, messages: null })).toEqual(["Codex"]);
        expect(parts({ agent: "my-own", messages: null })[0]).toBe("my-own");
    });

    it("says where it goes, by the folder it ran in", () => {
        expect(goesSaid(MOVED)).toBe("moves into invoice-export");
        expect(goesSaid(IN_TASK)).toBe("a copy into invoice-export");
        expect(goesSaid(NEW_TASK)).toBe("a copy into a new task of storefront");
        expect(goesSaid(NEW_REPOSITORY)).toBe(
            "a copy into a new task, adding the repository at /Users/you/code/recipe-box",
        );
        expect(goesSaid(CHAT)).toBe("a copy into a new chat");
    });

    it("is moved only from a task's worktree, and copied into a new task where it makes one", () => {
        expect(isCopy(MOVED)).toBe(false);
        expect([IN_TASK, NEW_TASK, NEW_REPOSITORY, CHAT].every(isCopy)).toBe(true);
        expect([MOVED, IN_TASK, CHAT].some(intoNewTask)).toBe(false);
        expect([NEW_TASK, NEW_REPOSITORY].every(intoNewTask)).toBe(true);
        expect(anyIntoNewTask([{ goes: MOVED }, { goes: CHAT }])).toBe(false);
        expect(anyIntoNewTask([{ goes: MOVED }, { goes: NEW_REPOSITORY }])).toBe(true);
        expect(anyIntoNewTask([])).toBe(false);
    });

    it("names where it goes to the core, which refuses it should it go elsewhere", () => {
        expect(takenInto(MOVED)).toEqual({ project: "storefront", task: "invoice-export" });
        expect(takenInto(IN_TASK)).toEqual({ project: "storefront", task: "invoice-export" });
        expect(takenInto(NEW_TASK)).toEqual({ project: "storefront", task: null });
        expect(takenInto(NEW_REPOSITORY)).toEqual({ project: null, task: null });
        expect(takenInto(CHAT)).toEqual({ project: null, task: null });
    });

    it("is moved in only where it is not open elsewhere, and says so", () => {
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

    it("is copied while it is open in a terminal, and says it stays open there", () => {
        const open = conversation({ goes: NEW_TASK, open_elsewhere: true });
        expect(outsideNote(open)).toBe(OPEN_COPIED);
        expect(outsideNote(conversation({ goes: NEW_TASK }))).toBeNull();
        expect(outsideNote(conversation({ goes: CHAT, open_elsewhere: null }))).toBeNull();
    });

    it("says on Take in what will happen, with the changes as chosen", () => {
        expect(takeInTitle(conversation(), "copied")).toBe(
            "Moves it into invoice-export as a session, which carries it on there",
        );
        expect(takeInTitle(conversation({ open_elsewhere: true }), "copied")).toBe(
            "Moves it into invoice-export as a session, which carries it on there, once it is no longer open in a terminal",
        );
        const checkout = conversation({ goes: NEW_TASK, folder: "/Users/you/code/storefront" });
        expect(takeInTitle(checkout, "copied")).toBe(
            "Carries a copy of it on in a new task of storefront, branched where /Users/you/code/storefront is, with the folder's uncommitted changes. The one in the terminal stays as it was.",
        );
        expect(takeInTitle(checkout, "left_out")).toContain(
            "without the folder's uncommitted changes",
        );
        const added = conversation({ goes: NEW_REPOSITORY, folder: "/Users/you/code/recipe-box" });
        expect(takeInTitle(added, "left_out")).toBe(
            "Adds the repository at /Users/you/code/recipe-box, and carries a copy of it on in a new task of it, branched where /Users/you/code/recipe-box is, without the folder's uncommitted changes. The one in the terminal stays as it was.",
        );
        expect(takeInTitle(conversation({ goes: IN_TASK }), "copied")).toBe(
            "Carries a copy of it on in invoice-export, where its work is already. The one in the terminal stays as it was.",
        );
        expect(takeInTitle(conversation({ goes: CHAT, folder: "/Users/you" }), "copied")).toBe(
            "Carries a copy of it on in a new chat, as /Users/you is in no repository. The one in the terminal stays as it was.",
        );
    });

    it("is known by its agent and id, as two agents may give the same id", () => {
        expect(outsideKey(conversation())).toBe("claude/5f0c2a8e");
        expect(outsideKey(conversation({ agent: "codex" }))).not.toBe(outsideKey(conversation()));
    });
});

describe("the list of conversations started outside Swarmed", () => {
    it("is a repository's or the whole machine's, and says which", () => {
        const repository = { project: "storefront" };
        const everywhere = { everywhere: true as const };
        expect(scopeProject(repository)).toBe("storefront");
        expect(scopeProject(everywhere)).toBeNull();
        expect(scopeKey(repository)).not.toBe(scopeKey(everywhere));
        expect(outsideHeading(repository)).toBe("From a terminal, in storefront");
        expect(outsideHeading(everywhere)).toBe("From a terminal, on this machine");
        expect(outsideLead(repository)).toContain("in any folder of storefront");
        expect(outsideLead(everywhere)).toContain("every folder on this machine");
        expect(noOutsideSaid(repository)).toBe(NO_OUTSIDE);
        expect(noOutsideSaid(everywhere)).toBe(NO_OUTSIDE_ANYWHERE);
    });

    it("counts them, with a + while older ones are left to read", () => {
        expect(outsideCount(list())).toBe("0 conversations");
        expect(outsideCount(list({ sessions: [conversation()] }))).toBe("1 conversation");
        expect(
            outsideCount(list({ sessions: [conversation(), conversation()], problems: ["x"] })),
        ).toBe("2 conversations");
        const older = { changed_at: NOW - 3600, id: "a" };
        expect(outsideCount(list({ sessions: [conversation()], older }))).toBe("1+ conversations");
    });

    it("says when the agents are asked again, the skeleton saying it the first time", () => {
        expect(outsideReading(list(), true)).toBe("Asking again…");
        expect(outsideReading(null, true)).toBeNull();
        expect(outsideReading(list(), false)).toBeNull();
        expect(outsideReading(null, false)).toBeNull();
    });

    it("takes an older page after it, each conversation and problem once", () => {
        const first = list({
            sessions: [conversation({ id: "a" }), conversation({ id: "b" })],
            problems: ["Codex: it did not answer in time"],
            older: { changed_at: NOW - 60, id: "b" },
        });
        const page = list({
            sessions: [conversation({ id: "b" }), conversation({ id: "c" })],
            problems: ["Codex: it did not answer in time", "1 folder could not be asked of git"],
            older: null,
        });
        const both = withOlder(first, page);
        expect(both.sessions.map((one) => one.id)).toEqual(["a", "b", "c"]);
        expect(both.problems).toEqual([
            "Codex: it did not answer in time",
            "1 folder could not be asked of git",
        ]);
        expect(both.older).toBeNull();
        const more = { changed_at: NOW - 7200, id: "c" };
        expect(withOlder(first, { ...page, older: more }).older).toEqual(more);
    });
});

describe("a session's transcript where a conversation was taken in", () => {
    it("names the agent of a conversation moved in", () => {
        expect(takenInSaid("claude", null)).toBe(
            "Taken in from Claude Code. What stands above was said outside Swarmed; your next message carries it on here.",
        );
        expect(takenInSaid("my-own", null)).toContain("Taken in from my-own.");
    });

    it("names the folder of a conversation copied, which stays as it was there", () => {
        expect(takenInSaid("claude", "/Users/you/code/storefront")).toBe(
            "Taken in from Claude Code as a copy of the conversation in /Users/you/code/storefront; the one there stays as it was. What stands above was said outside Swarmed; your next message carries it on here.",
        );
    });
});
