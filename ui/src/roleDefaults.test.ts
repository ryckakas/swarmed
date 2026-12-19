import { describe, expect, it } from "vitest";
import { CLAUDE_MODELS, plainAgent, WORK_MODELS } from "./api/mockAgents";
import { MOCK_ROLES } from "./api/mockRoles";
import type { AgentInfo } from "./api/types";
import {
    roleEffortChoices,
    roleModelChoice,
    roleModelChoices,
    roleStartsInChoices,
    startsInOffered,
    withRoleDefault,
} from "./roleDefaults";

const agent = (id: string, models: string[]): AgentInfo => plainAgent(id, id, models, null);

/** Claude Code as the sample has it: the main account's models, and a shorter list on `work`. */
const claude: AgentInfo = {
    ...agent("claude", []),
    models: CLAUDE_MODELS.models.slice(0, 2),
    model_default: CLAUDE_MODELS.default,
    account_models: { work: WORK_MODELS },
};

const values = (choices: { value: string }[]) => choices.map((choice) => choice.value);
const efforts = (choices: [string, string][]) => choices.map(([effort]) => effort);

describe("roleModelChoices", () => {
    it("offers every agent's models on every account once, after leaving it to the agent", () => {
        const choices = roleModelChoices([claude, agent("codex", ["gpt-5.5", "opus"])], null);
        expect(values(choices)).toEqual([
            "",
            "opus",
            "fable",
            "sonnet",
            "haiku",
            "gpt-5.5",
            "claude-sonnet-5",
            "claude-haiku-4-5-20251001",
        ]);
        // Named as the first agent to offer it names it, the pinned ones under their heading.
        expect(choices[1]).toMatchObject({ label: "Opus 5.5", group: "Latest versions" });
        expect(choices.at(-1)).toMatchObject({ label: "Haiku 4.5", group: "Pinned versions" });
        expect(choices[0]).toEqual({ value: "", label: "Agent's model" });
    });

    it("keeps showing a model chosen before that no agent offers now", () => {
        const choices = roleModelChoices([agent("claude", ["opus"])], "gone-model");
        expect(values(choices)).toEqual(["", "gone-model", "opus"]);
    });
});

describe("roleEffortChoices", () => {
    it("offers every effort on the agent's model or one not known", () => {
        expect(roleEffortChoices([claude], undefined, undefined)).toHaveLength(6);
        expect(roleEffortChoices([claude], "gone-model", undefined)).toHaveLength(6);
    });

    it("offers only what the model takes, and none on one that takes none", () => {
        const opus48 = { ...claude, models: CLAUDE_MODELS.models };
        expect(efforts(roleEffortChoices([opus48], "claude-opus-4-8", undefined))).toEqual([
            "",
            "low",
            "medium",
            "high",
            "max",
        ]);
        // One chosen before that it does not take is still shown.
        expect(roleEffortChoices([opus48], "claude-opus-4-8", "xhigh")).toHaveLength(6);
        expect(roleEffortChoices([claude], "claude-haiku-4-5-20251001", "high")).toEqual([]);
    });

    it("leaves the effort to the agent once a model that does not take it is chosen", () => {
        expect(roleModelChoice([claude], "claude-haiku-4-5-20251001", "high")).toEqual({
            model: "claude-haiku-4-5-20251001",
            effort: "",
        });
        expect(roleModelChoice([claude], "sonnet", "high")).toEqual({
            model: "sonnet",
            effort: "high",
        });
        expect(roleModelChoice([claude], "", "xhigh")).toEqual({ model: "", effort: "xhigh" });
    });
});

describe("withRoleDefault", () => {
    it("sets a role's model or effort and keeps the other and the other roles", () => {
        const kept = { planner: { effort: "high" as const } };
        const model = withRoleDefault(kept, "reviewer", { model: "fable" });
        expect(model).toEqual({ planner: { effort: "high" }, reviewer: { model: "fable" } });
        const both = withRoleDefault(model, "reviewer", { effort: "medium" });
        expect(both.reviewer).toEqual({ model: "fable", effort: "medium" });
    });

    it("takes a role out once neither is chosen", () => {
        const kept = { reviewer: { model: "fable" } };
        expect(withRoleDefault(kept, "reviewer", { model: "" })).toEqual({});
        expect(withRoleDefault(undefined, "reviewer", { effort: "" })).toEqual({});
    });

    it("keeps a role with only the mode it starts in, and takes it out once that goes", () => {
        const plan = withRoleDefault(undefined, "reviewer", { supervision: "plan" });
        expect(plan).toEqual({ reviewer: { supervision: "plan" } });
        const model = withRoleDefault(plan, "reviewer", { model: "fable" });
        expect(model.reviewer).toEqual({ model: "fable", supervision: "plan" });
        const back = withRoleDefault(model, "reviewer", { supervision: "" });
        expect(back).toEqual({ reviewer: { model: "fable" } });
        expect(withRoleDefault(plan, "reviewer", { supervision: "" })).toEqual({});
    });
});

describe("the mode a role starts in", () => {
    it("is offered only on a role that holds one", () => {
        const offered = MOCK_ROLES.filter(startsInOffered).map((role) => role.name);
        expect(offered).toEqual(["architect", "planner", "reviewer"]);
    });

    it("offers the role's own, then plan mode and Auto", () => {
        expect(roleStartsInChoices("auto")).toEqual([
            ["", "Default (Auto mode)"],
            ["plan", "Plan mode"],
            ["auto", "Auto mode"],
        ]);
        expect(roleStartsInChoices("plan")[0]).toEqual(["", "Default (Plan mode)"]);
    });
});
