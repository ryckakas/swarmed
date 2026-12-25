import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { createMockApi, sampleProjects } from "../api/mock";
import type { AgentEvent, Project, Session } from "../api/types";
import { useStore } from "../store";
import { PLAN_TOOL } from "../transcript";
import { wordsFor } from "../wording";
import { WaitingList } from "./WaitingList";

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const words = wordsFor("swarm");

/** The sample's session that waits with a request, and the one that failed. */
const ASKS = 1;
const FAILED = 4;

/** The cards as they are drawn, from the top down, with what is known of each conversation. */
function cards(projects: Project[], events: Record<number, AgentEvent[]>): string[] {
    initial.projects = projects;
    initial.events = events;
    const html = renderToStaticMarkup(createElement(WaitingList));
    return Array.from(html.matchAll(/<article.*?<\/article>/gs), ([card]) => card);
}

/** The sample with session `id` changed as `change` says. */
function sampleWith(id: number, change: Partial<Session>): Project[] {
    return sampleProjects().map((project) => ({
        ...project,
        tasks: project.tasks.map((task) => ({
            ...task,
            sessions: task.sessions.map((one) => (one.id === id ? { ...one, ...change } : one)),
        })),
    }));
}

const asks = (tool: string, input: unknown): AgentEvent[] => [
    { type: "tool_use", id: "t", name: tool, input },
    { type: "permission_request", request_id: "r", tool_name: tool, input, description: null },
];

describe("WaitingList", () => {
    beforeEach(() => {
        // Before any snooze of the sample ends.
        initial.snoozeNow = Date.now();
    });
    afterEach(() => {
        Object.assign(initial, before);
    });

    it("has what a session asks on its card, to be answered there, then what failed", async () => {
        const api = createMockApi();
        const read = async (id: number) => (await api.sessionEvents(id)).events;
        const [asked = "", failed = "", ...more] = cards(sampleProjects(), {
            [ASKS]: await read(ASKS),
            [FAILED]: await read(FAILED),
        });
        expect(more).toEqual([]);
        expect(asked).toContain("git push -u origin HEAD");
        expect(asked).toContain(">Allow");
        expect(failed).toContain("529 overloaded");
        expect(failed).not.toContain("Go on");
    });

    it("draws its cards from the few events that wait, with no conversation read", async () => {
        const api = createMockApi();
        initial.asked = {
            [ASKS]: await api.sessionEvents(ASKS, true),
            [FAILED]: await api.sessionEvents(FAILED, true),
        };
        const [asked = "", failed = ""] = cards(sampleProjects(), {});
        expect(asked).toContain("git push -u origin HEAD");
        expect(asked).toContain(">Allow");
        expect(failed).toContain("529 overloaded");
    });

    it("holds the place of what is not read yet, with nothing to press but the way to it", () => {
        const [asked = "", failed = ""] = cards(sampleProjects(), {});
        for (const card of [asked, failed]) {
            expect(card).toContain('aria-busy="true"');
            expect(card.match(/<button/g)).toHaveLength(1);
        }
    });

    it("never offers a plan for approval, and leads to it", () => {
        const [card = ""] = cards(sampleProjects(), {
            [ASKS]: asks(PLAN_TOOL, { plan: "Delete the old exports" }),
        });
        expect(card).toContain("Read the plan");
        expect(card).not.toContain("Delete the old exports");
        expect(card).not.toMatch(/Approve|Allow/);
    });

    it("names what is answered in the conversation alone beside what is asked on the card", () => {
        const proposed: AgentEvent = {
            type: "config_proposed",
            request_id: "c",
            title: "Add this rule for every agent?",
            detail: "",
        };
        const [card = ""] = cards(sampleProjects(), {
            [ASKS]: [proposed, ...asks("Bash", { command: "ls" })],
        });
        expect(card).toContain(">Allow");
        expect(card).toContain("also a proposed change");
        expect(card).not.toContain("Add this rule");
    });

    it("says where the session of an unread reply is, as a card does", () => {
        initial.projects = sampleWith(ASKS, { status: "idle", unread: true });
        const html = renderToStaticMarkup(createElement(WaitingList));
        expect(html).toContain('class="phone-row-place">storefront / fix-login-redirect<');
    });

    it("says of a helper in a terminal where it is answered", () => {
        const [card = ""] = cards(sampleWith(ASKS, { interactive: true }), {
            [ASKS]: asks("Bash", { command: "ls" }),
        });
        expect(card).toContain("It waits in a terminal of its own");
        expect(card).not.toContain("Allow");
    });

    it("says that nothing waits where nothing does", () => {
        initial.projects = [];
        const html = renderToStaticMarkup(createElement(WaitingList));
        expect(html).toContain(words.nothingWaits);
        expect(html).not.toContain("<h2");
    });
});
