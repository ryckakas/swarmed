import { type CSSProperties, useMemo, useState } from "react";
import {
    axisTop,
    byModel,
    colourOf,
    columns,
    costNote,
    type DayColumn,
    dayLabel,
    formatMetric,
    lastDays,
    legendOf,
    METRICS,
    type Metric,
    type ModelRow,
    modelsDetail,
    rowCost,
    rowsCoverage,
    type Series,
    seriesOf,
} from "../analytics";
import type { TurnStats } from "../api/types";
import { formatDuration } from "../turns";
import { formatCost } from "../usage";
import { useWords } from "../useWords";
import { capitalized } from "../wording";
import { Segmented } from "./Segmented";
import { PartHead, UsageFold } from "./UsageFold";

/** How far back the chart can look, in days. */
const RANGES = [14, 30, 90];

/** The drawing's own measures, in the units of its view box. */
const VIEW = { width: 640, height: 190, left: 46, bottom: 20, top: 8 };

/** The widest a column is drawn, and the gap the page shows between two stacked parts. */
const MAX_BAR = 26;
const GAP = 2;

/** What draws a part or a swatch in a model's colour. */
function inColour(one: Series): CSSProperties {
    return { "--series": colourOf(one) } as CSSProperties;
}

/**
 * What the sessions did, day by day and model by model: added up, drawn, and listed under a
 * fold, closed at first, so that the totals and the chart read before the list. What the chart
 * measures and how far back it looks are chosen above it.
 */
export function ActivityCharts({ stats }: { stats: TurnStats[] }) {
    const words = useWords();
    const [metric, setMetric] = useState<Metric>("usd");
    const [range, setRange] = useState(14);
    const days = useMemo(() => lastDays(new Date(), range), [range]);
    const series = useMemo(() => seriesOf(stats, days), [stats, days]);
    const shown = columns(stats, days, series, metric);
    const rows = byModel(stats, days);
    return (
        <section className="usage-part activity-charts" aria-label={words.activityTitle}>
            <PartHead title={words.activityTitle}>
                <Segmented
                    label="What the chart measures"
                    value={metric}
                    onChange={(chosen) => setMetric(chosen as Metric)}
                    options={METRICS.map(([id, label]): [Metric, string] => [
                        id,
                        id === "turns" ? words.turns : label,
                    ])}
                />
                <Segmented
                    label="How far back, in days"
                    value={String(range)}
                    onChange={(chosen) => setRange(Number(chosen))}
                    options={RANGES.map((count, at): [string, string] => [
                        String(count),
                        at === 0 ? `${count} days` : String(count),
                    ])}
                />
            </PartHead>
            <div className="usage-card activity-card">
                <div className="activity-top">
                    <Totals rows={rows} />
                    <Legend series={series} rows={rows} metric={metric} />
                </div>
                <Bars columns={shown} series={series} metric={metric} />
                <CostNote rows={rows} />
                <ModelTable rows={rows} />
            </div>
        </section>
    );
}

/** The days shown, added up: three numbers to read before the chart. */
function Totals({ rows }: { rows: ModelRow[] }) {
    const words = useWords();
    const sum = (pick: (row: ModelRow) => number) => rows.reduce((all, row) => all + pick(row), 0);
    const figures: [string, string][] = [
        [
            "Cost",
            formatCost(
                sum((row) => row.usd),
                rowsCoverage(rows),
            ),
        ],
        ["Time", formatDuration(sum((row) => row.duration_ms))],
        [words.turns, sum((row) => row.turns).toLocaleString("en-US")],
    ];
    return (
        <dl className="activity-totals">
            {figures.map(([name, value]) => (
                <div key={name}>
                    <dt>{name}</dt>
                    <dd>{value}</dd>
                </div>
            ))}
        </dl>
    );
}

/** What the cost of the days shown leaves out, where some turns have no cost. */
function CostNote({ rows }: { rows: ModelRow[] }) {
    const words = useWords();
    const note = costNote(rows, words.turns.toLowerCase());
    return note && <p className="settings-hint">{note}</p>;
}

interface BarsProps {
    columns: DayColumn[];
    series: Series[];
    metric: Metric;
}

/** One stacked column a day. The column under the pointer says what it holds. */
function Bars({ columns, series, metric }: BarsProps) {
    const words = useWords();
    const [hovered, setHovered] = useState<number | null>(null);
    const top = axisTop(Math.max(...columns.map((column) => column.total)));
    const plot = {
        width: VIEW.width - VIEW.left,
        height: VIEW.height - VIEW.bottom - VIEW.top,
    };
    const band = plot.width / columns.length;
    const bar = Math.min(MAX_BAR, Math.max(2, band - 4));
    const labelEvery = Math.ceil(columns.length / 7);
    const told = hovered === null ? undefined : columns[hovered];
    return (
        <div className="activity-chart">
            <svg
                viewBox={`0 0 ${VIEW.width} ${VIEW.height}`}
                role="img"
                aria-label={`Each day's total by ${words.terms.model}. The table below holds the same figures.`}
            >
                {[0, 0.5, 1].map((share) => {
                    const y = VIEW.top + plot.height * (1 - share);
                    return (
                        <g key={share}>
                            <line
                                className="activity-grid"
                                x1={VIEW.left}
                                x2={VIEW.width}
                                y1={y}
                                y2={y}
                            />
                            <text
                                className="activity-tick"
                                x={VIEW.left - 6}
                                y={y + 3}
                                textAnchor="end"
                            >
                                {formatMetric(metric, top * share)}
                            </text>
                        </g>
                    );
                })}
                {columns.map((column, index) => {
                    const x = VIEW.left + band * index;
                    return (
                        // biome-ignore lint/a11y/noStaticElementInteractions: the table below is how the keyboard reads these figures
                        <g
                            key={column.day}
                            data-hovered={hovered === index}
                            onMouseEnter={() => setHovered(index)}
                            onMouseLeave={() => setHovered(null)}
                        >
                            <rect
                                className="activity-hit"
                                x={x}
                                y={0}
                                width={band}
                                height={VIEW.height}
                            />
                            <Stack
                                values={column.values}
                                series={series}
                                x={x + (band - bar) / 2}
                                width={bar}
                                scale={plot.height / top}
                                base={VIEW.top + plot.height}
                            />
                            {index % labelEvery === 0 && (
                                <text
                                    className="activity-tick"
                                    x={x + band / 2}
                                    y={VIEW.height - 5}
                                    textAnchor="middle"
                                >
                                    {dayLabel(column.day)}
                                </text>
                            )}
                        </g>
                    );
                })}
            </svg>
            {told && hovered !== null && (
                <Told
                    column={told}
                    series={series}
                    metric={metric}
                    at={(VIEW.left + band * (hovered + 0.5)) / VIEW.width}
                />
            )}
        </div>
    );
}

