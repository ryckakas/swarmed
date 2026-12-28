import { describe, expect, it } from "vitest";
import type { Supervision } from "../api/types";
import {
    afterPlan,
    planToggled,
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

describe("planToggled", () => {
    const session = {
        agent: "claude",
        model: "opus",
        supervision: "auto" as Supervision,
        effort: "high" as const,
        fast: true,
        compact_window: 1_000_000,
    };

    const { agent: _, ...settings } = session;

    it("changes only the supervision, keeping fast mode and every other setting", () => {
        for (const elsewhere of [false, true]) {
            const planning = { ...settings, supervision: "plan" as Supervision };
            expect(planToggled(session, "auto", elsewhere)).toEqual(planning);
            expect(planToggled({ ...session, ...planning }, "auto", elsewhere)).toEqual(settings);
        }
    });

    it("leaves plan mode for the way new sessions start, or asking before commands", () => {
        const planning = { ...session, supervision: "plan" as Supervision };
        expect(planToggled(planning, "bypass", false).supervision).toBe("bypass");
        expect(planToggled(planning, "plan", false).supervision).toBe("ask");
        expect(planToggled(planning, undefined, false).supervision).toBe("ask");
    });

    it("asks after a plan elsewhere where the agent would ask nothing", () => {
        const goesOn = (agentId: string, elsewhere: boolean) =>
            (["auto", "bypass", "plan"] as const).map((usual) =>
                afterPlan(usual, agentId, elsewhere),
            );
        expect(goesOn("claude", true)).toEqual(["auto", "ask", "ask"]);
        expect(goesOn("goose", true)).toEqual(["ask", "ask", "ask"]);
        expect(goesOn("goose", false)).toEqual(["auto", "bypass", "ask"]);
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

    it("says in a window elsewhere that never asking is set only on the Mac", () => {
        const names = (elsewhere: boolean) =>
            supervisionChoices("bypass", "claude", elsewhere).map(([, name]) => name);
        expect(names(false).at(-1)).toBe("Never ask");
        expect(names(true).at(-1)).toBe("Never ask (set only on the Mac)");
        expect(names(true).slice(0, -1)).toEqual(names(false).slice(0, -1));
    });

    it("offers Auto elsewhere only on an agent that asks in it", () => {
        const names = (agentId: string, elsewhere: boolean, current?: Supervision) =>
            supervisionChoices(current, agentId, elsewhere).map(([, name]) => name);
        const [ask, auto, plan] = ["Ask before commands", "Auto mode", "Plan mode"];
        expect(names("claude", true)).toEqual([ask, auto, plan]);
        expect(names("codex", true)).toEqual([ask, auto]);
        for (const agentId of ["opencode", "antigravity", "grok", "goose"]) {
            expect(names(agentId, true)).toEqual([ask]);
            expect(names(agentId, true, "auto")).toEqual([ask, `${auto} (set only on the Mac)`]);
            expect(names(agentId, false, "auto")).toEqual([ask, auto]);
        }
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
