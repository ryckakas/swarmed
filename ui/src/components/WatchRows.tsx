import { api } from "../api";
import type { Watch, WatchRun } from "../api/types";
import { useStore } from "../store";
import { itemSaid, lookingForSaid, lookSaid, runSaid } from "../watches";

interface RowProps {
    watch: Watch;
    now: Date;
    onPause(): void;
    onEdit(): void;
    onRemove(): void;
}

/**
 * One watch in the list of schedules and watches: its prompt, what it looks for and where, its
 * limit, its last look and why it is paused, what it started, and what can be done with it.
 * What GitHub said of an item is drawn as plain text, never as Markdown.
 */
export function WatchRow({ watch, now, onPause, onEdit, onRemove }: RowProps) {
    const { id, prompt, paused } = watch;
    return (
        <li className="schedule-row" data-paused={paused === null ? undefined : ""}>
            <div className="schedule-said">
                <p className="schedule-prompt" title={prompt}>
                    {prompt}
                </p>
                <p className="schedule-where">
                    {lookingForSaid(watch.looks_for)} in {watch.project}
                </p>
                <p className="schedule-where">
                    {watch.where} · at most {watch.per_hour} an hour
                </p>
                {paused !== null && <p className="schedule-paused">{paused}</p>}
                <p className="schedule-went">{lookSaid(watch, now)}</p>
                {watch.started.length > 0 && <Started watch={watch} now={now} />}
            </div>
            <span className="action-row-buttons schedule-buttons">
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

/** What a watch started, the latest first, each with a way to its session while it is there. */
function Started({ watch, now }: { watch: Watch; now: Date }) {
    return (
        <ul className="watch-started" aria-label={`What watch ${watch.id} started`}>
            {watch.started.map((run) => (
                <li key={`${run.at}-${run.kind}-${run.number}`} className="watch-started-run">
                    <span className="watch-run">{runSaid(run, now)}</span>
                    {run.session_id !== null && <OpenRun run={run} />}
                </li>
            ))}
        </ul>
    );
}

/** Opens the session a run went to or started, closing the list over it. */
function OpenRun({ run }: { run: WatchRun }) {
    const sessionId = run.session_id;
    if (sessionId === null) {
        return null;
    }
    const open = () => {
        const { open: openSession, showSchedules, report } = useStore.getState();
        showSchedules(false);
        void openSession(api, sessionId).catch(report);
    };
    return (
        <button
            type="button"
            className="link-button watch-open"
            aria-label={`Open the session started for ${itemSaid(run.kind, run.number)}`}
            onClick={open}
        >
            Open
        </button>
    );
}
