import { describe, expect, it } from "vitest";
import { plainAgent } from "../api/mockAgents";
import type { AgentInfo, Supervision } from "../api/types";
import {
    afterPlan,
    planToggled,
    supervisionChoices,
    takesCompactWindow,
    takesEffort,
    takesFast,
    takesPlan,
    WORKER_CHOICES,
} from "./options";

/** Agent `id` as the core says what it can do. */
const agent = (id: string) => plainAgent(id, id, [], null);
const agents = (...ids: string[]) => ids.map(agent);

describe("takesEffort, takesFast and takesPlan", () => {
    it("follow what the core says of each agent", () => {
        const thinking = agents("claude", "codex", "antigravity", "grok", "cursor");
        expect(thinking.every(takesEffort)).toBe(true);
        expect(takesEffort(agent("opencode"))).toBe(false);
        expect(agents("codex", "cursor").every(takesFast)).toBe(true);
        expect(agents("claude", "opencode", "antigravity", "grok").some(takesFast)).toBe(false);
        expect(agents("claude", "cursor").every(takesPlan)).toBe(true);
        expect(agents("codex", "opencode", "antigravity", "grok").some(takesPlan)).toBe(false);
    });

    it("offer none to an agent set up by hand, nor to one that is not known", () => {
        for (const one of [agent("goose"), undefined]) {
            expect(takesEffort(one)).toBe(false);
            expect(takesFast(one)).toBe(false);
            expect(takesPlan(one)).toBe(false);
            expect(takesCompactWindow(one)).toBe(false);
        }
    });
});

describe("planToggled", () => {
    const claude = agent("claude");
    const settings = {
        model: "opus",
        supervision: "auto" as Supervision,
        effort: "high" as const,
        fast: true,
        compact_window: 1_000_000,
    };

    it("changes only the supervision, keeping fast mode and every other setting", () => {
        for (const elsewhere of [false, true]) {
            const planning = { ...settings, supervision: "plan" as Supervision };
            expect(planToggled(settings, claude, "auto", elsewhere)).toEqual(planning);
            expect(planToggled(planning, claude, "auto", elsewhere)).toEqual(settings);
        }
    });

    it("leaves plan mode for the way new sessions start, or asking before commands", () => {
        const planning = { ...settings, supervision: "plan" as Supervision };
        expect(planToggled(planning, claude, "bypass", false).supervision).toBe("bypass");
        expect(planToggled(planning, claude, "plan", false).supervision).toBe("ask");
        expect(planToggled(planning, claude, undefined, false).supervision).toBe("ask");
    });

    it("asks after a plan elsewhere where the agent would ask nothing", () => {
        const goesOn = (one: AgentInfo | undefined, elsewhere: boolean) =>
            (["auto", "bypass", "plan"] as const).map((usual) => afterPlan(usual, one, elsewhere));
        expect(goesOn(claude, true)).toEqual(["auto", "ask", "ask"]);
        for (const one of [agent("goose"), undefined]) {
            expect(goesOn(one, true)).toEqual(["ask", "ask", "ask"]);
            expect(goesOn(one, false)).toEqual(["auto", "bypass", "ask"]);
        }
    });
});

describe("supervisionChoices", () => {
    const offered = (agentId: string, current?: Supervision) =>
        supervisionChoices(current, agent(agentId)).map(([choice]) => choice);

    it("offers plan mode to Claude Code and Cursor", () => {
        expect(offered("claude")).toEqual(["ask", "auto", "plan"]);
        expect(offered("cursor")).toEqual(["ask", "auto", "plan"]);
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

    it("says in a window elsewhere that never asking is set only on the Mac", () => {
        const names = (elsewhere: boolean) =>
            supervisionChoices("bypass", agent("claude"), elsewhere).map(([, name]) => name);
        expect(names(false).at(-1)).toBe("Never ask");
        expect(names(true).at(-1)).toBe("Never ask (set only on the Mac)");
        expect(names(true).slice(0, -1)).toEqual(names(false).slice(0, -1));
    });

    it("offers Auto elsewhere only on an agent that asks in it", () => {
        const names = (agentId: string, elsewhere: boolean, current?: Supervision) =>
            supervisionChoices(current, agent(agentId), elsewhere).map(([, name]) => name);
        const [ask, auto, plan] = ["Ask before commands", "Auto mode", "Plan mode"];
        expect(names("claude", true)).toEqual([ask, auto, plan]);
        expect(names("codex", true)).toEqual([ask, auto]);
        for (const agentId of ["opencode", "antigravity", "grok", "goose"]) {
            expect(names(agentId, true)).toEqual([ask]);
            expect(names(agentId, true, "auto")).toEqual([ask, `${auto} (set only on the Mac)`]);
            expect(names(agentId, false, "auto")).toEqual([ask, auto]);
        }
    });

    it("is for an agent that is not known as for one set up by hand", () => {
        for (const elsewhere of [false, true]) {
            for (const current of [undefined, "auto", "plan", "bypass"] as const) {
                expect(supervisionChoices(current, undefined, elsewhere)).toEqual(
                    supervisionChoices(current, agent("goose"), elsewhere),
                );
            }
        }
        const offeredElsewhere = supervisionChoices(undefined, undefined, true);
        expect(offeredElsewhere.map(([choice]) => choice)).toEqual(["ask"]);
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
