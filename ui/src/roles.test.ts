import { describe, expect, it } from "vitest";
import { createMockApi, sampleProjects } from "./api/mock";
import { MOCK_ROLES } from "./api/mockRoles";
import type { RoleDefault, Supervision } from "./api/types";
import {
    handsOnIn,
    handsPlanOn,
    heldSaid,
    planKeptSaid,
    roleAbout,
    roleBrings,
    roleChangedSaid,
    roleChosen,
    roleHolds,
    roleOptions,
} from "./roles";
import { applySessionEvent, findSession } from "./tree";
import { wordsFor } from "./wording";

const plain = wordsFor("plain");
const swarm = wordsFor("swarm");
const label = (supervision: Supervision) => `${supervision} mode`;

describe("what a role brings to a new session", () => {
    const model = (value: string) => ({ value, name: value, description: "", efforts: null });
    const offered = { models: [model("opus"), model("haiku")], default: null } as never;
    const brings = (name: string | null, reviewer: Partial<RoleDefault>) =>
        roleBrings(name, { reviewer: reviewer as RoleDefault }, offered);

    it("is its default model and effort", () => {
        expect(brings("reviewer", { model: "haiku", effort: "low" })).toEqual({
            model: "haiku",
            effort: "low",
        });
    });

    it("passes over a model the account does not offer, and brings the effort all the same", () => {
        expect(brings("reviewer", { model: "opus[1m]", effort: "low" })).toEqual({
            model: null,
            effort: "low",
        });
    });

    it("is nothing without a role, for one with no defaults, and before they are read", () => {
        const nothing = { model: null, effort: null };
        expect(brings(null, { model: "haiku" })).toEqual(nothing);
        expect(brings("planner", { model: "haiku" })).toEqual(nothing);
        expect(brings("reviewer", {})).toEqual(nothing);
        expect(roleBrings("reviewer", undefined, offered)).toEqual(nothing);
    });
});

describe("the role menu", () => {
    it("offers none, then every role, and keeps one it does not know", () => {
        expect(roleOptions(MOCK_ROLES, null, plain)).toEqual([
            ["", "No role"],
            ["architect", "Architect"],
            ["planner", "Planner"],
            ["implementer", "Implementer"],
            ["reviewer", "Reviewer"],
        ]);
        const kept = roleOptions(MOCK_ROLES, "tester", plain);
        expect(kept[1]).toEqual(["tester", "Tester"]);
        expect(kept).toHaveLength(6);
        expect(roleOptions(MOCK_ROLES, "planner", swarm)[2]).toEqual(["planner", "Broodkeeper"]);
    });

    it("reads its choice back, none included", () => {
        expect(roleChosen("")).toBeNull();
        expect(roleChosen("reviewer")).toBe("reviewer");
    });

    it("says what a role is for, and a role it does not know by its name", () => {
        expect(roleAbout("planner", MOCK_ROLES, plain)).toMatch(/^Planner: plans one part/);
        expect(roleAbout("tester", MOCK_ROLES, plain)).toBe("Tester");
    });
});

describe("a change of role", () => {
    it("says the role from here on and the one before", () => {
        const change = { role: "implementer", previous: "reviewer" };
        expect(roleChangedSaid(change, plain)).toBe(
            "Implementer from here on, no longer Reviewer.",
        );
        expect(roleChangedSaid({ role: null, previous: "planner" }, plain)).toBe(
            "No role from here on, no longer Planner.",
        );
        expect(roleChangedSaid({ role: "architect", previous: null }, swarm)).toBe(
            "Queen from here on.",
        );
    });

    it("reaches the session in the tree", () => {
        const changed = applySessionEvent(sampleProjects(), {
            session_id: 1,
            status: null,
            event: { type: "role_changed", role: "planner", previous: null },
        });
        expect(findSession(changed, 1)?.role).toBe("planner");
        expect(findSession(changed, 2)?.role).toBeNull();
    });

    it("words a role's short form for a row in every style", () => {
        expect(plain.roleShort("implementer")).toBe("impl");
        expect(swarm.roleShort("reviewer")).toBe("guard");
        expect(plain.roleShort("tester")).toBe("tester");
    });
});

