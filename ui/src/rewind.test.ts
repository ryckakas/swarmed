import { describe, expect, it } from "vitest";
import type { AgentEvent } from "./api/types";
import { expandTokens } from "./pastes";
import {
    commitsSaid,
    commitsStaySaid,
    draftOf,
    droppedRanges,
    filesSaid,
    linesChanged,
    messageNamed,
    messageSent,
    messageTyped,
    messageWords,
    resumesSaid,
    rewindChoices,
    rewoundSaid,
    toolsSaid,
    turnsCounted,
    turnsGoing,
    withEdited,
    worktreesSaid,
} from "./rewind";
import { NO_DRAFT } from "./sending";
import { wordsFor } from "./wording";

const user = (text: string): AgentEvent => ({ type: "user_message", text });
const rewound = (to: number): AgentEvent => ({ type: "rewound", to });

describe("taking a session back", () => {
    it("drops from the message gone back to before up to the rewind, as the core does", () => {
        const events = [user("one"), user("two"), rewound(1), user("three"), rewound(9)];
        // A rewind to a message never sent drops nothing.
        expect(droppedRanges(events)).toEqual([[1, 2]]);
    });

    it("offers the user's messages still in the conversation, the latest first", () => {
        const peer = user(
            'Message from session 4 ("other"), another agent session of the same user:\n\nhi',
        );
        const events = [user("one"), peer, user("two"), rewound(2), user("three")];
        expect(rewindChoices(events)).toEqual([
            { number: 3, text: "three" },
            { number: 0, text: "one" },
        ]);
    });

    it("puts a message back as it was typed, its files apart", () => {
        const sent = "Look at this\n\nAttached files:\n- /tmp/a.png";
        expect(messageSent([user("zero"), user(sent)], 1)).toBe(sent);
        expect(messageSent([user("zero")], 3)).toBeNull();
        expect(draftOf(sent)).toEqual({ text: "Look at this", files: ["/tmp/a.png"], images: [] });
        expect(messageWords(sent)).toBe("Look at this");
    });

    it("loses nothing already typed in the box", () => {
        const message = { text: "edit me", files: ["/a"], images: [] };
        expect(withEdited(NO_DRAFT, message)).toEqual(message);
        const typed = { text: "half a thought", files: ["/a", "/b"], images: [] };
        expect(withEdited(typed, message)).toEqual({
            text: "edit me\n\nhalf a thought",
            files: ["/a", "/b"],
            images: [],
        });
    });

    it("says where it went back to, by the message's start, and what of the files", () => {
        expect(messageNamed(`\n${"a".repeat(80)}\nmore`)).toBe(`${"a".repeat(59)}…`);
        expect(rewoundSaid("Fix it", false, false)).toBe("Taken back to before “Fix it”.");
        expect(rewoundSaid("Fix it", true, false)).toBe(
            "Taken back, files too, to before “Fix it”.",
        );
        expect(rewoundSaid("", true, true)).toBe(
            "Taken back to before the message. The files were put back since.",
        );
        expect(commitsSaid(0)).toBeNull();
        expect(commitsSaid(null)).toBeNull();
        expect(commitsSaid(1)).toBe(
            "1 commit made since stays on the branch: only the files went back.",
        );
        expect(commitsSaid(3)).toContain("3 commits made since stay");
        const colony = {
            commit: "seal",
            commits: "seals",
            branch: "strain",
            branches: "strains",
            repository: "colony",
        };
        expect(commitsSaid(2, colony)).toBe(
            "2 seals made since stay on the strain: only the files went back.",
        );
    });

    it("says a group task's commits stay each on its own repository's branch", () => {
        const plain = {
            commit: "commit",
            commits: "commits",
            branch: "branch",
            branches: "branches",
            repository: "repository",
        };
        expect(commitsSaid(2, plain, true)).toBe(
            "2 commits made since stay on their branches: only the files went back.",
        );
        expect(commitsSaid(1, plain, true)).toBe(
            "1 commit made since stays on its repository's branch: only the files went back.",
        );
        expect(commitsSaid(0, plain, true)).toBeNull();
        expect(commitsStaySaid(plain, false)).toBe(
            "Any commit stays on the branch: only the files go back.",
        );
        expect(commitsStaySaid(plain, true)).toBe(
            "Any commit stays on its repository's branch: only the files go back.",
        );
    });

    it("names the worktree the files go back in, or each repository's for a group task", () => {
        const plain = wordsFor("plain").terms;
        expect(worktreesSaid(plain, false)).toEqual({
            goesBack: "the worktree",
            outside: "the worktree",
        });
        expect(worktreesSaid(plain, true)).toEqual({
            goesBack: "each repository's worktree",
            outside: "the repositories' worktrees",
        });
        const colony = wordsFor("colony").terms;
        expect(worktreesSaid(colony, true)).toEqual({
            goesBack: "each colony's cell",
            outside: "the colonies' cells",
        });
    });
});

