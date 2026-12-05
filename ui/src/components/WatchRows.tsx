import { api } from "../api";
import type { Watch, WatchRun } from "../api/types";
import { labelTone } from "../issues";
import { useStore } from "../store";
import {
    itemSaid,
    labelLookedFor,
    lookingForSaid,
    lookSaid,
    promptParts,
    runSaid,
} from "../watches";
import { Pill } from "./Pill";

interface RowProps {
    watch: Watch;
    now: Date;
    onPause(): void;
    onEdit(): void;
    onRemove(): void;
}

/**
 * One watch in the list of schedules and watches: a dot for whether it looks, what it looks for
 * and where (a label as a pill coloured by what it means), its prompt on one line with its places
 * drawn apart, where it goes and its limit, why it is paused, its last look, what it started,
 * and what can be done with it. What GitHub said of an item is drawn as plain text, never as
 * Markdown.
 */
export function WatchRow({ watch, now, onPause, onEdit, onRemove }: RowProps) {
    const { id, paused } = watch;
    return (
        <li className="schedule-row" data-paused={paused === null ? undefined : ""}>
            <span
                className="schedule-dot"
                data-paused={paused !== null}
                title={paused === null ? "Watching" : "Paused"}
            />
            <div className="schedule-said">
                <p className="schedule-prompt">
                    <LookingFor watch={watch} /> in {watch.project}
                </p>
                <WatchPrompt prompt={watch.prompt} />
                <p className="schedule-where">
                    {watch.where} · at most {watch.per_hour} an hour
                </p>
                {paused !== null && <p className="schedule-notice">{paused}</p>}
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
            New issues labelled <Pill tone={labelTone(label)}>{label}</Pill>
        </>
    );
}

/** A watch's prompt on one line, all of it when pointed at, its places drawn apart. */
function WatchPrompt({ prompt }: { prompt: string }) {
    return (
        <p className="watch-prompt" title={prompt}>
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

/**
 * What a watch started, the latest first: each as a pill saying what and when, with a way to
 * its session while there is one.
 */
function Started({ watch, now }: { watch: Watch; now: Date }) {
    return (
        <ul className="watch-started" aria-label={`What watch ${watch.id} started`}>
            {watch.started.map((run) => (
                <li key={`${run.at}-${run.kind}-${run.number}`} className="watch-started-run">
                    <Pill>{runSaid(run, now)}</Pill>
                    <OpenRun run={run} />
                </li>
            ))}
        </ul>
    );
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
