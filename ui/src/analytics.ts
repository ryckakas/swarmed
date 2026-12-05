import type { TurnStats } from "./api/types";
import { formatDuration } from "./turns";
import { counted, formatCost, formatUsd } from "./usage";

// What the sessions did, shaped for drawing. Pure, so it can be tested.

/** What a chart measures. */
export type Metric = "usd" | "duration_ms" | "turns";

export const METRICS: [Metric, string][] = [
    ["usd", "Cost"],
    ["duration_ms", "Time"],
    ["turns", "Turns"],
];

/** How many models get a colour of their own; the rest are drawn together. */
export const MAX_SERIES = 5;

/** What the models beyond the first few are drawn and listed as. */
export const OTHER = "Other";

/** A value of a metric as people read it. */
export function formatMetric(metric: Metric, value: number): string {
    if (metric === "usd") {
        return formatUsd(value);
    }
    return metric === "turns" ? value.toLocaleString("en-US") : formatDuration(value);
}

/** A day as `YYYY-MM-DD` in local time, which is how the core names days. */
export function dayOf(date: Date): string {
    const part = (value: number) => String(value).padStart(2, "0");
    return `${date.getFullYear()}-${part(date.getMonth() + 1)}-${part(date.getDate())}`;
}

/** The last `count` days up to and including `today`, the oldest first. */
export function lastDays(today: Date, count: number): string[] {
    return Array.from({ length: count }, (_, index) => {
        const day = new Date(today.getFullYear(), today.getMonth(), today.getDate());
        day.setDate(day.getDate() - (count - 1 - index));
        return dayOf(day);
    });
}

/**
 * The models that get a colour, in the order they first appear in everything that was ever
 * counted. A model keeps its place, and so its colour, whatever range or metric is shown.
 */
export function seriesOf(stats: TurnStats[]): string[] {
    const seen = [...new Set(stats.map((entry) => entry.model))];
    return seen.length > MAX_SERIES ? [...seen.slice(0, MAX_SERIES - 1), OTHER] : seen;
}

/** The series a model is drawn in. */
function seriesIndex(series: string[], model: string): number {
    const own = series.indexOf(model);
    return own === -1 ? series.indexOf(OTHER) : own;
}

export interface DayColumn {
    day: string;
    /** One value for each series, in their order. */
    values: number[];
    total: number;
    /** The day's turns whose agent said no cost, which a cost leaves out. */
    unpriced: number;
}

/** One column for each of `days`, with what each series adds to it. */
export function columns(
    stats: TurnStats[],
    days: string[],
    series: string[],
    metric: Metric,
): DayColumn[] {
    const byDay = new Map(days.map((day) => [day, series.map(() => 0)]));
    const unpriced = new Map<string, number>();
    for (const entry of stats) {
        const values = byDay.get(entry.day);
        const at = seriesIndex(series, entry.model);
        if (values && at !== -1) {
            values[at] = (values[at] ?? 0) + entry[metric];
        }
        unpriced.set(entry.day, (unpriced.get(entry.day) ?? 0) + entry.turns - entry.priced);
    }
    return days.map((day) => {
        const values = byDay.get(day) ?? [];
        const total = values.reduce((sum, value) => sum + value, 0);
        return { day, values, total, unpriced: unpriced.get(day) ?? 0 };
    });
}

export interface ModelRow {
    model: string;
    agent: string;
    turns: number;
    failed: number;
    usd: number;
    /** How many of the turns said what they cost. */
    priced: number;
    duration_ms: number;
}

/** The days' figures added up for each model of each agent, the most expensive first. */
export function byModel(stats: TurnStats[], days: string[]): ModelRow[] {
    const within = new Set(days);
    const rows = new Map<string, ModelRow>();
    for (const entry of stats.filter((one) => within.has(one.day))) {
        const key = `${entry.agent}\n${entry.model}`;
        const row = rows.get(key) ?? {
            model: entry.model,
            agent: entry.agent,
            turns: 0,
            failed: 0,
            usd: 0,
            priced: 0,
            duration_ms: 0,
        };
        row.turns += entry.turns;
        row.failed += entry.failed;
        row.usd += entry.usd;
        row.priced += entry.priced;
        row.duration_ms += entry.duration_ms;
        rows.set(key, row);
    }
    return [...rows.values()].sort((a, b) => b.usd - a.usd || b.turns - a.turns);
}

