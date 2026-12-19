import { describe, expect, it } from "vitest";
import { CLAUDE_MODELS, plainAgent, WORK_MODELS } from "./api/mockAgents";
import type { AgentInfo } from "./api/types";
import { namingModelChoices, sideModelChoices, withNamingModel } from "./namingModels";

const agent = (id: string, models: string[], chosen: string | null = null): AgentInfo =>
    plainAgent(id, id, models, chosen);

/** Claude Code as the sample has it: the main account's models, and a shorter list on `work`. */
const claude: AgentInfo = {
    ...agent("claude", []),
    models: CLAUDE_MODELS.models,
    model_default: CLAUDE_MODELS.default,
    account_models: { work: WORK_MODELS },
};

const values = (choices: { value: string }[]) => choices.map((choice) => choice.value);

describe("namingModelChoices", () => {
    it("offers the agent's own models by their names, after its default", () => {
        expect(namingModelChoices(agent("codex", ["gpt-5.5", "gpt-mini"]), undefined)).toEqual([
            { value: "", label: "Its default" },
            { value: "gpt-5.5", label: "gpt-5.5" },
            { value: "gpt-mini", label: "gpt-mini" },
        ]);
        const picked = namingModelChoices(agent("opencode", ["a/b", "c/d"], "a/b"), undefined);
        expect(picked[0]).toEqual({ value: "", label: "Its default (a/b)" });
    });

    it("offers Claude Code's models of every account, the aliases first, then those pinned", () => {
        const choices = namingModelChoices(claude, undefined);
        expect(choices[0]).toEqual({
            value: "",
            label: "Its default",
            hint: CLAUDE_MODELS.default?.description,
        });
        expect(choices[1]).toMatchObject({
            value: "opus",
            label: "Opus 5.5",
            group: "Latest versions",
        });
        expect(choices.find((choice) => choice.value === "claude-fable-5-1")).toMatchObject({
            label: "Fable 5.1",
            group: "Pinned versions",
        });
        // Each once, though two accounts offer it.
        expect(values(choices).filter((value) => value === "sonnet")).toHaveLength(1);
    });

    it("keeps showing a model chosen before that the agent offers no longer", () => {
        const choices = namingModelChoices(agent("codex", ["gpt-5.5"]), "gone-model");
        expect(values(choices)).toEqual(["", "gone-model", "gpt-5.5"]);
        expect(choices[1]).toEqual({ value: "gone-model", label: "gone-model" });
    });
});

describe("sideModelChoices", () => {
    it("offers the session's own model first, then the agent's models", () => {
        expect(sideModelChoices(agent("codex", ["gpt-5.5", "gpt-mini"]), undefined)).toEqual([
            { value: "", label: "The session's model" },
            { value: "gpt-5.5", label: "gpt-5.5" },
            { value: "gpt-mini", label: "gpt-mini" },
        ]);
        const picked = sideModelChoices(agent("opencode", ["a/b"], "a/b"), undefined);
        expect(picked[0]).toEqual({ value: "", label: "The session's model" });
        expect(sideModelChoices(claude, undefined)[1]).toMatchObject({ label: "Opus 5.5" });
    });

    it("keeps showing a model chosen before that the agent offers no longer", () => {
        const choices = sideModelChoices(agent("codex", ["gpt-5.5"]), "gone-model");
        expect(values(choices)).toEqual(["", "gone-model", "gpt-5.5"]);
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
