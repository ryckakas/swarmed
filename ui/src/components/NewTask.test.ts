import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { AnswerGone, AnswerLost, NotSent } from "../api/client";
import { sampleProjects } from "../api/mock";
import type { TaskStarted } from "../api/types";
import { NO_DRAFT } from "../sending";
import { useStore } from "../store";
import { NewTask } from "./NewTask";

// The box is not drawn: what it is handed is what a press on its Send does.
const box = vi.hoisted(() => ({ send: () => {} }));
vi.mock("./ComposerBox", () => ({
    ComposerBox: ({ onSend }: { onSend: () => void }) => {
        box.send = onSend;
        return null;
    },
}));

const [shop] = sampleProjects().filter(({ chats, group }) => !(chats || group));
if (!shop) {
    throw new Error("the sample has no repository");
}
const HOME = shop.name;

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const store = () => useStore.getState();
const typed = () => store().newTaskDrafts[HOME]?.text;

/** Types `text` for a new task of the repository, and presses Send. */
async function sent(text: string) {
    const holds = {
        projects: sampleProjects(),
        draftProject: HOME,
        newTaskDrafts: { [HOME]: { ...NO_DRAFT, text } },
    };
    useStore.setState({ ...holds, creating: {}, problem: null });
    Object.assign(initial, holds);
    renderToStaticMarkup(createElement(NewTask, { projects: holds.projects }));
    box.send();
    await vi.waitFor(() => expect(store().creating[HOME]).toBeUndefined());
}

describe("New task", () => {
    beforeEach(() => {
        vi.spyOn(api, "taskNameFor").mockResolvedValue({ name: "tax", title: "Tax" });
        vi.spyOn(api, "overview").mockResolvedValue(sampleProjects());
    });
    afterEach(() => {
        Object.assign(initial, before);
        vi.restoreAllMocks();
    });

    it("is empty once the task is there", async () => {
        const made = { session: { id: 3 } } as TaskStarted;
        const start = vi.spyOn(api, "taskStart").mockResolvedValue(made);
        await sent("Show the tax");
        expect(start).toHaveBeenCalledOnce();
        expect(typed()).toBeUndefined();
    });

    it.each([
        ["did not get it", new NotSent()],
        ["did not say whether it got it", new AnswerLost()],
        ["got it, and may have refused it", new AnswerGone()],
    ])("keeps what was typed where the Mac %s, says so and reads the tree", async (_, error) => {
        const start = vi.spyOn(api, "taskStart").mockRejectedValue(error);
        await sent("Show the tax");
        expect(start).toHaveBeenCalledOnce();
        expect(typed()).toBe("Show the tax");
        expect(store().problem).toBe(String(error));
        expect(api.overview).toHaveBeenCalled();
    });
});
