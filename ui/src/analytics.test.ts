import { describe, expect, it } from "vitest";
import {
    axisTop,
    byModel,
    columns,
    costNote,
    dayLabel,
    formatMetric,
    lastDays,
    legendOf,
    type ModelRow,
    modelsDetail,
    OTHER,
    rowCost,
    rowsCoverage,
    seriesOf,
} from "./analytics";
import type { TurnStats } from "./api/types";

const entry = (day: string, model: string, extra: Partial<TurnStats> = {}): TurnStats => ({
    day,
    project: "demo",
    task: "one",
    agent: "claude",
    model,
    turns: 1,
    failed: 0,
    usd: 1,
    priced: 1,
    duration_ms: 1000,
    ...extra,
});

describe("lastDays", () => {
    it("ends today and crosses a month's end", () => {
        expect(lastDays(new Date(2026, 10, 2), 4)).toEqual([
            "2026-10-30",
            "2026-10-31",
            "2026-11-01",
            "2026-11-02",
        ]);
    });
});

describe("seriesOf", () => {
    it("keeps the models in the order they first appear", () => {
        const stats = [entry("d1", "opus"), entry("d1", "haiku"), entry("d2", "opus")];
        expect(seriesOf(stats)).toEqual(["opus", "haiku"]);
    });

    it("draws the models beyond the first few together", () => {
        const stats = ["a", "b", "c", "d", "e", "f"].map((model) => entry("d1", model));
        expect(seriesOf(stats)).toEqual(["a", "b", "c", "d", OTHER]);
    });
});

describe("columns", () => {
    it("has a column for every day, empty ones too, and folds the rest into Other", () => {
        const stats = [
            entry("2026-11-19", "opus", { usd: 2 }),
            entry("2026-11-19", "haiku", { usd: 0.5 }),
            entry("2026-11-19", "rare", { usd: 0.25 }),
            entry("2026-11-01", "opus", { usd: 9 }),
        ];
        const shown = columns(stats, ["2026-11-18", "2026-11-19"], ["opus", "haiku", OTHER], "usd");
        expect(shown).toEqual([
            { day: "2026-11-18", values: [0, 0, 0], total: 0, unpriced: 0 },
            { day: "2026-11-19", values: [2, 0.5, 0.25], total: 2.75, unpriced: 0 },
        ]);
    });

    it("counts the turns of a day that said no cost, which its cost leaves out", () => {
        const stats = [
            entry("2026-11-19", "opus", { usd: 2, turns: 3, priced: 3 }),
            entry("2026-11-19", "gpt", { usd: 0, turns: 4, priced: 0 }),
            entry("2026-11-19", "grok", { usd: 0.5, turns: 3, priced: 2 }),
        ];
        const [shown] = columns(stats, ["2026-11-19"], ["opus", "gpt", "grok"], "usd");
        expect(shown).toEqual({
            day: "2026-11-19",
            values: [2, 0, 0.5],
            total: 2.5,
            unpriced: 5,
        });
    });
});

describe("byModel", () => {
    it("adds up the days shown for each model of each agent, the most expensive first", () => {
        const stats = [
            entry("d1", "haiku", { usd: 1, turns: 2 }),
            entry("d2", "haiku", { usd: 1, failed: 1 }),
            entry("d1", "opus", { usd: 5 }),
            entry("d0", "opus", { usd: 50 }),
        ];
        const rows = byModel(stats, ["d1", "d2"]);
        expect(rows.map((row) => [row.model, row.usd, row.turns, row.failed])).toEqual([
            ["opus", 5, 1, 0],
            ["haiku", 2, 3, 1],
        ]);
    });

    it("adds up how many turns said what they cost", () => {
        const stats = [
            entry("d1", "grok", { agent: "grok", turns: 3, priced: 2 }),
            entry("d2", "grok", { agent: "grok", turns: 2, priced: 0 }),
        ];
        expect(byModel(stats, ["d1", "d2"]).map((row) => [row.turns, row.priced])).toEqual([
            [5, 2],
        ]);
    });
});