interface StackProps {
    values: number[];
    series: Series[];
    x: number;
    width: number;
    /** View-box units for one unit of the metric. */
    scale: number;
    /** Where the columns stand. */
    base: number;
}

/** A day's column: one part for each series that did something, with the page showing between. */
function Stack({ values, series, x, width, scale, base }: StackProps) {
    let from = base;
    return series.map((one, index) => {
        const height = (values[index] ?? 0) * scale;
        from -= height;
        if (height <= 0) {
            return null;
        }
        // The gap comes off the top of each part, and never takes a small one away entirely.
        const drawn = Math.max(1, height - GAP);
        return (
            <rect
                key={one.model}
                className="activity-series"
                style={inColour(one)}
                x={x}
                y={from + (height - drawn)}
                width={width}
                height={drawn}
                rx={Math.min(3, drawn / 2)}
            />
        );
    });
}

interface ToldProps {
    column: DayColumn;
    series: Series[];
    metric: Metric;
    /** Where the column is, as a share of the chart's width. */
    at: number;
}

/** What the column under the pointer holds, part by part, and what a cost leaves out. */
function Told({ column, series, metric, at }: ToldProps) {
    const words = useWords();
    const silent = metric === "usd" ? column.unpriced : 0;
    const parts = series
        .map((one, index) => ({ one, value: column.values[index] ?? 0 }))
        .filter((part) => part.value > 0);
    return (
        <div
            className="activity-told"
            style={{ left: `${at * 100}%` }}
            data-side={at > 0.6 ? "left" : "right"}
        >
            <p className="activity-told-day">
                {dayLabel(column.day)}
                <span>{formatMetric(metric, column.total)}</span>
            </p>
            {parts.map(({ one, value }) => (
                <p key={one.model}>
                    <i className="activity-swatch activity-series" style={inColour(one)} />
                    {one.model}
                    <span>{formatMetric(metric, value)}</span>
                </p>
            ))}
            {silent > 0 && (
                <p className="activity-told-silent">
                    {words.turns} without a cost
                    <span>{silent.toLocaleString("en-US")}</span>
                </p>
            )}
            {parts.length === 0 && silent === 0 && <p>Nothing that day.</p>}
        </div>
    );
}

/**
 * Which colour is which model, and for a cost, on a line of their own, the models that reported
 * none, which the chart draws nothing of. One model needs no key: the line folding the table
 * names it.
 */
function Legend({ series, rows, metric }: { series: Series[]; rows: ModelRow[]; metric: Metric }) {
    const { keyed, silent } = legendOf(series, rows, metric);
    if (keyed.length + silent.length === 0) {
        return null;
    }
    return (
        <ul className="activity-legend">
            {keyed.map((one) => (
                <li key={one.model} className="activity-key">
                    <i className="activity-swatch activity-series" style={inColour(one)} />
                    {one.model}
                </li>
            ))}
            {silent.length > 0 && (
                <li className="activity-key">
                    <i className="activity-swatch activity-swatch-silent" />
                    {silent.join(", ")} · no cost reported
                </li>
            )}
        </ul>
    );
}

/** The same days as figures, model by model, folded under how many models there are. */
function ModelTable({ rows }: { rows: ModelRow[] }) {
    const words = useWords();
    if (rows.length === 0) {
        return <p className="settings-hint">Nothing was done in these days.</p>;
    }
    return (
        <UsageFold name={`By ${words.terms.model}`} detail={modelsDetail(rows, words.terms)}>
            <ModelRows rows={rows} />
        </UsageFold>
    );
}

/** The table itself: one row for each model of each agent. */
function ModelRows({ rows }: { rows: ModelRow[] }) {
    const words = useWords();
    return (
        <table className="activity-table">
            <thead>
                <tr>
                    <th scope="col">{capitalized(words.terms.model)}</th>
                    <th scope="col">{capitalized(words.terms.agent)}</th>
                    <th scope="col">{words.turns}</th>
                    <th scope="col">Failed</th>
                    <th scope="col">Time</th>
                    <th scope="col">Cost</th>
                </tr>
            </thead>
            <tbody>
                {rows.map((row) => (
                    <tr key={`${row.agent}/${row.model}`}>
                        <th scope="row">{row.model}</th>
                        <td>{row.agent}</td>
                        <td>{row.turns.toLocaleString("en-US")}</td>
                        <td>{row.failed.toLocaleString("en-US")}</td>
                        <td>{formatDuration(row.duration_ms)}</td>
                        <td>{rowCost(row)}</td>
                    </tr>
                ))}
            </tbody>
        </table>
    );
}
