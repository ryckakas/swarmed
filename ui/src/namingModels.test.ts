import { describe, expect, it } from "vitest";
import type { AgentInfo } from "./api/types";
import { namingModelChoices, sideModelChoices, withNamingModel } from "./namingModels";

const agent = (id: string, models: string[], chosen: string | null = null): AgentInfo => ({
    id,
    name: id,
    models,
    default_model: chosen,
    hears_mid_turn: false,
    sends_to_background: false,
    usage: null,
});

describe("namingModelChoices", () => {
    it("offers the agent's own models, after its default", () => {
        expect(namingModelChoices(agent("claude", ["opus", "haiku"]), undefined)).toEqual([
            ["", "Its default"],
            ["opus", "Opus"],
            ["haiku", "Haiku"],
        ]);
        const picked = namingModelChoices(agent("opencode", ["a/b", "c/d"], "a/b"), undefined);
        expect(picked[0]).toEqual(["", "Its default (a/b)"]);
    });

    it("keeps showing a model chosen before that the agent offers no longer", () => {
        const choices = namingModelChoices(agent("codex", ["gpt-5.5"]), "gone-model");
        expect(choices.map(([value]) => value)).toEqual(["", "gpt-5.5", "gone-model"]);
    });
});

describe("sideModelChoices", () => {
    it("offers the session's own model first, then the agent's models", () => {
        expect(sideModelChoices(agent("claude", ["opus", "haiku"]), undefined)).toEqual([
            ["", "The session's model"],
            ["opus", "Opus"],
            ["haiku", "Haiku"],
        ]);
        const picked = sideModelChoices(agent("opencode", ["a/b"], "a/b"), undefined);
        expect(picked[0]).toEqual(["", "The session's model"]);
    });

    it("keeps showing a model chosen before that the agent offers no longer", () => {
        const choices = sideModelChoices(agent("codex", ["gpt-5.5"]), "gone-model");
        expect(choices.map(([value]) => value)).toEqual(["", "gpt-5.5", "gone-model"]);
    });
});

describe("withNamingModel", () => {
    it("keeps a model for one agent and leaves the others alone", () => {
        expect(withNamingModel(undefined, "codex", "gpt-mini")).toEqual({ codex: "gpt-mini" });
        const both = withNamingModel({ claude: "haiku" }, "codex", "gpt-mini");
        expect(both).toEqual({ claude: "haiku", codex: "gpt-mini" });
        expect(withNamingModel(both, "claude", "")).toEqual({ codex: "gpt-mini" });
    });
});
