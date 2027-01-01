import { describe, expect, it } from "vitest";
import { plainAgent } from "../api/mockAgents";
import { MOCK_ROLES } from "../api/mockRoles";
import type { AgentInfo, ModelInfo, RoleDefault } from "../api/types";
import { CLAUDE } from "../claude";
import { type NewChoices, NO_CHOICES } from "../phoneNew";
import { wordsFor } from "../wording";
import {
    type NewRead,
    type RepositoryRead,
    settingsLine,
    settingsOf,
    setupChosen,
} from "./newSettings";

const plain = wordsFor("plain");
const model = (value: string, name: string, efforts: ModelInfo["efforts"]) =>
    ({ value, name, description: "", efforts }) as ModelInfo;
const AGENT: AgentInfo = {
    ...plainAgent(CLAUDE, "Claude Code", [], null),
    models: [model("opus", "Opus 5.6", ["low", "high"]), model("haiku", "Haiku 5.5", [])],
};
const REPOSITORY = {
    branches: {
        choices: { base: "origin/main", existing: ["feature/vat"] },
        loading: false,
    },
    environments: { names: [], usual: null },
    accounts: [],
    usualAccount: null,
} as unknown as RepositoryRead;
const OTHERS = ["codex", "grok", "opencode", "antigravity", "goose"];
const READ: NewRead = {
    agents: [AGENT, ...OTHERS.map((id) => plainAgent(id, id, [], null))],
    notInstalled: [],
    roles: MOCK_ROLES,
    roleDefaults: undefined,
    usualMode: "auto",
    elsewhere: true,
    usualEffort: null,
    account: null,
    repository: REPOSITORY,
};
const reviewer = (brings: Partial<RoleDefault>): NewRead => ({
    ...READ,
    roleDefaults: { reviewer: brings as RoleDefault },
});
const chosen = (change: Partial<NewChoices>): NewChoices => ({ ...NO_CHOICES, ...change });
const line = (change: Partial<NewChoices>, read = READ) =>
    settingsLine(chosen(change), read, plain);
const setting = (id: string, change: Partial<NewChoices>, read = READ) =>
    settingsOf(chosen(change), read, plain).find((one) => one.id === id);

describe("the line that stands for the settings", () => {
    it("says all that is chosen, and what is left open", () => {
        expect(line({})).toBe("Default model · Auto mode · No role · New branch from origin/main");
        expect(line({ model: "opus", effort: "high", branch: "feature/vat" })).toMatch(
            /^Opus 5\.6 · High.* · Auto mode · No role · .*feature\/vat$/,
        );
    });

    it("has nothing of a repository for what has none", () => {
        expect(line({}, { ...READ, repository: null })).toBe("Default model · Auto mode · No role");
    });

    it("names what the role brings where that is left open, and whose it is", () => {
        const read = reviewer({ model: "opus", effort: "low" });
        expect(line({ role: "reviewer" }, read)).toMatch(
            /^Opus 5\.6 and low.*, by the Reviewer role · /,
        );
        // The user's own wins.
        expect(line({ role: "reviewer", model: "haiku" }, read)).toMatch(/^Haiku 5\.5 · Auto/);
    });

    it("names the default where the role's model is not offered here", () => {
        const read = reviewer({ model: "gone" });
        expect(line({ role: "reviewer" }, read)).toMatch(/^Default model · /);
        expect(setting("model", { role: "reviewer" }, read)?.said).toBe("Default model");
    });
});

describe("the rows of the settings", () => {
    it("have a mode the role holds as held, with why", () => {
        const mode = setting("mode", { role: "planner", supervision: "auto" });
        expect(mode?.said).toBe("Plan mode");
        expect(mode?.held).toContain("Planner");
        expect(setting("mode", { supervision: "auto" })?.held).toBeNull();
    });

    it("have no effort for a model that takes none", () => {
        expect(setting("effort", { model: "haiku" })).toBeUndefined();
        expect(setting("effort", { model: "opus" })).toBeDefined();
    });

    it("have no branch for a task on a pull request's own", () => {
        const read = { ...READ, repository: { ...REPOSITORY, branches: null } };
        expect(setting("branch", {}, read)).toBeUndefined();
    });

    it("each change what they say", () => {
        expect(setting("role", {})?.change("")).toEqual({ role: null });
        expect(setting("role", {})?.change("planner")).toEqual({ role: "planner" });
        expect(setting("effort", {})?.change("")).toEqual({ effort: null });
        expect(setting("mode", {})?.change("plan")).toEqual({ supervision: "plan" });
        expect(setting("branch", {})?.change("feature/vat")).toEqual({ branch: "feature/vat" });
    });
});

describe("a mode in which the agent would ask nothing", () => {
    const [ask, auto] = ["Ask before commands", "Auto mode"];
    /** What is shown of the mode, on its row and in the line, and what is sent. */
    const mode = (change: Partial<NewChoices>, read = READ) => {
        const said = setting("mode", change, read)?.said;
        expect(line(change, read).split(" · ")).toContain(said);
        return [said, setupChosen(chosen(change), read).supervision];
    };

    it("is asking, shown and sent, and is itself again on an agent that asks in it", () => {
        for (const supervision of [null, "auto"] as const) {
            expect(mode({ supervision })).toEqual([auto, "auto"]);
            for (const agent of ["grok", "opencode", "antigravity", "goose"]) {
                expect(mode({ supervision, agent })).toEqual([ask, "ask"]);
            }
            expect(mode({ supervision, agent: "codex" })).toEqual([auto, "auto"]);
        }
        const offered = setting("mode", { agent: "grok" })?.choices;
        expect(offered?.map(({ label }) => label)).toEqual([ask]);
    });

    it("is asking where the role holds it for later too", () => {
        const setup = setupChosen(chosen({ agent: "grok", role: "planner" }), READ);
        expect(setup).toMatchObject({ role: "planner", supervision: "ask" });
        expect(setting("mode", { agent: "grok", role: "planner" })?.said).toBe("Plan mode");
    });

    it("stays as it is in the Mac's own window", () => {
        const mac = { ...READ, elsewhere: false };
        expect(mode({ agent: "grok" }, mac)).toEqual([auto, "auto"]);
        const offered = setting("mode", { agent: "grok" }, mac)?.choices;
        expect(offered?.map(({ label }) => label)).toEqual([ask, auto]);
    });
});

describe("what a session is made with", () => {
    it("leaves to the core what is left open, the role's own too", () => {
        const read = reviewer({ model: "opus", effort: "low" });
        expect(setupChosen(chosen({ role: "reviewer" }), read)).toMatchObject({
            agent: null,
            model: null,
            effort: null,
            supervision: "auto",
            role: "reviewer",
        });
    });

    it("has no effort the model does not take", () => {
        const setup = setupChosen(chosen({ model: "haiku", effort: "high" }), READ);
        expect(setup).toMatchObject({ model: "haiku", effort: null });
    });
});
