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

/** Shows the names of the agents. */
const Names = () =>
    useAgents()
        .map(({ name }) => name)
        .join();
const page = () => drawnAgain(createElement(Names));
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

/** Has the agents asked for answered by hand: in the order asked, what answers with one of a name. */
function answeredByHand() {
    const answers: ((name: string) => void)[] = [];
    vi.spyOn(api, "agents").mockImplementation(
        () => new Promise((resolve) => answers.push((name) => resolve([{ name } as AgentInfo]))),
    );
    return answers;
}

it("takes no agents from before the last change, however late they are told", async () => {
    const answers = answeredByHand();
    page();
    // Two changes in a row, as an update and the reading of models after it tell them.
    for (const _ of [1, 2]) {
        initial.agentsVersion += 1;
        page();
    }
    expect(answers).toHaveLength(3);
    answers[2]?.("new");
    answers[1]?.("old");
    await settle();
    expect(page()).toBe("new");
});

it("starts with the agents told after what asked for them was closed", async () => {
    const answers = answeredByHand();
    page();
    forgotten();
    answers[0]?.("told late");
    await settle();
    expect(page()).toBe("told late");
});

it("starts with the newest agents, where an older answer came in after them", async () => {
    const answers = answeredByHand();
    page();
    forgotten();
    page();
    answers[1]?.("newer");
    await settle();
    forgotten();
    answers[0]?.("older");
    await settle();
    expect(page()).toBe("newer");
});

it("shows the newest agents, where what is on screen asked for them earlier", async () => {
    const answers = answeredByHand();
    // Two on screen at once, the second opened a moment later.
    const both = () =>
        drawnAgain(createElement("p", null, createElement(Names), createElement(Names)));
    both();
    expect(answers).toHaveLength(2);
    answers[1]?.("newest");
    await settle();
    answers[0]?.("outdated");
    await settle();
    expect(both()).toBe("<p>newestnewest</p>");
});