describe("what a role keeps its session to", () => {
    it("holds a role that changes no files in its own mode, Auto only on Claude Code", () => {
        expect(roleHolds("architect", MOCK_ROLES, undefined, "claude")).toBe("plan");
        expect(roleHolds("planner", MOCK_ROLES, undefined, "claude")).toBe("plan");
        expect(roleHolds("reviewer", MOCK_ROLES, undefined, "claude")).toBe("auto");
        expect(roleHolds("reviewer", MOCK_ROLES, undefined, "codex")).toBe("plan");
        expect(roleHolds("implementer", MOCK_ROLES, undefined, "claude")).toBeNull();
        expect(roleHolds(null, MOCK_ROLES, undefined, "claude")).toBeNull();
        expect(roleHolds("tester", MOCK_ROLES, undefined, "claude")).toBeNull();
    });

    it("holds the plan or Auto Role defaults choose, and passes over any other", () => {
        const defaults: Record<string, RoleDefault> = {
            architect: { supervision: "bypass" },
            planner: { supervision: "auto", model: "fable" },
            reviewer: { supervision: "plan" },
            implementer: { supervision: "auto" },
        };
        expect(roleHolds("planner", MOCK_ROLES, defaults, "claude")).toBe("auto");
        expect(roleHolds("planner", MOCK_ROLES, defaults, "codex")).toBe("plan");
        expect(roleHolds("reviewer", MOCK_ROLES, defaults, "claude")).toBe("plan");
        // Never asking is not a mode a role starts in, and asking neither: the role's own holds.
        expect(roleHolds("architect", MOCK_ROLES, defaults, "claude")).toBe("plan");
        const asking = { reviewer: { supervision: "ask" as const } };
        expect(roleHolds("reviewer", MOCK_ROLES, asking, "claude")).toBe("auto");
        // A role that holds no supervision is not given one.
        expect(roleHolds("implementer", MOCK_ROLES, defaults, "claude")).toBeNull();
        expect(roleHolds("reviewer", MOCK_ROLES, { reviewer: { model: "opus" } }, "claude")).toBe(
            "auto",
        );
    });

    it("has such a role hand its plan on once approved, in the mode its role names", () => {
        expect(handsPlanOn("architect", MOCK_ROLES)).toBe(true);
        expect(handsPlanOn("reviewer", MOCK_ROLES)).toBe(true);
        expect(handsPlanOn("implementer", MOCK_ROLES)).toBe(false);
        expect(handsPlanOn(null, MOCK_ROLES)).toBe(false);
        // Those that start and follow sessions leave plan mode; a reviewer stays.
        expect(handsOnIn("architect", MOCK_ROLES)).toBe("auto");
        expect(handsOnIn("planner", MOCK_ROLES)).toBe("auto");
        expect(handsOnIn("reviewer", MOCK_ROLES)).toBeNull();
        expect(handsOnIn("implementer", MOCK_ROLES)).toBeNull();
        expect(handsOnIn("tester", MOCK_ROLES)).toBeNull();
        expect(plain.planKept("Reviewer")).toMatch(
            /^Reviewer: once approved, it stays in plan mode/,
        );
        expect(swarm.roleHolds("Broodkeeper", "plan", "Plan mode")).toMatch(
            /^Broodkeeper: starts in plan mode, or its agent's read-only mode, and touches nothing\. Change it once the spawn hatches, or in Role defaults\.$/,
        );
        expect(swarm.roleHolds("Sentinel", "auto", "Auto mode")).toBe(
            "Sentinel: starts in auto mode and touches nothing. Change it once the spawn hatches, or in Role defaults.",
        );
    });

    it("says so in the new-task view's menu and the plan's prompt", () => {
        expect(heldSaid("planner", "plan", plain, label)).toMatch(
            /^Planner: starts in plan mode, or its agent's read-only mode, and changes no files\./,
        );
        expect(heldSaid("reviewer", "auto", plain, label)).toBe(
            "Reviewer: starts in auto mode and changes no files. Change it once the session runs, or in Role defaults.",
        );
        expect(heldSaid("implementer", null, plain, label)).toBeNull();
        expect(heldSaid(null, null, plain, label)).toBeNull();
        expect(planKeptSaid("reviewer", MOCK_ROLES, swarm, label)).toMatch(
            /^Sentinel: once approved, it stays in plan mode/,
        );
        expect(planKeptSaid("planner", MOCK_ROLES, plain, label)).toMatch(
            /^Planner: once approved, plan mode ends \(auto mode\) so that it starts and follows/,
        );
        expect(planKeptSaid("implementer", MOCK_ROLES, plain, label)).toBeNull();
    });
});

