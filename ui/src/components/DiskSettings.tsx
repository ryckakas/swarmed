import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { Usage } from "../api/types";
import { placeName } from "../chats";
import { useStore } from "../store";
import {
    diskParts,
    formatBytes,
    formatCpu,
    measuredSaid,
    ownBytes,
    putAwayDetail,
    totalBytes,
    worktreeBytes,
    worktreeCount,
    worktreeGroups,
} from "../usage";
import { useNow } from "../useNow";
import { useWords } from "../useWords";
import { capitalized } from "../wording";
import { ReloadIcon } from "./IconButton";
import { PartHead, UsageFold } from "./UsageFold";

/** How many worktrees are listed one by one before the rest are summed up in one line. */
const LISTED = 8;

/** How often "Measured … ago" reads the clock again. */
const CLOCK_MS = 60_000;

/** What is on disk as last measured, whether it is being measured, since when, and how to. */
export interface Disk {
    usage: Usage | null;
    measuring: boolean;
    /** When the figures shown came, in milliseconds since 1970. */
    measuredAt: number | null;
    measure(): void;
}

/**
 * What is on disk, measured when asked: by On disk each time it shows, and when a clean-up
 * ends. One measure at a time; the figures stay as they are while the next is under way.
 */
export function useDisk(): Disk {
    const report = useStore((state) => state.report);
    const [usage, setUsage] = useState<Usage | null>(null);
    const [measuring, setMeasuring] = useState(false);
    const [measuredAt, setMeasuredAt] = useState<number | null>(null);
    const busy = useRef(false);
    const measure = useCallback(() => {
        if (busy.current) {
            return;
        }
        busy.current = true;
        setMeasuring(true);
        api.usage()
            .then((measured) => {
                setUsage(measured);
                setMeasuredAt(Date.now());
            })
            .catch(report)
            .finally(() => {
                busy.current = false;
                setMeasuring(false);
            });
    }, [report]);
    return { usage, measuring, measuredAt, measure };
}

/**
 * What Swarmed takes up on disk, measured as this shows: everything added up and drawn as one
 * bar of the worktrees, what removals left and Swarmed's own, each listed under it; then what
 * Swarmed and its agents use right now. While it is measured again the figures stay, in full,
 * and the button says so.
 */
export function DiskSettings({ disk }: { disk: Disk }) {
    const words = useWords();
    const now = useNow(disk.measuredAt !== null, CLOCK_MS);
    const { measure } = disk;
    useEffect(measure, [measure]);
    return (
        <section className="usage-part" aria-label="On disk">
            <PartHead title="On disk">
                {disk.measuredAt !== null && !disk.measuring && (
                    <span className="settings-hint">{measuredSaid(disk.measuredAt, now)}</span>
                )}
                <MeasureButton measuring={disk.measuring} onMeasure={disk.measure} />
            </PartHead>
            {disk.usage ? (
                <>
                    <DiskFigures usage={disk.usage} />
                    <RunningNow usage={disk.usage} />
                </>
            ) : (
                <p className="settings-hint">Measuring the {words.terms.worktrees}…</p>
            )}
        </section>
    );
}

/**
 * Measure again, or while it measures a dot that moves and "Measuring…": the figures beside it
 * stay as they are, in full, until the new ones come.
 */
function MeasureButton({ measuring, onMeasure }: { measuring: boolean; onMeasure(): void }) {
    return (
        <button
            type="button"
            className="button measure-button"
            disabled={measuring}
            onClick={onMeasure}
        >
            {measuring ? (
                <i className="measuring-dot" aria-hidden="true" />
            ) : (
                <svg className="button-icon" viewBox="0 0 16 16" aria-hidden="true">
                    <ReloadIcon />
                </svg>
            )}
            {measuring ? "Measuring…" : "Measure again"}
        </button>
    );
}

/** Everything on disk added up, the bar of its parts, and each part with what it holds. */
function DiskFigures({ usage }: { usage: Usage }) {
    const words = useWords();
    const { tasks, worktrees } = words.terms;
    const parts = diskParts(usage);
    const named = [
        [capitalized(worktrees), worktreeBytes(usage.worktrees)],
        [`removed ${tasks}`, usage.removed_bytes],
        ["Swarmed's own", ownBytes(usage)],
    ] as const;
    return (
        <div className="usage-card disk-card">
            <p className="disk-total">
                <span className="disk-total-figure">{formatBytes(totalBytes(usage))}</span>
                <span className="settings-hint">
                    on disk in all. {capitalized(worktrees)} are your {tasks}' checkouts, with
                    whatever was built in them.
                </span>
            </p>
            <div
                className="disk-bar"
                role="img"
                aria-label={named
                    .map(([name, bytes]) => `${name} ${formatBytes(bytes)}`)
                    .join(", ")}
            >
                {(["worktrees", "removed", "own"] as const)
                    .filter((part) => parts[part] > 0)
                    .map((part) => (
                        <i
                            key={part}
                            className="disk-swatch"
                            data-part={part}
                            style={{ flexGrow: parts[part] }}
                        />
                    ))}
            </div>
            <div className="disk-parts">
                {usage.worktrees.length > 0 && (
                    <UsageFold
                        swatch="worktrees"
                        name={capitalized(worktrees)}
                        detail={worktreeCount(usage.worktrees, words.terms)}
                        figure={formatBytes(worktreeBytes(usage.worktrees))}
                    >
                        <WorktreeFigures worktrees={usage.worktrees} />
                    </UsageFold>
                )}
                {usage.removed_bytes > 0 && (
                    <div className="disk-row">
                        <i className="disk-swatch" data-part="removed" aria-hidden="true" />
                        <span className="usage-fold-name">Removed {tasks}</span>
                        <span className="usage-fold-detail">
                            {worktrees} not deleted yet, or that could not be
                        </span>
                        <span className="usage-fold-figure">
                            {formatBytes(usage.removed_bytes)}
                        </span>
                    </div>
                )}
                <UsageFold
                    swatch="own"
                    name="Swarmed's own"
                    detail={ownDetail(usage)}
                    figure={formatBytes(ownBytes(usage))}
                >
                    <KeptFigures usage={usage} />
                </UsageFold>
            </div>
        </div>
    );
}

