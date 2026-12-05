import { useEffect, useState } from "react";
import { api } from "../api";
import type { Costs, Coverage, Usage } from "../api/types";
import { placeName } from "../chats";
import { useStore } from "../store";
import {
    coverageNote,
    formatBytes,
    formatCost,
    formatCpu,
    formatUsd,
    putAwayDetail,
    totalBytes,
    worktreeBytes,
    worktreeCount,
    worktreeGroups,
} from "../usage";
import { useWords } from "../useWords";
import { ActivityCharts } from "./ActivityCharts";
import { CleanupSettings } from "./CleanupSettings";
import { UsageFold } from "./UsageFold";

/**
 * How many worktrees of tasks not put away are listed before the rest are summed up in one
 * line. Those of tasks put away are summed up in a line of their own.
 */
const LISTED = 8;

/** What Swarmed takes up on disk, and what it and its agents are using right now. */
export function UsageSettings() {
    const words = useWords();
    const report = useStore((state) => state.report);
    const [usage, setUsage] = useState<Usage | null>(null);
    const [measuring, setMeasuring] = useState(false);
    const measure = () => {
        setMeasuring(true);
        api.usage()
            .then(setUsage)
            .catch(report)
            .finally(() => setMeasuring(false));
    };
    // biome-ignore lint/correctness/useExhaustiveDependencies: measured once, when the settings open
    useEffect(measure, []);

    return (
        <>
            <CostFigures />
            <ActivityCharts />
            <section className="settings-group" aria-label="Storage and activity">
                <h3>Storage and activity</h3>
                <div className="settings-row">
                    <p className="settings-hint">
                        {usage
                            ? `${formatBytes(totalBytes(usage))} on disk in all. Worktrees are your tasks' checkouts, with whatever was built in them.`
                            : `Measuring the ${words.terms.worktrees}…`}
                    </p>
                    <button type="button" className="button" disabled={measuring} onClick={measure}>
                        {measuring ? "Measuring…" : "Measure again"}
                    </button>
                </div>
                {usage && <Figures usage={usage} />}
            </section>
            <CleanupSettings onCleaned={measure} />
        </>
    );
}

/**
 * What the agents say their work has cost: today, this week, in all, and by task. A figure
 * some turns said no cost for says how many it covers.
 */
function CostFigures() {
    const words = useWords();
    const [costs, setCosts] = useState<Costs | null>(null);
    useEffect(() => {
        // Not being able to read them is no reason to interrupt the settings.
        api.costs().then(setCosts, () => undefined);
    }, []);
    if (!costs) {
        return null;
    }
    const turns = words.turns.toLowerCase();
    const spans: [name: string, usd: number, coverage: Coverage][] = [
        ["Today", costs.today, costs.coverage.today],
        ["Last 7 days", costs.week, costs.coverage.week],
        ["In all", costs.total, costs.coverage.total],
    ];
    return (
        <section className="settings-group" aria-label="Cost">
            <h3>Cost</h3>
            <p className="settings-hint">
                As the agents report it, at API prices. On a subscription this is what the work
                would have cost, not what you paid. Codex, Cursor and Antigravity report no cost,
                and Grok Build none on some sign-ins: their {turns} are left out, and a figure says
                how many it covers.
            </p>
            <dl className="usage">
                {spans.map(([name, usd, coverage]) => (
                    <Figure key={name} name={name} detail={coverageNote(coverage, turns)}>
                        {formatCost(usd, coverage)}
                    </Figure>
                ))}
                {costs.tasks.map((task) => (
                    <Figure
                        key={`${task.project}/${task.task}`}
                        name={`${placeName(task.project, words)} / ${task.task}`}
                        detail={words.terms.task}
                    >
                        {formatUsd(task.usd)}
                    </Figure>
                ))}
            </dl>
        </section>
    );
}

/**
 * The figures measured: what Swarmed keeps, then the worktrees folded under one line with
 * their total, then what removals left and what runs now. Folded, the worktrees' line still
 * says how many there are and what they take up together.
 */
