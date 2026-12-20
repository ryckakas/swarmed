import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import { CLAUDE_MODELS } from "./api/mockAgents";
import type { AgentEvent } from "./api/types";
import {
    appliedEffort,
    asksToCompact,
    COMPACT_WINDOWS,
    type ContextUsage,
    compacting,
    compactsSaid,
    compactText,
    contextBreakdown,
    contextTone,
    contextUsage,
    formatTokens,
    movedItem,
    offersCompact,
    SINCE_BREAKDOWN,
    type StatusSource,
    statusParts,
    tokensUsed,
    withItem,
} from "./statusline";

function source(extra: Partial<StatusSource> = {}): StatusSource {
    const task = sampleProjects()[0]?.tasks[0];
    const session = task?.sessions[0];
    if (!(task && session)) {
        throw new Error("the sample data has no session");
    }
    return { session, task, events: [], changes: null, ...extra };
}

const done = (cost: number | null): AgentEvent => ({
    type: "turn_done",
    is_error: false,
    result: null,
    cost_usd: cost,
});

describe("statusParts", () => {
    it("shows the chosen pieces in the chosen order and skips what is not known yet", () => {
        const parts = statusParts(["cost", "changes", "branch"], source());
        expect(parts.map(({ item, text }) => [item, text])).toEqual([
            ["branch", "you/fix-login-redirect"],
        ]);
    });

    it("totals the changes and takes the cost from the latest turn that reported one", () => {
        const parts = statusParts(
            ["changes", "cost"],
            source({
                events: [done(0.1), done(0.31), done(null)],
                changes: [
                    { path: "a", kind: "modified", added: 9, removed: 2 },
                    { path: "b.png", kind: "added", added: null, removed: null },
                ],
            }),
        );
        expect(parts.map((part) => part.text)).toEqual(["2 files +9 −2", "$0.31"]);
        // Additions and removals are runs of their own, so they can be coloured apart.
        expect(parts[0]?.runs).toEqual([
            ["2 files ", "plain"],
            ["+9", "added"],
            [" ", "plain"],
            ["−2", "removed"],
        ]);
    });

    it("prefers the model the agent reported over the one the session was set to", () => {
        const init: AgentEvent = {
            type: "init",
            agent_session_id: "a",
            model: "claude-opus-5-5",
            permission_mode: "auto",
            api_key_source: "none",
            mcp_servers: [],
            skills: 0,
            slash_commands: [],
        };
        expect(statusParts(["model"], source({ events: [init] }))[0]?.runs[0]).toEqual([
            "claude-opus-5-5",
            "plain",
        ]);
    });

    it("names the model as its agent names it on the session's account, else as it is", () => {
        const init: AgentEvent = {
            type: "init",
            agent_session_id: "a",
            model: "claude-fable-5-2",
            permission_mode: "default",
            api_key_source: "none",
            mcp_servers: [],
            skills: 0,
            slash_commands: [],
        };
        const named = { models: CLAUDE_MODELS };
        // A full id reported, through the alias that stands for it.
        expect(statusParts(["model"], source({ events: [init], ...named }))[0]?.text).toBe(
            "Fable 5.2",
        );
        const base = source(named);
        const pinned = { ...base, session: { ...base.session, model: "claude-opus-4-8" } };
        expect(statusParts(["model"], pinned)[0]?.text).toBe("Opus 4.8");
        const gone = { ...base, session: { ...base.session, model: "opusplan" } };
        expect(statusParts(["model"], gone)[0]?.text).toBe("opusplan");
    });

    it("shows a chosen effort in the model's badge, after a bar", () => {
        const base = source({});
        const high = {
            ...base,
            session: { ...base.session, model: "opus", effort: "high" as const },
        };
        expect(statusParts(["model"], high)[0]?.runs).toEqual([
            ["opus", "plain"],
            [" | ", "quiet"],
            ["high", "plain"],
        ]);
        // Without a choice it is what the agent reports its default comes to.
        const unset = { ...base, session: { ...base.session, model: "opus", effort: null } };
        expect(statusParts(["model"], unset)[0]?.text).toBe("opus");
        const reported: AgentEvent = { type: "applied", model: "claude-opus-5-5", effort: "xhigh" };
        const told = { ...unset, events: [reported] };
        expect(statusParts(["model"], told)[0]?.text).toBe("claude-opus-5-5 | xhigh");
        // Before the agent has said, it is what its default came to the last time.
        const usual = { ...unset, usualEffort: "high" };
        expect(statusParts(["model"], usual)[0]?.text).toBe("opus | high");
        expect(statusParts(["model"], { ...told, usualEffort: "high" })[0]?.text).toBe(
            "claude-opus-5-5 | xhigh",
        );
        // A session on the agent's default model has no name to show yet, only the effort.
        const unnamed = { ...usual, session: { ...base.session, model: null, effort: null } };
        expect(statusParts(["model"], unnamed)[0]?.text).toBe("high");
    });
});

