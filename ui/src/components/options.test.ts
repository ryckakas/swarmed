import { describe, expect, it } from "vitest";
import type { AgentInfo } from "../api/types";
import { modelChoices, takesEffort, takesFast, WORKER_CHOICES } from "./options";

describe("takesEffort and takesFast", () => {
    it("follow the table of known agents", () => {
        expect(["claude", "codex", "antigravity", "grok"].every(takesEffort)).toBe(true);
        expect(takesEffort("opencode")).toBe(false);
        expect(takesFast("codex")).toBe(true);
        expect(["claude", "opencode", "antigravity", "grok"].some(takesFast)).toBe(false);
    });

    it("offer neither to an agent set up by hand", () => {
        expect(takesEffort("goose")).toBe(false);
        expect(takesFast("goose")).toBe(false);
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
