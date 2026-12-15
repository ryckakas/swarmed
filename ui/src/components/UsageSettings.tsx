import { type KeyboardEvent, useEffect, useState } from "react";
import { api } from "../api";
import type { Costs, Coverage, LimitWarnings, Settings, TurnStats } from "../api/types";
import { placeName } from "../chats";
import { steppedChoice } from "../choices";
import { shownUsageTab, type UsageTab, usageTabs } from "../settingsMenu";
import { useStore } from "../store";
import {
    coverageSaid,
    coverageShare,
    formatCost,
    formatUsd,
    taskCostsSaid,
    warningMarks,
    warningScaleSaid,
} from "../usage";
import { useWords } from "../useWords";
import { ActivityCharts } from "./ActivityCharts";
import { CleanupSettings, useWhenEnded } from "./CleanupSettings";
import { DiskSettings, useDisk } from "./DiskSettings";
import { LIMIT_WARNINGS } from "./options";
import { Segmented } from "./Segmented";
import { Switch } from "./Switch";
import { PartHead, UsageFold } from "./UsageFold";

/**
 * Storage and activity, in five parts each a tab of its own: the usage warnings, the cost, the
 * activity, what is on disk and the clean-up. Cost and the activity show once there are figures
 * for them. The part on screen is kept in the store, beside the settings' tab. What is on disk
 * is measured each time its part shows, and again when a clean-up ends, whichever part is on
 * screen then.
 */
export function UsageSettings({ settings }: { settings: Settings }) {
    const words = useWords();
    const chosen = useStore((state) => state.usageTab);
    const run = useStore((state) => state.cleaning);
    const costs = useCosts();
    const stats = useStats();
    const disk = useDisk();
    useWhenEnded(run, disk.measure);
    const tabs = usageTabs(words, { cost: costs !== null, activity: (stats?.length ?? 0) > 0 });
    const tab = shownUsageTab(chosen, tabs);
    return (
        <div className="usage-settings">
            <UsageTabs tabs={tabs} tab={tab} />
            <div
                className="usage-panel"
                role="tabpanel"
                id="usage-panel"
                aria-labelledby={`usage-tab-${tab}`}
            >
                {tab === "warnings" && <UsageWarnings settings={settings} />}
                {tab === "cost" && costs && <CostFigures costs={costs} />}
                {tab === "activity" && stats && <ActivityCharts stats={stats} />}
                {tab === "disk" && <DiskSettings disk={disk} />}
                {tab === "cleanup" && <CleanupSettings />}
            </div>
        </div>
    );
}

/** What the agents say their work cost; `null` until read, or where it cannot be. */
function useCosts(): Costs | null {
    const [costs, setCosts] = useState<Costs | null>(null);
    useEffect(() => {
        // Not being able to read them is no reason to interrupt the settings.
        api.costs().then(setCosts, () => undefined);
    }, []);
    return costs;
}

/** What the sessions did, day by day; `null` until read, or where it cannot be. */
function useStats(): TurnStats[] | null {
    const [stats, setStats] = useState<TurnStats[] | null>(null);
    useEffect(() => {
        api.analytics().then(setStats, () => undefined);
    }, []);
    return stats;
}

/**
 * The parts' tabs across the top, under the part's title: left and right move between them,
 * Home and End to the ends, and only the chosen one is a Tab stop. It stays put while the part
 * under it scrolls.
 */
function UsageTabs({ tabs, tab }: { tabs: [UsageTab, string][]; tab: UsageTab }) {
    const showUsageTab = useStore((state) => state.showUsageTab);
    const ids = tabs.map(([id]) => id);
    const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
        // Up and down belong to the settings' own tabs; only these move along the row.
        const key = event.key === "ArrowUp" || event.key === "ArrowDown" ? "" : event.key;
        const next = ids.find((id) => id === steppedChoice(ids, tab, key));
        if (next === undefined) {
            return;
        }
        event.preventDefault();
        showUsageTab(next);
        document.getElementById(`usage-tab-${next}`)?.focus();
    };
    return (
        <div className="usage-tabs">
            <span className="usage-tabs-title">Storage and activity</span>
            <div
                className="usage-tab-list"
                role="tablist"
                aria-label="Storage and activity"
                onKeyDown={onKeyDown}
            >
                {tabs.map(([id, label]) => (
                    <button
                        key={id}
                        type="button"
                        role="tab"
                        id={`usage-tab-${id}`}
                        className="usage-tab"
                        aria-selected={id === tab}
                        aria-controls="usage-panel"
                        tabIndex={id === tab ? 0 : -1}
                        onClick={() => showUsageTab(id)}
                    >
                        {label}
                    </button>
                ))}
            </div>
        </div>
    );
}