describe("the context window", () => {
    const usage = (used: number): AgentEvent => ({
        type: "context_usage",
        used,
        max: 1_000_000,
        categories: [
            { name: "Free space", tokens: 937_371, kind: "free" },
            { name: "Skills", tokens: 9904, kind: "used" },
            { name: "MCP tools (deferred)", tokens: 129_532, kind: "deferred" },
            { name: "Messages", tokens: 9171, kind: "used" },
            { name: "Nothing", tokens: 0, kind: "used" },
            { name: "Autocompact buffer", tokens: 33_000, kind: "buffer" },
        ],
    });

    it("is shown as a share of the window, and stands out when nearly full", () => {
        const calm = statusParts(["context"], source({ events: [usage(29_629)] }));
        expect(calm[0]?.text).toBe("3% of 1M");
        expect(calm[0]?.runs[0]).toEqual(["3%", "plain"]);
        const full = statusParts(["context"], source({ events: [usage(29_629), usage(850_000)] }));
        expect(full[0]?.runs[0]).toEqual(["85%", "removed"]);
    });

    it("is left out until the agent has reported it", () => {
        expect(statusParts(["context"], source())).toEqual([]);
    });

    it("lists what is used first, largest first, then the buffer, the free space, the rest", () => {
        const latest = contextUsage([usage(29_629)]);
        expect(latest && contextBreakdown(latest).map((category) => category.name)).toEqual([
            "Skills",
            "Messages",
            "Autocompact buffer",
            "Free space",
            "MCP tools (deferred)",
        ]);
    });

    it("moves with each request while a turn runs, keeping the last report's window", () => {
        const now = (used: number): AgentEvent => ({ type: "context_now", used });
        const said: AgentEvent = { type: "text", text: "Reading the tests." };
        const events = [usage(29_629), now(41_000), said, now(52_629)];
        const latest = contextUsage(events);
        expect(latest?.used).toBe(52_629);
        expect(latest?.max).toBe(1_000_000);
        expect(statusParts(["context"], source({ events }))[0]?.text).toBe("5% of 1M");
        // What came since is a part of its own, out of the free space.
        const parts = latest ? contextBreakdown(latest) : [];
        expect(parts.find((part) => part.name === SINCE_BREAKDOWN)?.tokens).toBe(23_000);
        expect(parts.find((part) => part.name === "Free space")?.tokens).toBe(914_371);
        // The next report stands for the counts before it.
        const reported = contextUsage([...events, usage(53_100)]);
        expect(reported?.used).toBe(53_100);
        expect(reported?.categories.some((part) => part.name === SINCE_BREAKDOWN)).toBe(false);
    });

    it("needs a report to measure a count against, and adds no part for one lower", () => {
        expect(contextUsage([{ type: "context_now", used: 41_000 }])).toBeNull();
        const lower = contextUsage([usage(29_629), { type: "context_now", used: 29_000 }]);
        expect(lower?.used).toBe(29_000);
        expect(lower?.categories).toHaveLength(6);
    });

    it("writes token counts the short way", () => {
        expect([937, 9171, 29_629, 129_532, 1_000_000].map(formatTokens)).toEqual([
            "937",
            "9.2k",
            "29.6k",
            "130k",
            "1M",
        ]);
    });
});