/** What Swarmed's own holds, in a few words: devices and repolore only where they take room. */
function ownDetail(usage: Usage): string {
    const parts = ["conversations", "checkpoints", "browsers", "images", "notes"];
    const devices = usage.devices_bytes > 0 ? ["devices"] : [];
    const repolore = usage.repolore_bytes > 0 ? ["repolore"] : [];
    return [...parts, ...devices, ...repolore].join(", ");
}

/**
 * The largest worktrees of tasks at work one by one, each by its repository and task, beside a
 * bar of its size; then the rest summed up; then those of tasks put away, all summed up apart.
 */
function WorktreeFigures({ worktrees }: { worktrees: Usage["worktrees"] }) {
    const words = useWords();
    const { listed, rest, putAway } = worktreeGroups(worktrees, LISTED);
    const most = Math.max(0, ...worktrees.map((worktree) => worktree.bytes ?? 0));
    return (
        <ul className="bar-list">
            {listed.map((worktree) => (
                <li
                    key={worktree.path}
                    className="bar-row"
                    data-unmeasured={worktree.bytes === null}
                >
                    <span className="bar-name">
                        {placeName(worktree.project, words)} / {worktree.task}
                    </span>
                    {worktree.bytes === null ? (
                        <span />
                    ) : (
                        <span className="share-bar" aria-hidden="true">
                            <span
                                className="share-bar-fill"
                                data-tone="lilac"
                                style={{
                                    width: `${most > 0 ? (worktree.bytes / most) * 100 : 0}%`,
                                }}
                            />
                        </span>
                    )}
                    <span className="bar-figure">
                        {worktree.bytes === null ? "not measured" : formatBytes(worktree.bytes)}
                    </span>
                </li>
            ))}
            {rest.length > 0 && (
                <li className="bar-row">
                    <span className="bar-name">
                        {rest.length} more {words.terms.worktrees}
                    </span>
                    <span />
                    <span className="bar-figure">{formatBytes(worktreeBytes(rest))}</span>
                </li>
            )}
            {putAway.length > 0 && (
                <li className="bar-row">
                    <span className="bar-name">
                        Put-away {words.terms.tasks}
                        <span className="bar-kind">{putAwayDetail(putAway, words.terms)}</span>
                    </span>
                    <span />
                    <span className="bar-figure">{formatBytes(worktreeBytes(putAway))}</span>
                </li>
            )}
        </ul>
    );
}

/** What Swarmed keeps in its data directory, each with what it is. */
function KeptFigures({ usage }: { usage: Usage }) {
    const words = useWords();
    const figures: [name: string, detail: string, bytes: number][] = [
        ["Conversations", `${usage.events.toLocaleString()} events`, usage.database_bytes],
        ["Notes", "", usage.notes_bytes],
        ["Images", "pasted, and returned by tools", usage.images_bytes],
        ["Checkpoints", `what each ${words.turn.toLowerCase()} changed`, usage.checkpoints_bytes],
        ["Browsers", `each ${words.terms.task}'s own Chrome`, usage.browsers_bytes],
    ];
    // Only where a task has had one: most never run a simulator or an emulator.
    if (usage.devices_bytes > 0) {
        const detail = `each ${words.terms.task}'s own simulator and emulator`;
        figures.push(["Devices", detail, usage.devices_bytes]);
    }
    if (usage.repolore_bytes > 0) {
        figures.push(["repolore", "the built-in's settings and index", usage.repolore_bytes]);
    }
    return (
        <dl className="kept-figures">
            {figures.map(([name, detail, bytes]) => (
                <div key={name} className="kept-figure">
                    <dt>
                        {name}
                        {detail && <span className="usage-fold-detail">{detail}</span>}
                    </dt>
                    <dd>{formatBytes(bytes)}</dd>
                </div>
            ))}
        </dl>
    );
}

/** What Swarmed and its agents use right now, drawn moving, then each session's agent. */
function RunningNow({ usage }: { usage: Usage }) {
    const words = useWords();
    return (
        <div className="usage-card running-card">
            <div className="running-row">
                <i className="running-dot" aria-hidden="true" />
                <span className="usage-fold-name">Running now</span>
                <span className="usage-fold-detail">
                    Swarmed and what it started, {usage.running.processes} processes
                </span>
                <span className="usage-fold-figure">
                    {formatBytes(usage.running.memory_bytes)} ·{" "}
                    {formatCpu(usage.running.cpu_percent)} of a core
                </span>
            </div>
            {usage.sessions.map((session) => (
                <div key={session.session_id} className="running-row running-session">
                    <span className="usage-fold-name">
                        {session.title || words.untitled}
                        <span className="bar-kind">{words.session}</span>
                    </span>
                    <span className="usage-fold-figure">
                        {formatBytes(session.memory_bytes)} · {formatCpu(session.cpu_percent)}
                    </span>
                </div>
            ))}
        </div>
    );
}
