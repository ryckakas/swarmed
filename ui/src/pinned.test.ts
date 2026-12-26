import { describe, expect, it } from "vitest";
import type { Descendant, Project, Session, Task } from "./api/types";
import { projectKept, removalKept, sessionKept, taskKept, workersKept } from "./pinned";
import { wordsFor } from "./wording";

const words = wordsFor("plain");

const session = (id: number, pinned = false, title = `s${id}`): Session =>
    ({ id, pinned, title }) as Session;

const task = (name: string, fields: Partial<Task> = {}): Task =>
    ({
        name,
        pinned: false,
        done_at: null,
        archived: false,
        sessions: [],
        ...fields,
    }) as Task;

const project = (tasks: Task[]): Project => ({ name: "demo", tasks }) as Project;

describe("sessionKept", () => {
    it("keeps a pinned session, and nothing else", () => {
        expect(sessionKept(session(1, true))).toBe("Pinned: unpin it first");
        expect(sessionKept(session(1))).toBeNull();
    });
});

describe("taskKept", () => {
    it("keeps a pinned task, and one with a pinned session, named", () => {
        expect(taskKept(task("one", { pinned: true }), words)).toBe("Pinned: unpin it first");
        const holding = task("one", { sessions: [session(1), session(2, true, "Fix login")] });
        expect(taskKept(holding, words)).toBe("Its session “Fix login” is pinned: unpin it first");
        expect(taskKept(task("one", { sessions: [session(1)] }), words)).toBeNull();
    });

    it("sends to the Mac for a task's pin where it cannot be taken off, not for a session's", () => {
        expect(taskKept(task("one", { pinned: true }), words, false)).toBe(
            "Pinned: unpin it in Swarmed on the Mac",
        );
        const holding = task("one", { sessions: [session(2, true, "Fix login")] });
        expect(taskKept(holding, words, false)).toBe(taskKept(holding, words));
    });

    it("lets the pin of a task put away keep nothing, but not that of its open session", () => {
        expect(taskKept(task("one", { pinned: true, done_at: 1 }), words)).toBeNull();
        const untitled = task("one", { done_at: 1, sessions: [session(3, true, "")] });
        expect(taskKept(untitled, words)).toBe(
            `Its session “${words.untitled}” is pinned: unpin it first`,
        );
    });
});

describe("projectKept", () => {
    it("names the first task a pin keeps, passing over the removed ones", () => {
        const removed = task("gone", { pinned: true, archived: true });
        expect(projectKept([], project([removed, task("one")]), words)).toBeNull();
        expect(projectKept([], project([removed, task("two", { pinned: true })]), words)).toBe(
            "Its task two is pinned: unpin it first",
        );
        const holding = task("three", { sessions: [session(4, true, "Review")] });
        expect(projectKept([], project([task("one"), holding]), words)).toBe(
            "The session “Review” of its task three is pinned: unpin it first",
        );
    });
});

describe("removalKept", () => {
    it("asks of the repository, or of its listed task of that name", () => {
        const tasks = [task("one", { pinned: true }), task("two")];
        expect(removalKept([], project(tasks), null, words)).toBe(
            "Its task one is pinned: unpin it first",
        );
        expect(removalKept([], project(tasks), "one", words)).toBe("Pinned: unpin it first");
        expect(removalKept([], project(tasks), "two", words)).toBeNull();
        expect(removalKept([], project(tasks), "gone", words)).toBeNull();
    });
});

describe("workersKept", () => {
    it("keeps the workers from closing along while an open one is pinned", () => {
        const under = (pinned: boolean, closed: boolean): Descendant[] => [
            { session: session(5), depth: 1, closed: false },
            { session: session(6, pinned, "Tests"), depth: 2, closed },
        ];
        expect(workersKept(under(true, false), words)).toBe(
            "The session “Tests” is pinned: unpin it first",
        );
        expect(workersKept(under(true, true), words)).toBeNull();
        expect(workersKept(under(false, false), words)).toBeNull();
    });
});
