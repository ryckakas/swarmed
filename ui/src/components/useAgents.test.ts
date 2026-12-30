import { createElement } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { api } from "../api";
import type { AgentInfo } from "../api/types";
import { useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { useAgents } from "./options";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
afterEach(() => {
    forgotten();
    Object.assign(initial, before);
    vi.restoreAllMocks();
});

const page = () =>
    drawnAgain(
        createElement(() =>
            useAgents()
                .map(({ name }) => name)
                .join(),
        ),
    );
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

it("takes no agents from before the last change, however late they are told", async () => {
    const answers: ((agents: AgentInfo[]) => void)[] = [];
    vi.spyOn(api, "agents").mockImplementation(
        () => new Promise((resolve) => answers.push(resolve)),
    );
    page();
    // Two changes in a row, as an update and the reading of models after it tell them.
    for (const _ of [1, 2]) {
        initial.agentsVersion += 1;
        page();
    }
    expect(answers).toHaveLength(3);
    answers[2]?.([{ name: "new" } as AgentInfo]);
    answers[1]?.([{ name: "old" } as AgentInfo]);
    await settle();
    expect(page()).toBe("new");
});
