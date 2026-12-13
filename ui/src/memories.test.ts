import { describe, expect, it } from "vitest";
import type { Memories, Memory, Project, Session, Task } from "./api/types";
import { CHATS } from "./chats";
import { CLAUDE } from "./claude";
import {
    MEMORY_INDEX,
    memoriesReading,
    memoriesRepository,
    memoryCount,
    memoryLine,
    memoryLink,
    memoryMissing,
    memoryShown,
    withoutFrontMatter,
} from "./memories";

const memory = (file: string, description = ""): Memory => ({
    file,
    name: file.replace(/\.md$/, ""),
    description,
});

const listOf = (...files: string[]): Memories => ({
    folder: "/Users/you/.claude/projects/-Users-you-code-storefront/memory",
    guessed: false,
    memories: files.map((file) => memory(file)),
});

describe("memoriesRepository", () => {
    const session = (id: number, task_id: number, agent: string) =>
        ({ id, task_id, agent }) as Session;
    const task = (id: number, sessions: Session[]) =>
        ({ id, name: `task-${id}`, archived: false, sessions }) as Task;
    const storefront = {
        name: "storefront",
        chats: false,
        tasks: [task(3, [session(7, 3, CLAUDE), session(8, 3, "codex")])],
    } as unknown as Project;
    const chats = {
        name: CHATS,
        chats: true,
        tasks: [task(4, [session(9, 4, CLAUDE)])],
    } as unknown as Project;
    const projects = [chats, storefront];

    it("is the repository of the Claude Code session on screen", () => {
        expect(memoriesRepository(projects, 7)).toBe("storefront");
    });

    it("is none for another agent, a chat, or no session on screen", () => {
        expect(memoriesRepository(projects, 8)).toBeNull();
        expect(memoriesRepository(projects, 9)).toBeNull();
        expect(memoriesRepository(projects, null)).toBeNull();
        expect(memoriesRepository(projects, 99)).toBeNull();
    });
});

describe("withoutFrontMatter", () => {
    it("leaves out the frontmatter and the blank lines after it", () => {
        const text = "---\nname: Tests\ndescription: Run them\n---\n\n# Tests\n\nRun them.\n";
        expect(withoutFrontMatter(text)).toBe("# Tests\n\nRun them.\n");
    });

    it("reads a nested block and Windows line ends as part of the frontmatter", () => {
        const text = "---\r\nname: x\r\nmetadata:\r\n  type: user\r\n---\r\n\r\nBody\r\n";
        expect(withoutFrontMatter(text)).toBe("Body\r\n");
    });

    it("keeps the indent of the first line that says something", () => {
        expect(withoutFrontMatter("---\nname: x\n---\n\n    code\n")).toBe("    code\n");
    });

    it("keeps the whole text when there is none, or it never ends", () => {
        expect(withoutFrontMatter("# Just words\n---\n")).toBe("# Just words\n---\n");
        expect(withoutFrontMatter("---\nname: x\nno end")).toBe("---\nname: x\nno end");
        expect(withoutFrontMatter("")).toBe("");
    });
});

describe("memoryShown", () => {
    it("is the one picked while the list still has it", () => {
        expect(memoryShown(listOf(MEMORY_INDEX, "a.md", "b.md"), "b.md")).toBe("b.md");
    });

    it("is the first, the index, with none picked or the one picked gone", () => {
        expect(memoryShown(listOf(MEMORY_INDEX, "a.md"), null)).toBe(MEMORY_INDEX);
        expect(memoryShown(listOf(MEMORY_INDEX, "a.md"), "gone.md")).toBe(MEMORY_INDEX);
    });

    it("is none while the list is read, or holds none", () => {
        expect(memoryShown(null, "a.md")).toBeNull();
        expect(memoryShown(listOf(), null)).toBeNull();
    });
});

describe("memoryLink", () => {
    const list = listOf(MEMORY_INDEX, "tests.md", "my notes.md");
    const shown = (file: string) => ({ kind: "memory", file });
    const missing = (name: string) => ({ kind: "missing", name });

    it("is a listed memory a link names by its file, as the index links them", () => {
        expect(memoryLink("tests.md", list)).toEqual(shown("tests.md"));
        expect(memoryLink("./tests.md", list)).toEqual(shown("tests.md"));
        expect(memoryLink("tests.md#why", list)).toEqual(shown("tests.md"));
        expect(memoryLink("my%20notes.md", list)).toEqual(shown("my notes.md"));
    });

    it("says a name of the folder's own it does not hold is missing, never the web's", () => {
        expect(memoryLink("gone.md", list)).toEqual(missing("gone.md"));
        expect(memoryLink("sub/x.md", list)).toEqual(missing("sub/x.md"));
        expect(memoryLink("../tests.md", list)).toEqual(missing("../tests.md"));
        expect(memoryLink("/Users/you/notes.md", list)).toEqual(missing("/Users/you/notes.md"));
        expect(memoryLink("%E0%A4%A", list)).toEqual(missing("%E0%A4%A"));
        expect(memoryLink("tests.md", null)).toEqual(missing("tests.md"));
    });

    it("leaves a link with a scheme to the browser", () => {
        expect(memoryLink("https://example.com/tests.md", list)).toEqual({ kind: "web" });
        expect(memoryLink("mailto:you@example.com", list)).toEqual({ kind: "web" });
        expect(memoryLink("//example.com/x", list)).toEqual({ kind: "web" });
        expect(memoryLink(null, list)).toEqual({ kind: "web" });
    });

    it("takes a link within the memory itself to go nowhere", () => {
        expect(memoryLink("#why", list)).toEqual({ kind: "within" });
        expect(memoryLink("./", list)).toEqual({ kind: "within" });
    });
});

describe("memoryMissing", () => {
    it("names the memory the folder does not hold", () => {
        expect(memoryMissing("gone.md")).toBe("There is no memory named gone.md in the folder.");
    });
});

describe("memoryCount", () => {
    it("counts the memories, not the index", () => {
        expect(memoryCount(listOf(MEMORY_INDEX, "a.md", "b.md"))).toBe("2 memories");
        expect(memoryCount(listOf(MEMORY_INDEX, "a.md"))).toBe("1 memory");
        expect(memoryCount(listOf(MEMORY_INDEX))).toBe("0 memories");
        expect(memoryCount(listOf())).toBe("0 memories");
    });
});

describe("memoryLine", () => {
    it("is the description, or the file's name where it gives none", () => {
        expect(memoryLine(memory("tests.md", "Run the tests first"))).toEqual({
            said: "Run the tests first",
            file: false,
        });
        expect(memoryLine(memory("notes.md"))).toEqual({ said: "notes.md", file: true });
        expect(memoryLine(memory("notes.md", "  "))).toEqual({ said: "notes.md", file: true });
    });
});

describe("memoriesReading", () => {
    it("says the folder is read, or read again, and nothing once it is", () => {
        expect(memoriesReading(null, true)).toBe("Reading the folder…");
        expect(memoriesReading(listOf(), true)).toBe("Reading the folder again…");
        expect(memoriesReading(listOf(), false)).toBeNull();
    });
});
