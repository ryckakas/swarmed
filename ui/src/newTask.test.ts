import { describe, expect, it } from "vitest";
import type { Issue, IssueList, Template } from "./api/types";
import {
    chipText,
    issuesCard,
    issuesNote,
    LISTED,
    newTaskKeys,
    PROMPTS_SHOWN,
    promptsShown,
    renamedMoveBy,
    withChosenPrompt,
} from "./newTask";
import { firstPlaceholder } from "./slash";
import { wordsFor } from "./wording";

const template = (name: string, text: string, label = ""): Template => ({ name, label, text });
const TEMPLATES = [
    template("explain", "Explain how {{what}} works."),
    template("review", "Review the changes for bugs."),
];

describe("promptsShown", () => {
    const many = Array.from({ length: PROMPTS_SHOWN + 2 }, (_, at) => template(`p${at}`, "x"));

    it("shows the first few, and says how many more there are", () => {
        const { shown, more } = promptsShown(many, false);
        expect(shown).toHaveLength(PROMPTS_SHOWN);
        expect(more).toBe(2);
    });

    it("shows every one once asked to", () => {
        expect(promptsShown(many, true)).toEqual({ shown: many, more: 0 });
        expect(promptsShown(TEMPLATES, false)).toEqual({ shown: TEMPLATES, more: 0 });
    });
});

describe("chipText", () => {
    it("says the label, or the name after a slash when there is none", () => {
        expect(chipText(template("review", "x", "Review this strain"))).toBe("Review this strain");
        expect(chipText(template("review", "x"))).toBe("/review");
        expect(chipText(template("review", "x", "   "))).toBe("/review");
    });
});

describe("renamedMoveBy", () => {
    const names = (...all: string[]) => all.map((name) => template(name, "x"));

    it("moves a renamed prompt back to where it stood", () => {
        const before = names("a", "b", "c");
        expect(renamedMoveBy(before, names("a", "c", "bee"), "b", "bee")).toBe(-1);
        expect(renamedMoveBy(before, names("b", "c", "ay"), "a", "ay")).toBe(-2);
    });

    it("leaves one that was last, or new, where it is", () => {
        expect(renamedMoveBy(names("a", "b"), names("a", "bee"), "b", "bee")).toBe(0);
        expect(renamedMoveBy(names("a"), names("a", "b"), "missing", "b")).toBe(0);
    });
});

describe("withChosenPrompt", () => {
    const review = "Review the changes for bugs.";

    it("puts the prompt into an empty box", () => {
        expect(withChosenPrompt("  ", TEMPLATES, review)).toBe(review);
    });

    it("takes the place of another saved prompt left as it was put in", () => {
        expect(withChosenPrompt("Explain how {{what}} works.", TEMPLATES, review)).toBe(review);
    });

    it("changes the prompt a chip put in before, keeping what stands under it", () => {
        const before = withChosenPrompt(
            "only the export",
            TEMPLATES,
            "Explain how {{what}} works.",
        );
        expect(withChosenPrompt(before, TEMPLATES, review)).toBe(`${review}\n\nonly the export`);
    });

    it("keeps what the user typed, under the prompt", () => {
        expect(withChosenPrompt("only the export", TEMPLATES, review)).toBe(
            `${review}\n\nonly the export`,
        );
    });

    it("keeps the prompt's place to fill in where the prompt puts it", () => {
        const text = "Explain how {{what}} works.";
        const box = withChosenPrompt("typed", TEMPLATES, text);
        expect(firstPlaceholder(box)).toEqual(firstPlaceholder(text));
    });
});

describe("newTaskKeys", () => {
    it("lists sending, starting later, a new line, search and the palette, with the table's keys", () => {
        expect(newTaskKeys(wordsFor("colony"), false)).toEqual([
            { keys: ["↩"], does: "new brood" },
            { keys: ["⌘⌥↩"], does: "start later" },
            { keys: ["⇧↩"], does: "new line" },
            { keys: ["⌘⇧F"], does: "search what was said, in any spawn" },
            { keys: ["⌘K"], does: "go to or run anything" },
        ]);
    });

    it("says sending starts a chat where there is no repository, which never starts later", () => {
        const chat = newTaskKeys(wordsFor("plain"), true);
        expect(chat[0]?.does).toBe("new chat");
        expect(chat.map((hint) => hint.does)).not.toContain("start later");
        expect(newTaskKeys(wordsFor("plain"), false)[0]?.does).toBe("new task");
    });
});

describe("issuesCard", () => {
    const issue = (number: number): Issue => ({
        number,
        title: `Issue ${number}`,
        state: "open",
        url: `https://github.com/o/r/issues/${number}`,
        labels: [],
        assignees: [],
        author: "sam",
        updated_at: "2026-11-24T12:00:00Z",
        assigned_to_me: false,
        opened_by_me: false,
        comment_count: null,
    });
    const list = (issues: Issue[], unavailable: string | null = null): IssueList => ({
        issues,
        unavailable,
        total: unavailable === null ? issues.length : null,
    });
    const read = (answer: IssueList) => issuesCard({ project: "shop", list: answer });

    it("is loading until GitHub answers, and says nothing in place of its rows meanwhile", () => {
        expect(issuesCard(null)).toEqual({ kind: "loading" });
        expect(issuesNote({ kind: "loading" })).toBeNull();
    });

    it("lists the first few issues, and says nothing in their place", () => {
        const many = list(Array.from({ length: LISTED + 2 }, (_, at) => issue(at + 1)));
        const card = read(many);
        expect(card).toEqual({ kind: "issues", list: many, issues: many.issues.slice(0, LISTED) });
        expect(issuesNote(card)).toBeNull();
        expect(read(list([issue(7)]))).toMatchObject({ issues: [issue(7)] });
    });

    it("says there are none when the list comes back empty", () => {
        const card = read(list([]));
        expect(card).toEqual({ kind: "empty" });
        expect(issuesNote(card)).toBe("No open issues.");
    });

    it("says why none can be listed, in gh's words", () => {
        const card = read(list([], "not on GitHub"));
        expect(card).toEqual({ kind: "unavailable", why: "not on GitHub" });
        expect(issuesNote(card)).toBe("No issues can be listed here: not on GitHub");
    });

    it("says why the read failed", () => {
        const card = issuesCard({ project: "shop", problem: "HTTP 502" });
        expect(card).toEqual({ kind: "failed", problem: "HTTP 502" });
        expect(issuesNote(card)).toBe("The issues could not be read: HTTP 502");
    });
});