function Figures({ usage }: { usage: Usage }) {
    const words = useWords();
    return (
        <>
            <KeptFigures usage={usage} />
            {usage.worktrees.length > 0 && (
                <UsageFold
                    name={`Storage by ${words.terms.worktree}`}
                    detail={worktreeCount(usage.worktrees, words.terms)}
                    figure={formatBytes(worktreeBytes(usage.worktrees))}
                >
                    <WorktreeFigures worktrees={usage.worktrees} />
                </UsageFold>
            )}
            <RemovedAndRunning usage={usage} />
        </>
    );
}

/** What Swarmed keeps in its data directory. */
function KeptFigures({ usage }: { usage: Usage }) {
    const words = useWords();
    return (
        <dl className="usage">
            <Figure name="Conversations" detail={`${usage.events.toLocaleString()} events`}>
                {formatBytes(usage.database_bytes)}
            </Figure>
            <Figure name="Notes">{formatBytes(usage.notes_bytes)}</Figure>
            <Figure name="Images" detail="pasted, and returned by tools">
                {formatBytes(usage.images_bytes)}
            </Figure>
            <Figure name="Checkpoints" detail="what each turn changed">
                {formatBytes(usage.checkpoints_bytes)}
            </Figure>
            <Figure name="Browsers" detail={`each ${words.terms.task}'s own Chrome`}>
                {formatBytes(usage.browsers_bytes)}
            </Figure>
            {usage.repolore_bytes > 0 && (
                <Figure name="repolore" detail="the built-in's settings and index">
                    {formatBytes(usage.repolore_bytes)}
                </Figure>
            )}
        </dl>
    );
}

/** The worktrees one by one, then the rest summed up, then those of tasks put away. */
function WorktreeFigures({ worktrees }: { worktrees: Usage["worktrees"] }) {
    const words = useWords();
    const { listed, rest, putAway } = worktreeGroups(worktrees, LISTED);
    return (
        <dl className="usage">
            {listed.map((worktree) => (
                <Figure
                    key={worktree.path}
                    name={`${placeName(worktree.project, words)} / ${worktree.task}`}
                    detail={words.terms.worktree}
                >
                    {worktree.bytes === null ? "not measured" : formatBytes(worktree.bytes)}
                </Figure>
            ))}
            {rest.length > 0 && (
                <Figure name={`${rest.length} more ${words.terms.worktrees}`}>
                    {formatBytes(worktreeBytes(rest))}
                </Figure>
            )}
            {putAway.length > 0 && (
                <Figure
                    name={`Put away ${words.terms.tasks}`}
                    detail={putAwayDetail(putAway, words.terms)}
                >
                    {formatBytes(worktreeBytes(putAway))}
                </Figure>
            )}
        </dl>
    );
}

/** What removals left behind, and what Swarmed and its agents use right now. */
function RemovedAndRunning({ usage }: { usage: Usage }) {
    const words = useWords();
    return (
        <dl className="usage">
            {usage.removed_bytes > 0 && (
                <Figure
                    name={`Removed ${words.terms.tasks}`}
                    detail={`${words.terms.worktrees} not deleted yet, or that could not be`}
                >
                    {formatBytes(usage.removed_bytes)}
                </Figure>
            )}
            <Figure
                name="Running now"
                detail={`Swarmed and what it started, ${usage.running.processes} processes`}
            >
                {formatBytes(usage.running.memory_bytes)}, {formatCpu(usage.running.cpu_percent)} of
                a core
            </Figure>
            {usage.sessions.map((session) => (
                <Figure
                    key={session.session_id}
                    name={session.title || words.untitled}
                    detail={words.terms.agent}
                >
                    {formatBytes(session.memory_bytes)}, {formatCpu(session.cpu_percent)}
                </Figure>
            ))}
        </dl>
    );
}

interface FigureProps {
    name: string;
    detail?: string | null;
    children: React.ReactNode;
}

function Figure({ name, detail, children }: FigureProps) {
    return (
        <div className="usage-row">
            <dt>
                <span className="usage-name">{name}</span>
                {detail && <span className="usage-detail">{detail}</span>}
            </dt>
            <dd>{children}</dd>
        </div>
    );
}
