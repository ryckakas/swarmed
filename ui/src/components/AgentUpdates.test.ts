import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { createMockApi } from "../api/mock";
import type { AgentSetup, Settings, UpkeepOutcome } from "../api/types";
import { drawnWords } from "../drawnWords";
import { useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { AgentsSettings } from "./AgentsSettings";
import { AgentUpdates } from "./AgentUpdates";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

// What the parts hand to React is noted as they are drawn, which stands in for a press.
type Does = Record<string, unknown>;
const parts = vi.hoisted(() => ({ drawn: [] as Does[] }));
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Does, ...more: unknown[]) => {
            parts.drawn.push(does);
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const change = vi.fn(async () => undefined);

let settings: Settings;
let setups: AgentSetup[];

beforeEach(async () => {
    const sample = createMockApi();
    settings = { ...(await sample.settings()), style: "plain" };
    setups = await sample.agentSetups();
    Object.assign(initial, { settings, changeSettings: change });
});
afterEach(() => {
    forgotten();
    change.mockClear();
    Object.assign(initial, before);
    vi.restoreAllMocks();
});

/** `id`'s setup in the sample, its program's last look gone as `outcome`. */
function gone(id: string, outcome: UpkeepOutcome): AgentSetup {
    const setup = setups.find((one) => one.id === id);
    if (!setup) {
        throw new Error(`the sample has no ${id}`);
    }
    const upkeep = { ...setup.upkeep, held: null, update: { at: 1, outcome } };
    return { ...setup, upkeep };
}

/** The part as drawn once more, with `listed` in it. */
function drawn(listed: AgentSetup[], agent_updates = true): string {
    parts.drawn = [];
    const agents = listed.map((setup) => ({ id: setup.id, name: setup.name, setup }));
    const props = { agents, settings: { ...settings, agent_updates } };
    return drawnAgain(createElement(AgentUpdates, props));
}

/** Each line in `html`, whole. */
const lines = (html: string) => html.match(/<li class="agent-update".*?<\/li>/g) ?? [];

/** The names of the agents that have a line. */
const names = (html: string) =>
    lines(html).map((line) => drawnWords(/agent-name">(.*?)<\/p>/.exec(line)?.[1] ?? ""));

/** What is seen under an agent's name, and what only keeps the room. */
const seen = (line = "") => [...line.matchAll(/<span>(.*?)<\/span>/g)].map(([, said]) => said);
const room = (line = "") =>
    [...line.matchAll(/agent-update-room" aria-hidden="true">(.*?)<\/span>/g)].map(
        ([, said]) => said,
    );

describe("the switch for automatic agent updates", () => {
    const LABEL = "Automatic agent updates";
    const flipped = () =>
        parts.drawn.find(({ label, onChange }) => label === LABEL && onChange) as {
            checked: boolean;
            onChange(on: boolean): void;
        };

    it.each([true, false])("shows the setting and changes it: %s", (on) => {
        const html = drawn(setups, on);
        expect(html).toContain(`aria-label="${LABEL}" aria-checked="${on}"`);
        flipped().onChange(!on);
        expect(change).toHaveBeenCalledExactlyOnceWith(api, { agent_updates: !on });
    });

    it("says what it does, and that models can still be read by hand", () => {
        const html = drawn([]);
        expect(html).toContain("Once a day Swarmed updates the agents&#x27; CLIs");
        // Only Claude Code's options are read too, so nothing is said of those.
        expect(html).toContain("which models they offer, once a day and when one of them changes");
        expect(html).toContain("the buttons that read models by hand stay");
    });

    it("says it in the style's words", () => {
        initial.settings = { ...settings, style: "colony" };
        const html = drawn([]);
        expect(html).toContain("Automatic species updates");
        expect(html).toContain("which minds they offer");
    });
});

describe("the lines under it", () => {
    it("are of the agents that are installed, those set up by hand among them", () => {
        const agents = [
            ...setups.map(({ id, name, ...rest }) => ({ id, name, setup: { id, name, ...rest } })),
            { id: "goose", name: "Goose", setup: null },
        ];
        const html = drawnAgain(createElement(AgentUpdates, { agents, settings }));
        const installed = setups.filter((setup) => setup.installed !== null);
        expect(installed.length).toBeLessThan(setups.length);
        expect(names(html)).toEqual([...installed.map(({ name }) => name), "Goose"]);
        // Each has its provider's mark.
        expect(lines(html).every((line) => line.includes("provider-mark"))).toBe(true);
    });

    it("have a moving dot only while something runs", () => {
        const html = drawn([
            gone("claude", { kind: "running" }),
            gone("cursor", { kind: "current", version: "1" }),
        ]);
        expect(lines(html).map((line) => line.includes("running-dot"))).toEqual([true, false]);
        expect(lines(html).map((line) => line.includes('aria-busy="true"'))).toEqual([true, false]);
    });

    it("show what a program printed as plain text", () => {
        const reason = "<img src=x onerror=alert(1)> **bold** [link](https://example.com)";
        const html = drawn([gone("claude", { kind: "failed", reason, retry_at: 1 })]);
        expect(html).toContain("&lt;img src=x onerror=alert(1)&gt; **bold** [link](https://");
        expect(html).not.toMatch(/<img|<strong|<a /);
    });

    it("keep the room of what they said while an update runs, and after it", () => {
        const reason = "a long reason ".repeat(20);
        drawn([gone("claude", { kind: "failed", reason, retry_at: 1 })]);
        const [runs] = lines(drawn([gone("claude", { kind: "running" })]));
        expect(seen(runs)[0]).toBe("Updating…");
        expect(room(runs)[0]).toContain(reason);
        const [done] = lines(drawn([gone("claude", { kind: "current", version: "2" })]));
        expect(seen(done)[0]).toContain("Up to date at 2");
        expect(room(done)[0]).toContain(reason);
    });
});

describe("the Agents tab while agents are updated", () => {
    /** What Swarmed is asked for, answered by hand. */
    function asked() {
        const answers: ((setups: AgentSetup[]) => void)[] = [];
        vi.spyOn(api, "agents").mockResolvedValue([]);
        vi.spyOn(api, "agentSetups").mockImplementation(
            () => new Promise((resolve) => answers.push(resolve)),
        );
        return answers;
    }
    const page = () => drawnAgain(createElement(AgentsSettings, { settings }));
    const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

    beforeEach(() => void Object.assign(initial, { settingsParts: { agents: "updates" } }));

    it("reads the setups again as the agents change, and shows what it has until then", async () => {
        const answers = asked();
        expect(page()).toContain('aria-busy="true"');
        answers[0]?.([gone("claude", { kind: "running" })]);
        await settle();
        const running = page();
        expect(seen(lines(running)[0])).toContain("Updating…");

        initial.agentsVersion += 1;
        expect(page()).toBe(running);
        expect(answers).toHaveLength(2);
        expect(page()).toBe(running);
        answers[1]?.([gone("claude", { kind: "current", version: "2.1.350" })]);
        await settle();
        expect(seen(lines(page())[0])[0]).toContain("Up to date at 2.1.350");
    });

    it("takes no answer from before the last change once that is asked for", async () => {
        const answers = asked();
        page();
        initial.agentsVersion += 1;
        page();
        answers[1]?.([gone("claude", { kind: "current", version: "2.1.350" })]);
        await settle();
        answers[0]?.([gone("claude", { kind: "running" })]);
        await settle();
        expect(seen(lines(page())[0])[0]).toContain("Up to date at 2.1.350");
    });

    it("keeps what it shows where reading them again fails", async () => {
        const answers = asked();
        page();
        answers[0]?.([gone("claude", { kind: "current", version: "2.1.350" })]);
        await settle();
        const shown = page();
        vi.spyOn(api, "agentSetups").mockRejectedValue(new Error("no"));
        const report = vi.fn();
        useStore.setState({ report });
        initial.agentsVersion += 1;
        page();
        await settle();
        expect(report).toHaveBeenCalledOnce();
        expect(page()).toBe(shown);
        useStore.setState({ report: before.report });
    });
});