/**
 * Which levels of the account's usage the notice at the top of the window says, with a scale
 * of where they are on the way to a limit, whether a session a limit stopped goes on by itself
 * when it resets, and whether it goes on at once on another account. With the usage figures,
 * where someone looking for less of them would look.
 */
function UsageWarnings({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const extra = words.extraUsage.toLowerCase();
    const sessions = words.sessions;
    const session = words.session;
    const title = `Claude Code's ${words.usageLimits.toLowerCase()}`;
    const warnings = `${words.usage} warnings`;
    return (
        <section className="usage-part" aria-label={title}>
            <PartHead title={title} />
            <div className="usage-card">
                <div className="usage-card-part">
                    <div className="settings-row">
                        <div className="usage-said">
                            <p className="settings-label">{warnings}</p>
                            <p className="settings-hint">
                                Which levels of your 5-hour and weekly limits the notice at the top
                                of the window says, in Claude Code {sessions}.
                            </p>
                        </div>
                        <Segmented
                            label={warnings}
                            value={settings.limit_warnings}
                            onChange={(value) =>
                                void change(api, { limit_warnings: value as LimitWarnings })
                            }
                            options={LIMIT_WARNINGS}
                        />
                    </div>
                    <WarningScale level={settings.limit_warnings} extra={extra} />
                    <p className="settings-hint">
                        Frequent: 50%, 75% and 90% used, a limit reached with {extra} paying, and a
                        limit that stops requests. Rare: only from 90% used. None: only requests
                        stopped. Dismissed, it stays away in every {session} until a higher level,
                        until its window resets, or until a limit first reported since reaches a
                        level. The coins at the top of a {session} always show how much is used.
                    </p>
                </div>
                <div className="usage-card-part">
                    <div className="settings-row">
                        <ContinueAfterLimit settings={settings} />
                    </div>
                </div>
                <div className="usage-card-part">
                    <div className="settings-row">
                        <SwitchAccountAfterLimit settings={settings} />
                    </div>
                </div>
            </div>
        </section>
    );
}

/** Whether a session a usage limit stopped goes on by itself once the limit resets. */
function ContinueAfterLimit({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const session = words.session;
    return (
        <>
            <div className="usage-said">
                <p className="settings-label">Continue after a limit</p>
                <p className="settings-hint">
                    A {session} a {words.usage.toLowerCase()} limit stopped goes on by itself when
                    the limit resets: Swarmed sends it “Continue where you stopped.” then, as if you
                    had typed it. Without this, the line where the limit stopped it offers that each
                    time. Writing to the {session}, Stop, or the clock beside it cancels it. Swarmed
                    has to be open at the reset; one that was not sends it when it next opens.
                    Nothing asks Claude Code for its {words.usage.toLowerCase()} to do this.
                </p>
            </div>
            <Switch
                label={`Continue a ${session} by itself when the ${words.usage.toLowerCase()} limit that stopped it resets`}
                checked={settings.continue_after_limit}
                onChange={(on) => void change(api, { continue_after_limit: on })}
            />
        </>
    );
}

/**
 * Whether a session a usage limit stopped goes on at once on another account, with what that
 * changes: a new session in the sidebar, the first left as it is, and the rest of the work paid
 * by another subscription.
 */
function SwitchAccountAfterLimit({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const session = words.session;
    const usage = words.usage.toLowerCase();
    return (
        <>
            <div className="usage-said">
                <p className="settings-label">Switch account after a limit</p>
                <p className="settings-hint">
                    A Claude Code {session} a {usage} limit stopped goes on at once on another of
                    your accounts: the first by name, main among them, that is not known to be at a
                    limit. What this changes: a new {session} appears in the sidebar beside the
                    first, is handed the conversation and sent “Continue where you stopped.”; the
                    first {session} is left as it is; and the rest of the work is paid by the other
                    account's subscription. With Continue after a limit on too, this comes first;
                    when no account is free, the {session} says so and waits for the reset. Swarmed
                    has to be open, and needs a second account, added under Agents. Nothing asks
                    Claude Code for its {usage}: an account is skipped by what Swarmed last heard of
                    it.
                </p>
            </div>
            <Switch
                label={`Go on with another account when a ${usage} limit stops a ${session}`}
                checked={settings.switch_account_after_limit}
                onChange={(on) => void change(api, { switch_account_after_limit: on })}
            />
        </>
    );
}

/** Where the warnings chosen speak up on the way to a limit, and the stop at its end. */
function WarningScale({ level, extra }: { level: LimitWarnings; extra: string }) {
    const marks = warningMarks(level);
    return (
        <div className="warning-scale" role="img" aria-label={warningScaleSaid(level, extra)}>
            <div className="warning-scale-track">
                {marks.map((at) => (
                    <i key={at} className="warning-scale-mark" style={{ left: `${at}%` }} />
                ))}
                <i className="warning-scale-mark warning-scale-stop" />
            </div>
            <div className="warning-scale-labels" aria-hidden="true">
                {marks.map((at) => (
                    <span key={at} style={{ left: `${at}%` }}>
                        {at}%
                    </span>
                ))}
                <span className="warning-scale-stop">stopped</span>
            </div>
        </div>
    );
}

/**
 * What the agents say their work has cost: today, this week and in all, each with how many of
 * its turns said a cost; and by task, folded, the most expensive first.
 */
function CostFigures({ costs }: { costs: Costs }) {
    const words = useWords();
    const turns = words.turns.toLowerCase();
    const spans: [name: string, usd: number, coverage: Coverage][] = [
        ["Today", costs.today, costs.coverage.today],
        ["Last 7 days", costs.week, costs.coverage.week],
        ["In all", costs.total, costs.coverage.total],
    ];
    return (
        <section className="usage-part" aria-label="Cost">
            <PartHead
                title="Cost"
                hint={`At API prices, as the ${words.terms.agents} report it. On a subscription, what the work would have cost, not what you paid.`}
            />
            <div className="cost-cards">
                {spans.map(([name, usd, coverage]) => (
                    <div key={name} className="usage-card cost-card">
                        <span className="cost-card-name">{name}</span>
                        <span className="cost-card-figure">{formatCost(usd, coverage)}</span>
                        <span className="share-bar" aria-hidden="true">
                            <span
                                className="share-bar-fill"
                                style={{ width: `${coverageShare(coverage) * 100}%` }}
                            />
                        </span>
                        <span className="settings-hint">{coverageSaid(coverage, turns)}</span>
                    </div>
                ))}
            </div>
            {costs.tasks.length > 0 && <TaskCosts tasks={costs.tasks} />}
            <p className="settings-hint">
                Codex, Cursor and Antigravity report no cost, and Grok Build none on some sign-ins:
                their {turns} are left out, and a figure says how many it covers.
            </p>
        </section>
    );
}

/** The cost by task, each beside a bar of it, its repository named, folded under their sum. */
function TaskCosts({ tasks }: { tasks: Costs["tasks"] }) {
    const words = useWords();
    const most = Math.max(...tasks.map((task) => task.usd));
    return (
        <div className="usage-card">
            <UsageFold
                name={`Cost per ${words.terms.task}`}
                detail={taskCostsSaid(tasks, words.terms)}
            >
                <ul className="bar-list">
                    {tasks.map((task) => (
                        <li key={`${task.project}/${task.task}`} className="bar-row">
                            <span className="bar-name">
                                {placeName(task.project, words)} / {task.task}
                                <span className="bar-kind">{words.terms.task}</span>
                            </span>
                            <span className="share-bar" aria-hidden="true">
                                <span
                                    className="share-bar-fill"
                                    data-tone="lilac"
                                    style={{ width: `${most > 0 ? (task.usd / most) * 100 : 0}%` }}
                                />
                            </span>
                            <span className="bar-figure">{formatUsd(task.usd)}</span>
                        </li>
                    ))}
                </ul>
            </UsageFold>
        </div>
    );
}
