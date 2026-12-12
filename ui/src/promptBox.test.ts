import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import { type PromptPlace, promptBox, promptPlaced } from "./promptBox";

/** The sample tree with nothing on screen but New task. */
const NEW_TASK: PromptPlace = {
    projects: sampleProjects(),
    panes: [],
    selectedSessionId: null,
    reviewing: null,
    subView: null,
    windowOf: null,
};

/** Session 3 open alone. */
const SESSION: PromptPlace = { ...NEW_TASK, panes: [3], selectedSessionId: 3 };

describe("promptBox", () => {
    it("is New task's box when no session is on screen", () => {
        expect(promptBox(NEW_TASK)).toBe("new-task");
        // A session on its way out of the panes, gone from the tree, leaves New task drawn.
        expect(promptBox({ ...NEW_TASK, panes: [999], selectedSessionId: 999 })).toBe("new-task");
    });

    it("is the focused session's box, of several on screen", () => {
        expect(promptBox(SESSION)).toBe(3);
        expect(promptBox({ ...SESSION, panes: [3, 4], selectedSessionId: 4 })).toBe(4);
    });

    it("is none with pull requests in the centre", () => {
        expect(promptBox({ ...NEW_TASK, reviewing: { project: "storefront" } })).toBeNull();
    });

    it("is none with a sub-agent shown in the focused pane", () => {
        expect(promptBox({ ...SESSION, subView: { sessionId: 3 } })).toBeNull();
        expect(promptBox({ ...SESSION, panes: [3, 4], subView: { sessionId: 4 } })).toBe(3);
    });

    it("is none for an interactive helper, which has a terminal and no box", () => {
        const projects = sampleProjects().map((project) => ({
            ...project,
            tasks: project.tasks.map((task) => ({
                ...task,
                sessions: task.sessions.map((one) => ({ ...one, interactive: one.id === 3 })),
            })),
        }));
        expect(promptBox({ ...SESSION, projects })).toBeNull();
    });

    it("is never New task in a session's own window", () => {
        expect(promptBox({ ...NEW_TASK, windowOf: 3 })).toBeNull();
        expect(promptBox({ ...SESSION, windowOf: 3 })).toBe(3);
    });
});

describe("promptPlaced", () => {
    it("puts the prompt in an empty box, its first place to fill in selected", () => {
        expect(promptPlaced("  ", "Review {{what}} for {{whom}}")).toEqual({
            value: "Review {{what}} for {{whom}}",
            select: [7, 15],
        });
    });

    it("puts the prompt after what is typed, with the caret at the end if it has no place", () => {
        const placed = promptPlaced("Look at this.\n", "Then write tests.");
        expect(placed.value).toBe("Look at this.\n\nThen write tests.");
        expect(placed.select).toEqual([placed.value.length, placed.value.length]);
    });

    it("selects the place in the prompt, not in what was typed before it", () => {
        const placed = promptPlaced("Keep {{this}}", "Fix {{it}}");
        expect(placed.value).toBe("Keep {{this}}\n\nFix {{it}}");
        expect(placed.value.slice(...placed.select)).toBe("{{it}}");
    });
});