/** The rows' turns added up: how many ended, and how many said what they cost. */
export function rowsCoverage(rows: ModelRow[]): { turns: number; priced: number } {
    return {
        turns: rows.reduce((sum, row) => sum + row.turns, 0),
        priced: rows.reduce((sum, row) => sum + row.priced, 0),
    };
}

/**
 * A model's cost in the table: "not reported" where its agent said none, and how many of its
 * turns the sum covers where only some said one, as Grok Build on a sign-in it prices nothing
 * for.
 */
export function rowCost(row: ModelRow): string {
    if (row.priced > 0 && row.priced < row.turns) {
        return `${formatUsd(row.usd)} (${counted(row.priced)} of ${counted(row.turns)})`;
    }
    return formatCost(row.usd, row);
}

/**
 * What the cost of the days shown leaves out, where some turns have no cost, and whose: the
 * agents with turns that have none. That need not be the agent's doing: Swarmed ends a turn
 * without a cost itself, as when the agent no longer ran. `null` where every turn has one.
 * `turns` is what a turn is called, in lower case.
 */
export function costNote(rows: ModelRow[], turns: string): string | null {
    const { turns: count, priced } = rowsCoverage(rows);
    if (priced >= count) {
        return null;
    }
    const silent = [
        ...new Set(rows.filter((row) => row.priced < row.turns).map((row) => row.agent)),
    ];
    const who = silent.join(", ");
    if (priced === 0) {
        return `No cost was reported for these ${turns} (${who}).`;
    }
    return `The cost covers ${counted(priced)} of ${counted(count)} ${turns}: none was reported for the rest (${who}).`;
}

/**
 * What the line folding the model table says of it: how many models the rows name, each once
 * however many agents ran it ("3 models"), or the one model's name, which the chart has no key
 * for.
 */
export function modelsDetail(rows: ModelRow[], terms: { models: string }): string {
    const models = [...new Set(rows.map((row) => row.model))];
    const [only] = models;
    return models.length === 1 && only !== undefined ? only : `${models.length} ${terms.models}`;
}

/**
 * The chart's key: each model with its colour, and for a cost, apart, those none of whose
 * turns in the days shown said one, which the chart draws nothing of. One model needs no key:
 * the line folding the table names it.
 */
export function legendOf(
    series: string[],
    rows: ModelRow[],
    metric: Metric,
): { keyed: { name: string; index: number }[]; silent: string[] } {
    if (series.length < 2) {
        return { keyed: [], silent: [] };
    }
    const silent = (index: number) => {
        const own = rows.filter((row) => seriesIndex(series, row.model) === index);
        const { turns, priced } = rowsCoverage(own);
        return metric === "usd" && turns > 0 && priced === 0;
    };
    const all = series.map((name, index) => ({ name, index }));
    return {
        keyed: all.filter(({ index }) => !silent(index)),
        silent: all.filter(({ index }) => silent(index)).map(({ name }) => name),
    };
}

/** A round number at or above `max` for the top of the axis, so its ticks read easily. */
export function axisTop(max: number): number {
    if (max <= 0) {
        return 1;
    }
    const magnitude = 10 ** Math.floor(Math.log10(max));
    const step = [1, 2, 2.5, 5, 10].find((candidate) => candidate * magnitude >= max) ?? 10;
    return step * magnitude;
}

/** A day as an axis label: `20 Nov`. */
export function dayLabel(day: string): string {
    const [, month, date] = day.split("-").map(Number);
    const names = [
        "Jan",
        "Feb",
        "Mar",
        "Apr",
        "May",
        "Jun",
        "Jul",
        "Aug",
        "Sep",
        "Oct",
        "Nov",
        "Dec",
    ];
    return `${date} ${names[(month ?? 1) - 1] ?? ""}`;
}
