import { useEffect, useState } from "react";
import { api } from "../api";
import type { Schedule } from "../api/types";
import { inListOrder, lastSaid, missedSaid, nextSaid, pausable, ruleSaid } from "../schedules";
import { useStore } from "../store";
import { useNow } from "../useNow";
import { Dialog } from "./Dialog";

/** What Run now says of when the run goes, as the core runs it. */
const RUN_NOW_SAID = "Goes within seconds while Swarmed runs.";

/** How often the list reads the clock again, for its "today" and "tomorrow". */
const CLOCK_MS = 60_000;

/**
 * The schedules, opened from the button beside New task: the one place they are listed. Each
 * says its prompt, where it goes, when, when next, how its last run went and what it missed or
 * why it is paused, with Pause or Resume, Run now, Edit and Remove. Add schedule opens the
 * editor (`ScheduleDialog`), over this list.
 */
export function SchedulesDialog() {
    const open = useStore((state) => state.schedulesOpen);
    return open ? <ScheduleList /> : null;
}

function ScheduleList() {
    const schedules = useStore((state) => state.schedules);
    const readSchedules = useStore((state) => state.readSchedules);
    const showSchedules = useStore((state) => state.showSchedules);
    const askToSchedule = useStore((state) => state.askToSchedule);
    const [problem, setProblem] = useState<string | null>(null);
    // The schedule Run now was last pressed for, which says when it goes.
    const [ranNow, setRanNow] = useState<number | null>(null);
    const now = new Date(useNow(true, CLOCK_MS));

    // Read as it opens; every change after, here or elsewhere, is heard and read again.
    useEffect(() => {
        readSchedules(api).catch((error: unknown) => setProblem(String(error)));
    }, [readSchedules]);

    const took = (answer: Promise<Schedule[]>) =>
        readSchedules(api, answer).then(
            () => setProblem(null),
            (error: unknown) => setProblem(String(error)),
        );
    const runNow = (id: number) =>
        api.scheduleRunNow(id).then(
            () => {
                setProblem(null);
                setRanNow(id);
            },
            (error: unknown) => setProblem(String(error)),
        );
    const listed = inListOrder(schedules ?? []);
    return (
        <Dialog
            title="Schedules"
            size="medium"
            closeOnBackdrop
            onClose={() => showSchedules(false)}
            problem={problem}
            actions={
                <button
                    type="button"
                    className="button button-primary"
                    data-dialog-start={listed.length === 0 ? "" : undefined}
                    onClick={() => askToSchedule({ editing: null, fromBox: null })}
                >
                    Add schedule
                </button>
            }
        >
            {schedules !== null && listed.length === 0 && (
                <p className="schedules-empty">
                    A schedule sends a prompt at a time, or again and again, into a session or a new
                    one.
                </p>
            )}
            {listed.length > 0 && (
                <>
                    <p className="schedules-hint">
                        Schedules run while Swarmed runs. A run missed while it did not, or while
                        the previous run was still busy, is counted here and not sent.
                    </p>
                    <ul className="schedule-list">
                        {listed.map((schedule) => (
                            <ScheduleRow
                                key={schedule.id}
                                schedule={schedule}
                                now={now}
                                ranNow={ranNow === schedule.id}
                                onPause={() =>
                                    void took(
                                        api.schedulePause(schedule.id, schedule.paused === null),
                                    )
                                }
                                onRunNow={() => void runNow(schedule.id)}
                                onEdit={() => askToSchedule({ editing: schedule, fromBox: null })}
                                onRemove={() => void took(api.scheduleRemove(schedule.id))}
                            />
                        ))}
                    </ul>
                </>
            )}
        </Dialog>
    );
}

interface RowProps {
    schedule: Schedule;
    now: Date;
    /** Whether Run now was pressed for it last, which says when the run goes. */
    ranNow: boolean;
    onPause(): void;
    onRunNow(): void;
    onEdit(): void;
    onRemove(): void;
}

/** One schedule: what it sends, where, when, how it went, and what can be done with it. */
function ScheduleRow({ schedule, now, ranNow, onPause, onRunNow, onEdit, onRemove }: RowProps) {
    const { id, prompt, paused } = schedule;
    const went = [lastSaid(schedule, now), missedSaid(schedule.missed)].filter(Boolean);
    return (
        <li className="schedule-row" data-paused={paused === null ? undefined : ""}>
            <div className="schedule-said">
                <p className="schedule-prompt" title={prompt}>
                    {prompt}
                </p>
                <p className="schedule-where">{schedule.where}</p>
                <p className="schedule-when">
                    {ruleSaid(schedule.rule, now)} · {nextSaid(schedule, now)}
                </p>
                {paused !== null && <p className="schedule-paused">{paused}</p>}
                {went.length > 0 && <p className="schedule-went">{went.join(" · ")}</p>}
                {ranNow && (
                    <p className="schedule-went" aria-live="polite">
                        {RUN_NOW_SAID}
                    </p>
                )}
            </div>
            <span className="action-row-buttons schedule-buttons">
                {pausable(schedule) && (
                    <button
                        type="button"
                        className="button"
                        aria-label={`${paused === null ? "Pause" : "Resume"} schedule ${id}`}
                        onClick={onPause}
                    >
                        {paused === null ? "Pause" : "Resume"}
                    </button>
                )}
                <button
                    type="button"
                    className="button"
                    aria-label={`Run schedule ${id} now`}
                    title={RUN_NOW_SAID}
                    onClick={onRunNow}
                >
                    Run now
                </button>
                <button
                    type="button"
                    className="button"
                    aria-label={`Edit schedule ${id}`}
                    onClick={onEdit}
                >
                    Edit
                </button>
                <button
                    type="button"
                    className="button"
                    aria-label={`Remove schedule ${id}`}
                    onClick={onRemove}
                >
                    Remove
                </button>
            </span>
        </li>
    );
}
