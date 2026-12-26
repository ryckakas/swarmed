import { createElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { sampleProjects } from "../api/mock";
import type { Project } from "../api/types";
import { runningRows } from "../closing";
import { pullsOf } from "../pulls";
import { ON_THE_MAC_TITLE } from "../remoteAccess";
import { useStore } from "../store";
import { wordsFor } from "../wording";
import { CloseSessionDialog } from "./CloseSessionDialog";
import { RunningSessions } from "./CloseWorkers";
import { TaskPanel } from "./TaskPanel";

// The window is one in a browser elsewhere, paired with the Mac.
vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    return { api: createMockApi("?remote") };
});

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const words = wordsFor(undefined);

/** Each button of `html` by its words, with whether it is off and what it says under the pointer. */
function buttonsIn(html: string): Record<string, { off: boolean; title: string | undefined }> {
    const found = html.matchAll(/<button\b([^>]*)>(.*?)<\/button>/g);
    return Object.fromEntries(
        [...found].map(([, attributes = "", inside = ""]) => [
            inside.replace(/<[^>]*>/g, ""),
            {
                off: /\bdisabled=""/.test(attributes),
                title: /\btitle="([^"]*)"/.exec(attributes)?.[1],
            },
        ]),
    );
}

const drawn = (node: ReactNode) => renderToStaticMarkup(node);

/** The task panel with session `id` open. */
function panelOf(id: number): string {
    initial.selectedSessionId = id;
    return drawn(createElement(TaskPanel, { width: 320, onResize: () => undefined }));
}

/** The sample with its repositories' task of session 15 made the one member of a group's task. */
function grouped(): Project[] {
    const projects = sampleProjects();
    const [task] = projects.flatMap((one) => one.tasks).filter((one) => one.name === "issue-57");
    const [chats] = projects.filter((one) => one.chats);
    const [asked] = chats?.tasks ?? [];
    if (!(task && chats && asked)) {
        throw new Error("the sample has no such tasks");
    }
    task.group_task = asked.id;
    return projects.map((one) =>
        one === chats
            ? { ...one, name: "shop", chats: false, group: true, members: ["bonsai-lint"] }
            : one,
    );
}

describe("tidying in a paired window", () => {
    beforeEach(() => {
        initial.projects = sampleProjects();
        initial.pulls = pullsOf(initial.projects);
        initial.panelOpen = true;
    });
    afterEach(() => {
        Object.assign(initial, before);
    });

    it("closes a session, and leaves deleting one to the Mac", () => {
        initial.closing = 2;
        const buttons = buttonsIn(drawn(createElement(CloseSessionDialog)));
        expect(buttons[words.archiveSession]).toEqual({ off: false, title: undefined });
        expect(buttons[words.deleteSession]).toEqual({ off: true, title: ON_THE_MAC_TITLE });
    });

    it("deletes no closed session either", () => {
        initial.deleting = { id: 2, title: "Tidy the docs" };
        const buttons = buttonsIn(drawn(createElement(CloseSessionDialog)));
        expect(buttons[words.deleteSession]).toEqual({ off: true, title: ON_THE_MAC_TITLE });
    });

    it("says of a pinned one too that it is deleted on the Mac, not that it is pinned", () => {
        const [pinned] = sampleProjects()
            .flatMap((project) => project.tasks)
            .flatMap((task) => task.sessions)
            .filter((session) => session.pinned);
        initial.closing = pinned?.id ?? null;
        const buttons = buttonsIn(drawn(createElement(CloseSessionDialog)));
        expect(buttons[words.archiveSession]?.title).toContain("Pinned");
        expect(buttons[words.deleteSession]).toEqual({ off: true, title: ON_THE_MAC_TITLE });
    });

    it("puts a task away from its panel, whose other parts stay on the Mac", () => {
        const html = panelOf(3);
        expect(buttonsIn(html)["Put away"]?.off).toBe(false);
        expect(html.indexOf("Put away")).toBeLessThan(html.indexOf("are in Swarmed on the Mac."));
    });

    it("offers it with a pull request open too, whose own row of buttons is not drawn here", () => {
        expect(initial.pulls[9]?.state).toBe("open");
        expect(buttonsIn(panelOf(15))["Put away"]?.off).toBe(false);
    });

    it("brings a task put away back from its panel", () => {
        const buttons = buttonsIn(panelOf(7));
        expect(buttons["Bring back"]?.off).toBe(false);
        expect(buttons["Put away"]).toBeUndefined();
    });

    it("offers it for a group's task and never for a chat", () => {
        expect(panelOf(6)).not.toContain("Put away");
        initial.projects = grouped();
        expect(buttonsIn(panelOf(6))["Put away"]?.off).toBe(false);
    });
});

describe("the sessions work goes on in", () => {
    it("are named with how they are doing, and nothing is said where there are none", () => {
        const list = (taskId: number) =>
            drawn(createElement(RunningSessions, { rows: runningRows(sampleProjects(), taskId) }));
        const html = list(2);
        expect(html).toContain("Review the export while the dev server runs");
        const running = words.inBackground({ agents: 1, commands: 1 });
        expect(html).toContain(`<span class="close-workers-status">${running}</span>`);
        expect(html).not.toContain("Why does the CSV export drop the VAT column?");
        expect(list(8)).toBe("");
    });
});
