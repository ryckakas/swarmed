import { api } from "../api";
import type { PausedKind, ScheduleTarget, Watch, WatchRun } from "../api/types";
import { labelTone } from "../issues";
import { runTone, sessionToReopen, whyPaused } from "../schedules";
import { useStore } from "../store";
import { useWords } from "../useWords";
import {
    ISSUES_LABELLED,
    itemSaid,
    labelLookedFor,
    lookingForSaid,
    lookSaid,
    promptParts,
    runSaid,
    startedParts,
} from "../watches";
import { Pill } from "./Pill";

interface RowProps {
    watch: Watch;
    now: Date;
    onPause(): void;
    /** Reopens session `session`, whose closing paused it, and resumes it. */
    onReopen(session: number): void;
    onEdit(): void;
    onRemove(): void;
}

/**
 * One watch in the list of schedules and watches, as a schedule is listed: a dot for whether it
 * looks, its prompt on one line with its places drawn apart, then what it looks for and where
 * (a label as a pill coloured by what it means) → where it goes and its limit, why it is paused,
 * its last look, what it started, and what can be done with it. What GitHub said of an item is
 * drawn as plain text, never as Markdown.
 */
export function WatchRow({ watch, now, onPause, onReopen, onEdit, onRemove }: RowProps) {
    const { id, paused } = watch;
    return (
        <li className="schedule-row" data-paused={paused === null ? undefined : ""}>
            <span
                className="schedule-dot"
                data-paused={paused !== null}
                title={paused === null ? "Watching" : "Paused"}
            />
            <div className="schedule-said">
                <WatchPrompt prompt={watch.prompt} />
                <p className="schedule-where">
                    <LookingFor watch={watch} /> in {watch.project} → {watch.where} · at most{" "}
                    {watch.per_hour} an hour
                </p>
                <PausedNotice paused={watch} label={`watch ${id}`} onReopen={onReopen} />
                <p className="schedule-went">{lookSaid(watch, now)}</p>
                {watch.started.length > 0 && <Started watch={watch} now={now} />}
            </div>
            <span className="schedule-buttons">
                <button
                    type="button"
                    className="button"
                    aria-label={`${paused === null ? "Pause" : "Resume"} watch ${id}`}
                    title={paused === null ? undefined : "Resuming takes stock first"}
                    onClick={onPause}
                >
                    {paused === null ? "Pause" : "Resume"}
                </button>
                <button
                    type="button"
                    className="button"
                    aria-label={`Edit watch ${id}`}
                    onClick={onEdit}
                >
                    Edit
                </button>
                <button
                    type="button"
                    className="button"
                    aria-label={`Remove watch ${id}`}
                    onClick={onRemove}
                >
                    Remove
                </button>
            </span>
        </li>
    );
}

/** What a watch looks for, the label it looks for as a pill. */
function LookingFor({ watch }: { watch: Watch }) {
    const label = labelLookedFor(watch.looks_for);
    if (label === null) {
        return <>{lookingForSaid(watch.looks_for)}</>;
    }
    return (
        <>
            {ISSUES_LABELLED} <Pill tone={labelTone(label)}>{label}</Pill>
        </>
    );
}

/** A watch's prompt on one line, all of it when pointed at, its places drawn apart. */
function WatchPrompt({ prompt }: { prompt: string }) {
    return (
        <p className="schedule-prompt" title={prompt}>
            {promptParts(prompt).map((part, at) =>
                part.place ? (
                    // biome-ignore lint/suspicious/noArrayIndexKey: the parts of one prompt, in order
                    <span key={at} className="watch-prompt-place">
                        {part.text}
                    </span>
                ) : (
                    part.text
                ),
            )}
        </p>
    );
}

/** What a schedule or a watch says of its pause: why, in words and as a kind, and where to. */
interface Paused {
    paused: string | null;
    paused_kind: PausedKind | null;
    target: ScheduleTarget;
}

/**
 * Why a schedule or a watch is paused, worded in the user's style where its kind says it all;
 * one paused because its session was closed offers to reopen that session and resume, which is
 * what makes it go again. Nothing while it runs. `label` names it for a screen reader.
 */
export function PausedNotice({
    paused,
    label,
    onReopen,
}: {
    paused: Paused;
    label: string;
    onReopen(session: number): void;
}) {
    const words = useWords();
    if (paused.paused === null) {
        return null;
    }
    const session = sessionToReopen(paused);
    return (
        <p className="schedule-notice">
            {whyPaused(paused.paused_kind, paused.paused, words)}
            {session !== null && (
                <>
                    {" "}
                    <button
                        type="button"
                        className="link-button"
                        aria-label={`${words.reopen} the session of ${label}, and resume it`}
                        onClick={() => onReopen(session)}
                    >
                        {words.reopen} and resume
                    </button>
                </>
            )}
        </p>
    );
}

/**
 * What a watch started, the latest first: each on a line of its own with what it saw by its
 * number and title, when and how it went, its mark in the colour of how it went, and a way to
 * its session while there is one. All of it is said when pointed at, where the line has too
 * little room.
 */
function Started({ watch, now }: { watch: Watch; now: Date }) {
    return (
        <ul className="watch-started" aria-label={`What watch ${watch.id} started`}>
            {watch.started.map((run) => {
                const { item, title, said } = startedParts(run, now);
                return (
                    <li
                        key={`${run.at}-${run.kind}-${run.number}`}
                        className="watch-started-run"
                        data-tone={runTone(run.went_kind)}
                        title={runSaid(run, now)}
                    >
                        <svg className="watch-started-icon" viewBox="0 0 16 16" aria-hidden="true">
                            <KindIcon kind={run.kind} />
                        </svg>
                        {item !== null && <span className="watch-started-item">{item}</span>}
                        <span className="watch-started-title">{title}</span>
                        <span className="watch-started-said">{said}</span>
                        <OpenRun run={run} />
                    </li>
                );
            })}
        </ul>
    );
}

/** What a watch saw, drawn: an issue, a pull request, or a run that failed. */
function KindIcon({ kind }: { kind: WatchRun["kind"] }) {
    switch (kind) {
        case "pull":
            return (
                <>
                    <circle cx="4.5" cy="3.5" r="1.5" />
                    <circle cx="4.5" cy="12.5" r="1.5" />
                    <circle cx="11.5" cy="12.5" r="1.5" />
                    <path d="M4.5 5v6M11.5 11V6.5A2 2 0 0 0 9.5 4.5H8" />
                </>
            );
        case "run":
            return (
                <>
                    <circle cx="8" cy="8" r="6" />
                    <path d="M6 6l4 4M10 6l-4 4" />
                </>
            );
        default:
            return (
                <>
                    <circle cx="8" cy="8" r="6" />
                    <circle cx="8" cy="8" r="1.2" />
                </>
            );
    }
}

/** Opens the session a run went to or started, if it has one. */
function OpenRun({ run }: { run: WatchRun }) {
    if (run.session_id === null) {
        return null;
    }
    return (
        <OpenSession
            sessionId={run.session_id}
            label={`Open the session started for ${itemSaid(run.kind, run.number)}`}
        />
    );
}

/** Opens a session, closing the list over it. */
export function OpenSession({ sessionId, label }: { sessionId: number; label: string }) {
    const open = () => {
        const { open: openSession, showSchedules, report } = useStore.getState();
        showSchedules(false);
        void openSession(api, sessionId).catch(report);
    };
    return (
        <button type="button" className="link-button watch-open" aria-label={label} onClick={open}>
            Open
        </button>
    );
}