describe("what a cost leaves out", () => {
    const row = (agent: string, turns: number, priced: number, usd: number): ModelRow => ({
        model: `${agent}-model`,
        agent,
        turns,
        failed: 0,
        usd,
        priced,
        duration_ms: 0,
    });

    it("says not reported for a model whose agent said no cost, never a cost of nothing", () => {
        expect(rowCost(row("codex", 12, 0, 0))).toBe("not reported");
        expect(rowCost(row("opencode", 12, 12, 0))).toBe("$0.00");
        expect(rowCost(row("claude", 12, 12, 3.5))).toBe("$3.50");
        expect(rowCost(row("grok", 40, 31, 3.2))).toBe("$3.20 (31 of 40)");
    });

    it("names the agents whose turns the cost leaves out, and how many", () => {
        const rows = [row("claude", 30, 30, 9), row("codex", 12, 0, 0), row("grok", 10, 8, 1)];
        expect(rowsCoverage(rows)).toEqual({ turns: 52, priced: 38 });
        expect(costNote(rows, "turns")).toBe(
            "The cost covers 38 of 52 turns: none was reported for the rest (codex, grok).",
        );
        expect(costNote([row("codex", 12, 0, 0)], "turns")).toBe(
            "No cost was reported for these turns (codex).",
        );
        expect(costNote([row("claude", 30, 30, 9)], "turns")).toBeNull();
        expect(costNote([], "turns")).toBeNull();
    });
});

describe("modelsDetail", () => {
    const terms = { models: "models" };

    it("counts each model once, however many agents ran it", () => {
        const stats = [
            entry("d1", "opus"),
            entry("d1", "opus", { agent: "opencode" }),
            entry("d1", "haiku"),
        ];
        const rows = byModel(stats, ["d1"]);
        expect(rows).toHaveLength(3);
        expect(modelsDetail(rows, terms)).toBe("2 models");
    });

    it("names the one model, which the chart has no key for", () => {
        const rows = byModel([entry("d1", "opus"), entry("d2", "opus")], ["d1", "d2"]);
        expect(modelsDetail(rows, terms)).toBe("opus");
    });
});

describe("legendOf", () => {
    const stats = [
        entry("d1", "opus"),
        entry("d1", "gpt", { agent: "codex", usd: 0, priced: 0 }),
        entry("d1", "grok", { agent: "grok", usd: 0, priced: 0 }),
    ];
    const series = seriesOf(stats);
    const rows = byModel(stats, ["d1"]);

    it("keys every model by its colour for time and turns", () => {
        const legend = legendOf(series, rows, "turns");
        expect(legend.keyed.map((key) => key.name)).toEqual(["opus", "gpt", "grok"]);
        expect(legend.silent).toEqual([]);
    });

    it("puts the models that reported no cost apart for a cost", () => {
        const legend = legendOf(series, rows, "usd");
        expect(legend.keyed).toEqual([{ name: "opus", index: 0 }]);
        expect(legend.silent).toEqual(["gpt", "grok"]);
    });

    it("keys nothing for one model, which the table's line names", () => {
        const one = [entry("d1", "opus")];
        expect(legendOf(seriesOf(one), byModel(one, ["d1"]), "usd")).toEqual({
            keyed: [],
            silent: [],
        });
    });
});

describe("the axis and its labels", () => {
    it("tops the axis at a round number at or above the largest column", () => {
        expect(axisTop(0)).toBe(1);
        expect(axisTop(0.34)).toBe(0.5);
        expect(axisTop(7)).toBe(10);
        expect(axisTop(180)).toBe(200);
        expect(axisTop(250)).toBe(250);
    });

    it("names days and values as people read them", () => {
        expect(dayLabel("2026-11-05")).toBe("5 Nov");
        expect(formatMetric("usd", 1.5)).toBe("$1.50");
        expect(formatMetric("turns", 1200)).toBe("1,200");
        expect(formatMetric("duration_ms", 72_000)).toBe("1m 12s");
    });
});
