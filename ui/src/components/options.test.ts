import { describe, expect, it } from "vitest";
import type { AgentInfo, Supervision } from "../api/types";
import {
    modelChoices,
    supervisionChoices,
    takesEffort,
    takesFast,
    takesPlan,
    WORKER_CHOICES,
} from "./options";

describe("takesEffort, takesFast and takesPlan", () => {
    it("follow the table of known agents", () => {
        expect(["claude", "codex", "antigravity", "grok", "cursor"].every(takesEffort)).toBe(true);
        expect(takesEffort("opencode")).toBe(false);
        expect(["codex", "cursor"].every(takesFast)).toBe(true);
        expect(["claude", "opencode", "antigravity", "grok"].some(takesFast)).toBe(false);
        expect(["claude", "cursor"].every(takesPlan)).toBe(true);
        expect(["codex", "opencode", "antigravity", "grok"].some(takesPlan)).toBe(false);
    });

    it("offer none to an agent set up by hand", () => {
        expect(takesEffort("goose")).toBe(false);
        expect(takesFast("goose")).toBe(false);
        expect(takesPlan("goose")).toBe(false);
    });
});

describe("supervisionChoices", () => {
    const offered = (agentId: string, current?: Supervision) =>
        supervisionChoices(current, agentId).map(([choice]) => choice);

    it("offers plan mode to Claude Code and Cursor", () => {
        expect(offered("claude")).toEqual(["ask", "auto", "plan"]);
        expect(offered("cursor")).toEqual(["ask", "auto", "plan"]);
        // Without an agent, as for the supervision new sessions start with: Claude Code's.
        expect(supervisionChoices().map(([choice]) => choice)).toEqual(["ask", "auto", "plan"]);
    });

    it("leaves plan mode out for an agent without it", () => {
        for (const agentId of ["codex", "grok", "antigravity", "opencode", "goose"]) {
            expect(offered(agentId)).toEqual(["ask", "auto"]);
        }
    });

    it("keeps the session's own choice, even one not offered", () => {
        expect(offered("codex", "plan")).toEqual(["ask", "auto", "plan"]);
        expect(offered("cursor", "bypass")).toEqual(["ask", "auto", "plan", "bypass"]);
    });
});

const opencode: AgentInfo = {
    id: "opencode",
    name: "OpenCode",
    models: ["openrouter/openai/gpt-6.2-sol", "openrouter/x-ai/grok-4.7"],
    default_model: "openrouter/openai/gpt-6.2-sol",
    hears_mid_turn: false,
    sends_to_background: false,
    usage: null,
};

describe("modelChoices", () => {
    it("names the model a session left on the default runs on, where Swarmed chooses it", () => {
        expect(modelChoices(opencode)[0]).toEqual([
            "",
            "Default model (openrouter/openai/gpt-6.2-sol)",
        ]);
    });

    it("leaves the default unnamed where the agent chooses it", () => {
        const codex: AgentInfo = { ...opencode, id: "codex", default_model: null };
        expect(modelChoices(codex)[0]).toEqual(["", "Default model"]);
        expect(modelChoices(undefined)).toEqual([["", "Default model"]]);
    });
});

describe("WORKER_CHOICES", () => {
    it("offers 1 to 20 sessions working for one, as the core takes them, and names six", () => {
        expect(WORKER_CHOICES).toHaveLength(20);
        expect(WORKER_CHOICES[0]).toEqual(["1", "1"]);
        expect(WORKER_CHOICES[5]).toEqual(["6", "6 (default)"]);
        expect(WORKER_CHOICES[19]).toEqual(["20", "20"]);
    });
});
