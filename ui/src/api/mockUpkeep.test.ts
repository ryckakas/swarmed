import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Api } from "./client";
import { createMockApi } from "./mock";
import { LOOKS_AFTER } from "./mockUpkeep";
import type { AgentEvent, AgentUpkeep } from "./types";

/** Longer than it takes to look at every agent. */
const ROUND = 60_000;

let api: Api;
let told: AgentEvent[];

beforeEach(async () => {
    vi.useFakeTimers();
    api = createMockApi();
    told = [];
    await api.onSessionEvent(({ event }) => told.push(event));
});
afterEach(() => vi.useRealTimers());

const upkeep = async (id: string): Promise<AgentUpkeep | undefined> =>
    (await api.agentSetups()).find((setup) => setup.id === id)?.upkeep;
const kinds = async (id: string) => {
    const { update, models } = (await upkeep(id)) ?? {};
    return [update?.outcome.kind, models?.outcome.kind];
};
const turn = async (agent_updates: boolean) =>
    api.setSettings({ ...(await api.settings()), agent_updates });
const models = async () =>
    (await api.agents()).find(({ id }) => id === "claude")?.models.map(({ value }) => value);

describe("the mock's agents being kept up to date", () => {
    it("start on, each agent as it was left", async () => {
        expect((await api.settings()).agent_updates).toBe(true);
        expect(await kinds("claude")).toEqual(["updated", "read"]);
        expect(await kinds("cursor")).toEqual(["failed", "read"]);
        expect((await upkeep("antigravity"))?.held?.why).toBe("unknown_install");
        expect((await upkeep("grok"))?.held).toEqual({
            why: "own_setting",
            place: "~/.grok/config.toml",
        });
        expect(await kinds("grok")).toEqual([undefined, "failed"]);
    });

    it("are looked at one after another once turned on again, and tell of it", async () => {
        await turn(false);
        expect(told).toEqual([]);
        await turn(true);
        expect(await kinds("claude")).toEqual(["running", "read"]);
        expect(await kinds("cursor")).toEqual(["failed", "read"]);
        expect(told).toEqual([{ type: "config_changed", kind: "models" }]);
        expect(await models()).not.toContain("opusplan");
        await vi.advanceTimersByTimeAsync(ROUND);
        expect(await kinds("claude")).toEqual(["current", "read"]);
        expect(await kinds("cursor")).toEqual(["updated", "read"]);
        // Left alone, but its models are read all the same.
        expect(await kinds("grok")).toEqual([undefined, "read"]);
        expect(await models()).toContain("opusplan");
    });

    it("finish what runs and begin nothing once turned off", async () => {
        await turn(false);
        await turn(true);
        await turn(false);
        await vi.advanceTimersByTimeAsync(ROUND);
        expect(await kinds("claude")).toEqual(["current", "read"]);
        expect(await kinds("cursor")).toEqual(["failed", "read"]);
        expect(await models()).not.toContain("opusplan");
    });

    it.each([
        ["codex", "waiting"],
        ["opencode", "pinned"],
    ])("look at %s a while after it is installed: %s", async (id, kind) => {
        const installing = api.agentInstall(id);
        await vi.advanceTimersByTimeAsync(LOOKS_AFTER - 1);
        expect((await installing).upkeep).toMatchObject({ update: null, models: null });
        await vi.advanceTimersByTimeAsync(ROUND);
        expect((await kinds(id))[0]).toBe(kind);
    });

    it("say no more that models could not be read once they are read by hand", async () => {
        await api.modelsRefresh("grok", null);
        const read = (await api.agentSetups()).find((setup) => setup.id === "grok");
        expect(read?.upkeep.models?.outcome.kind).toBe("read");
        expect(read?.upkeep.held?.why).toBe("own_setting");
    });
});