describe("compacting the context", () => {
    const report = (extra: Partial<ContextUsage> = {}): ContextUsage => ({
        type: "context_usage",
        used: 120_000,
        max: 400_000,
        categories: [],
        ...extra,
    });
    const said = (text: string): AgentEvent => ({ type: "user_message", text });
    const done: AgentEvent = { type: "turn_done", is_error: false, result: null, cost_usd: null };

    it("is nearly full from the share the badge turns at", () => {
        expect([0, 79, 80, 100, 130].map(contextTone)).toEqual([
            "calm",
            "calm",
            "full",
            "full",
            "full",
        ]);
    });

    it("offers Auto and three sizes", () => {
        expect(COMPACT_WINDOWS.map(({ tokens, label }) => [tokens, label])).toEqual([
            [null, "Auto"],
            [200_000, "200K"],
            [400_000, "400K"],
            [1_000_000, "1M"],
        ]);
    });

    it("says where it compacts, that it does not, or nothing where the agent does not say", () => {
        expect(compactsSaid(report({ compact_at: 367_000, auto_compact: true }))).toBe(
            "Compacts near 367k",
        );
        expect(compactsSaid(report({ auto_compact: false }))).toBe("Auto-compact is off");
        expect(compactsSaid(report())).toBeNull();
    });

    it("is asked for with /compact, and what to keep after it", () => {
        expect(compactText("")).toBe("/compact");
        expect(compactText("   ")).toBe("/compact");
        expect(compactText("  the plan and its open questions ")).toBe(
            "/compact the plan and its open questions",
        );
        expect(
            ["/compact", "/compact keep x", "  /compact", "/compact\nx"].map(asksToCompact),
        ).toEqual([true, true, true, true]);
        expect(["/compacting", "please /compact", "/context", ""].map(asksToCompact)).toEqual([
            false,
            false,
            false,
            false,
        ]);
    });

    it("is offered where the agent's commands send compact on", () => {
        const prompt = { name: "compact", kind: "prompt" as const, note: "" };
        expect(offersCompact([{ ...prompt, name: "review" }, prompt])).toBe(true);
        expect(offersCompact([{ ...prompt, name: "review" }])).toBe(false);
        expect(offersCompact([{ ...prompt, kind: "terminal", note: "Not here." }])).toBe(false);
        expect(offersCompact([])).toBe(false);
    });

    it("runs while the agent works on a /compact, or said it compacts, until it is done", () => {
        expect(compacting([said("/compact")], "working")).toBe(true);
        expect(compacting([said("/compact keep the plan")], "working")).toBe(true);
        // Only while the agent works: a /compact that is over, or not begun, is not running.
        expect(compacting([said("/compact")], "idle")).toBe(false);
        expect(compacting([said("/compact"), { type: "compacted", auto: false }], "working")).toBe(
            false,
        );
        expect(compacting([said("/compact"), done], "working")).toBe(false);
        // A turn that compacts by itself midway, as the agent says.
        const midway: AgentEvent[] = [
            said("read everything"),
            { type: "text", text: "Reading." },
            { type: "compacting", running: true },
        ];
        expect(compacting(midway, "working")).toBe(true);
        expect(compacting([...midway, { type: "compacting", running: false }], "working")).toBe(
            false,
        );
        expect(compacting([said("read everything")], "working")).toBe(false);
        // An earlier turn's compaction is over.
        expect(compacting([said("/compact"), done, said("go on")], "working")).toBe(false);
        expect(compacting([], "working")).toBe(false);
    });
});

describe("withItem", () => {
    it("adds a piece at the end and removes it again", () => {
        expect(withItem(["branch"], "cost", true)).toEqual(["branch", "cost"]);
        expect(withItem(["branch", "cost"], "branch", false)).toEqual(["cost"]);
        expect(withItem(["branch"], "branch", true)).toEqual(["branch"]);
    });
});

describe("appliedEffort", () => {
    it("is what the agent last reported, and nothing before it has", () => {
        const told: AgentEvent[] = [
            { type: "applied", model: "m", effort: "low" },
            { type: "applied", model: "m", effort: "xhigh" },
        ];
        expect(appliedEffort(told)).toBe("xhigh");
        expect(appliedEffort([])).toBeNull();
        expect(appliedEffort(undefined)).toBeNull();
    });
});

describe("movedItem", () => {
    it("moves a piece one place and leaves the ends where they are", () => {
        expect(movedItem(["branch", "cost", "model"], "cost", -1)).toEqual([
            "cost",
            "branch",
            "model",
        ]);
        expect(movedItem(["branch", "cost", "model"], "cost", 1)).toEqual([
            "branch",
            "model",
            "cost",
        ]);
        const items = ["branch", "cost"] as const;
        expect(movedItem([...items], "branch", -1)).toEqual(items);
        expect(movedItem([...items], "cost", 1)).toEqual(items);
        expect(movedItem([...items], "agent", 1)).toEqual(items);
    });
});

describe("the time worked", () => {
    it("adds the running turn to the finished ones and shows nothing before any", () => {
        const took: AgentEvent = {
            type: "turn_done",
            is_error: false,
            result: null,
            cost_usd: null,
            duration_ms: 61_000,
        };
        expect(statusParts(["duration"], source())).toEqual([]);
        const parts = statusParts(["duration"], source({ events: [took], running: 9_000 }));
        expect(parts.map((part) => part.text)).toEqual(["1m 10s"]);
    });
});

describe("the tokens used", () => {
    const told = (input: number, output: number): AgentEvent => ({
        type: "turn_done",
        is_error: false,
        result: null,
        cost_usd: null,
        tokens: { input, output },
    });

    it("adds up the turns that said, and the one under way", () => {
        const events = [told(1000, 20), done(null), told(500, 5)];
        expect(tokensUsed(events, null)).toEqual({ input: 1500, output: 25 });
        expect(tokensUsed(events, { input: 10, output: 1 })).toEqual({ input: 1510, output: 26 });
        expect(tokensUsed([done(null)], { input: 10, output: 1 })).toEqual({
            input: 10,
            output: 1,
        });
        // Nothing said any: no piece, rather than a count of nothing.
        expect(tokensUsed([done(null)], null)).toBeNull();
    });

    it("are a piece of their own, shown once any turn said", () => {
        expect(statusParts(["tokens"], source({ events: [done(0.1)] }))).toEqual([]);
        const parts = statusParts(
            ["tokens"],
            source({ events: [told(43_790, 97)], runningTokens: { input: 1200, output: 13 } }),
        );
        expect(parts.map((part) => part.text)).toEqual(["45.1k tokens"]);
    });
});