describe("what a rewind takes back", () => {
    const tool = (id: string): AgentEvent => ({ type: "tool_use", id, name: "Bash", input: {} });

    it("lists the turns from the message on, each with its tool calls", () => {
        const events = [user("one"), tool("a"), user("two"), tool("b"), tool("c"), user("three")];
        expect(turnsGoing(events, 1, false)).toEqual([
            { message: 1, tools: 2, running: false },
            { message: 2, tools: 0, running: false },
        ]);
        // The last is under way while the session works.
        expect(turnsGoing(events, 2, true)).toEqual([{ message: 2, tools: 0, running: true }]);
    });

    it("leaves out what an earlier rewind dropped already", () => {
        const events = [user("one"), user("two"), tool("x"), rewound(1), user("three"), tool("y")];
        expect(turnsGoing(events, 0, false)).toEqual([
            { message: 0, tools: 0, running: false },
            { message: 2, tools: 1, running: false },
        ]);
    });

    it("counts tool calls and lines in words and sums", () => {
        expect(toolsSaid(0)).toBe("No tool calls");
        expect(toolsSaid(1)).toBe("1 tool call");
        expect(toolsSaid(4)).toBe("4 tool calls");
        const changes = {
            files: [
                { path: "a", kind: "modified" as const, added: 3, removed: 40 },
                { path: "b.png", kind: "added" as const, added: null, removed: null },
                { path: "c", kind: "deleted" as const, added: 0, removed: 3 },
            ],
            skipped: [],
            ended: true,
        };
        expect(linesChanged(changes)).toEqual({ added: 3, removed: 43 });
    });

    it("quotes the whole message as typed, its files apart", () => {
        const long =
            "First line\nsecond line, which is long enough to be cut where it is only named";
        expect(messageTyped([user(long)], 0)).toBe(long);
        expect(messageTyped([], 0)).toBe("");
    });

    it("shows a message's pastes as tokens without keeping them for the box", () => {
        const sent = "Read this:\n<pasted_text_4>\none\ntwo\nthree\n</pasted_text_4>\nthanks";
        const shown = "Read this:\n[Pasted text #4 +3 lines]\nthanks";
        // Drawn again and again, as each event redraws the dialog, it says the same.
        expect(messageTyped([user(sent)], 0)).toBe(shown);
        expect(messageTyped([user(sent)], 0)).toBe(shown);
        // The window's own store of pastes knows nothing of it.
        expect(expandTokens(shown)).toBe(shown);
    });

    it("says what taking the files back does, and when nothing differs", () => {
        expect(filesSaid(0)).toBe("No file differs from how it was before this message.");
        expect(filesSaid(1)).toBe("With the files: 1 file goes back.");
        expect(filesSaid(4)).toBe("With the files: 4 files go back.");
    });
});

describe("what a rewind says", () => {
    it("counts the turns that no longer count in the style's words", () => {
        expect(turnsCounted(3, "molt", "Molts")).toBe("3 molts");
        expect(turnsCounted(1, "turn", "Turns")).toBe("1 turn");
    });

    it("says whether the agent resumes its own conversation or starts a new one", () => {
        expect(resumesSaid(true, "species")).toBe(
            "The species resumes its own conversation just before it.",
        );
        expect(resumesSaid(false, "agent")).toBe(
            "The agent starts a new conversation and is told what was said up to it.",
        );
    });
});