describe("the sample's roles", () => {
    it("hold a session in plan mode and put back what it had, unless the user chose", async () => {
        const api = createMockApi();
        const tree = await api.overview();
        expect(findSession(tree, 13)?.supervision).toBe("plan");
        // The sample's implementer.
        expect(findSession(tree, 11)?.supervision).toBe("ask");
        expect((await api.sessionSetRole(11, "reviewer")).supervision).toBe("auto");
        expect((await api.sessionSetRole(11, "implementer")).supervision).toBe("ask");
        await api.sessionSetRole(11, "planner");
        const settings = {
            model: null,
            supervision: "auto" as const,
            effort: null,
            fast: false,
            compact_window: null,
        };
        await api.sessionConfigure(11, settings);
        expect((await api.sessionSetRole(11, null)).supervision).toBe("auto");
    });

    it("hold a reviewer in plan mode on another agent, or where Role defaults say so", async () => {
        const api = createMockApi();
        // The sample's Codex session.
        expect((await api.sessionSetRole(2, "reviewer")).supervision).toBe("plan");
        const settings = await api.settings();
        await api.setSettings({
            ...settings,
            role_defaults: { reviewer: { supervision: "plan" } },
        });
        expect((await api.sessionSetRole(11, "reviewer")).supervision).toBe("plan");
        await api.setSettings({ ...settings, role_defaults: { planner: { supervision: "auto" } } });
        expect((await api.sessionSetRole(11, "planner")).supervision).toBe("auto");
    });

    it("hold a session again for its role once it moves to another agent", async () => {
        const api = createMockApi();
        // The sample's implementer, on Claude Code and asking before commands.
        expect((await api.sessionSetRole(11, "reviewer")).supervision).toBe("auto");
        expect((await api.sessionSetAgent(11, "codex")).supervision).toBe("plan");
        expect((await api.sessionSetAgent(11, "claude")).supervision).toBe("auto");
        // What the role took the place of is kept through the moves.
        expect((await api.sessionSetRole(11, null)).supervision).toBe("ask");
        // A session with no role keeps its own.
        expect((await api.sessionSetAgent(11, "codex")).supervision).toBe("ask");
        // A planner put in Auto by hand stays so: it holds plan mode on either agent.
        await api.sessionSetAgent(11, "claude");
        expect((await api.sessionSetRole(11, "planner")).supervision).toBe("plan");
        const auto = {
            model: null,
            supervision: "auto" as const,
            effort: null,
            fast: false,
            compact_window: null,
        };
        await api.sessionConfigure(11, auto);
        expect((await api.sessionSetAgent(11, "codex")).supervision).toBe("auto");
    });

    it("are set as the core sets them, recorded only once something was said", async () => {
        const api = createMockApi();
        const tree = await api.overview();
        const planner = findSession(tree, 13);
        expect(planner?.role).toBe("planner");
        expect(findSession(tree, 9)?.role).toBe("architect");
        await expect(api.sessionSetRole(13, "boss")).rejects.toThrow("no role called `boss`");
        const reviewer = await api.sessionSetRole(13, "reviewer");
        expect(reviewer.role).toBe("reviewer");
        expect(await api.roles()).toEqual(MOCK_ROLES);
    });
});
