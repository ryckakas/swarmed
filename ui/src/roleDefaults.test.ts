import { describe, expect, it } from "vitest";
import { MOCK_ROLES } from "./api/mockRoles";
import type { AgentInfo } from "./api/types";
import {
    roleModelChoices,
    roleStartsInChoices,
    startsInOffered,
    withRoleDefault,
} from "./roleDefaults";

const agent = (id: string, models: string[]): AgentInfo => ({
    id,
    name: id,
    models,
    default_model: null,
    hears_mid_turn: false,
    sends_to_background: false,
    usage: null,
});

describe("roleModelChoices", () => {
    it("offers every agent's models once, after leaving it to the agent", () => {
        const agents = [agent("claude", ["opus", "fable"]), agent("codex", ["gpt-5.5", "opus"])];
        expect(roleModelChoices(agents, null)).toEqual([
            ["", "Agent's model"],
            ["opus", "Opus"],
            ["fable", "Fable"],
            ["gpt-5.5", "gpt-5.5"],
        ]);
    });

    it("keeps showing a model chosen before that no agent offers now", () => {
        const choices = roleModelChoices([agent("claude", ["opus"])], "gone-model");
        expect(choices.map(([value]) => value)).toEqual(["", "opus", "gone-model"]);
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
