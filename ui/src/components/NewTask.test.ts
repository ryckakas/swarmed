import { createElement, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { AnswerGone, AnswerLost, NotSent } from "../api/client";
import { sampleProjects } from "../api/mock";
import type { TaskStarted } from "../api/types";
import { NO_DRAFT } from "../sending";
import { useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { losing } from "../testLost";
import { NewTask } from "./NewTask";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

// Of the box only what stands in it is drawn, and of a list to choose from nothing: what each is
// handed is what a press on it does.
const box = vi.hoisted(() => ({ send: () => {}, alsoRunOn: (_key: string) => {} }));
vi.mock("./ComposerBox", () => ({
    ComposerBox: ({ onSend, children }: { onSend: () => void; children: ReactNode }) => {
        box.send = onSend;
        return children;
    },
}));
vi.mock("./Autocomplete", () => ({
    Autocomplete: ({ label, onChange }: { label: string; onChange: (key: string) => void }) => {
        if (label.startsWith("Also run on")) {
            box.alsoRunOn = onChange;
        }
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

/** Types `text` for a new task of the repository, to be run on `others` too, and presses Send. */
async function sent(text: string, others: string[] = []) {
    const holds = {
        projects: sampleProjects(),
        draftProject: HOME,
        newTaskDrafts: { [HOME]: { ...NO_DRAFT, text } },
    };
    useStore.setState({ ...holds, creating: {}, problem: null });
    Object.assign(initial, holds);
    const page = createElement(NewTask, { projects: holds.projects });
    drawnAgain(page);
    for (const other of others) {
        box.alsoRunOn(other);
        drawnAgain(page);
    }
    box.send();
    await vi.waitFor(() => expect(store().creating[HOME]).toBeUndefined());
}

describe("New task", () => {
    beforeEach(() => {
        vi.spyOn(api, "taskNameFor").mockResolvedValue({ name: "tax", title: "Tax" });
        vi.spyOn(api, "overview").mockResolvedValue(sampleProjects());
    });
    afterEach(() => {
        forgotten();
        delete api.remote;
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

    describe("on more than one agent", () => {
        const OTHERS = ["codex\n", "claude\nsonnet"];

        it("starts one for each", async () => {
            const made = { session: { id: 3 } } as TaskStarted;
            const start = vi.spyOn(api, "taskStart").mockResolvedValue(made);
            await sent("Show the tax", OTHERS);
            await vi.waitFor(() => expect(start).toHaveBeenCalledTimes(3));
            expect(store().problem).toBeNull();
        });

        it("starts the first alone where that is found out late, and says so", async () => {
            const { remote, call } = losing();
            api.remote = Object.assign(remote, { offers: () => true });
            const first = call<TaskStarted>();
            const start = vi.spyOn(api, "taskStart").mockReturnValue(first.answer);
            const all = sent("Show the tax", OTHERS);
            await vi.waitFor(() => expect(start).toHaveBeenCalled());
            first.lose();
            first.give({ session: { id: 3 } } as TaskStarted);
            await all;
            await vi.waitFor(() => expect(store().problem).not.toBeNull());
            expect(store().problem).toBe("Only the first was started: the others would be late.");
            expect(start).toHaveBeenCalledOnce();
            expect(typed()).toBeUndefined();
        });
    });
});
