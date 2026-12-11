import { useEffect, useState } from "react";
import { api } from "../api";
import type { Schedule, Watch } from "../api/types";
import { inListOrder, lastSaid, missedSaid, pausable, runTone, timesSaid } from "../schedules";
import { useStore } from "../store";
import { useNow } from "../useNow";
import { Dialog } from "./Dialog";
import { ClockIcon, PlusIcon } from "./IconButton";
import { type Removal, RemoveAutomationDialog } from "./RemoveAutomationDialog";
import { OpenSession, PausedNotice, WatchRow } from "./WatchRows";

/** What Run now says of when the run goes, as the core runs it. */
const RUN_NOW_SAID = "Goes within seconds while Swarmed runs.";

/** How often the list reads the clock again, for its "today" and "tomorrow". */
const CLOCK_MS = 60_000;

/**
 * The schedules and the watches, opened from the button beside New task: the one place they are
 * listed, in two sections, each with how many it holds and its own Add. A schedule says its
 * prompt, where it goes, when and when next, why it is paused, how its last run went (with a
 * way to the session it went to) and what it missed, as plain lines, with Pause or Resume, Run
 * now (a paused one too: the core runs it while paused), Edit and Remove. A watch says its
 * prompt, what it looks for and where it goes with its limit, why it is paused, its last look
 * and what it started, with Pause or Resume, Edit and Remove (`WatchRows`). Add opens the editor (`ScheduleDialog`,
 * `WatchDialog`) and Remove asks for confirmation over this list.
 *
 * Why a schedule or a watch is paused, and how a run went, come from the core as words and as
 * kinds (#641): the window reads the kinds. A pause is worded in the user's style where its kind
 * says it all, and one because its session was closed offers to reopen that session and resume
 * (`PausedNotice`); a run is marked in the colour of how it went, its words as the core says
 * them, since they hold how late it went or what stopped it.
 */
export function SchedulesDialog() {
    const open = useStore((state) => state.schedulesOpen);
    return open ? <SchedulesAndWatches /> : null;
}

function SchedulesAndWatches() {
    const showSchedules = useStore((state) => state.showSchedules);
    const [problem, setProblem] = useState<string | null>(null);
    const [removing, setRemoving] = useState<Removal | null>(null);
    const askToRemove = (kind: Removal["kind"], { id, prompt, where }: Schedule | Watch) => {
        setProblem(null);
        setRemoving({ kind, id, prompt, where });
    };
    return (
        <>
            <Dialog
                title="Schedules and watches"
                icon={<ClockIcon />}
                size="medium"
                closeOnBackdrop
                onClose={() => showSchedules(false)}
                problem={problem}
            >
                <ScheduleList onProblem={setProblem} onRemove={askToRemove} />
                <WatchList onProblem={setProblem} onRemove={askToRemove} />
            </Dialog>
            {removing && (
                <RemoveAutomationDialog target={removing} onClose={() => setRemoving(null)} />
            )}
        </>
    );
}

interface SectionProps {
    onProblem(problem: string | null): void;
    onRemove(kind: Removal["kind"], item: Schedule | Watch): void;
}

function ScheduleList({ onProblem, onRemove }: SectionProps) {
    const schedules = useStore((state) => state.schedules);
    const readSchedules = useStore((state) => state.readSchedules);
    const askToSchedule = useStore((state) => state.askToSchedule);
    // The schedule Run now was last pressed for, which says when it goes.
    const [ranNow, setRanNow] = useState<number | null>(null);
    const now = new Date(useNow(true, CLOCK_MS));

    // Read as it opens; every change after, here or elsewhere, is heard and read again.
    useEffect(() => {
        readSchedules(api).catch((error: unknown) => onProblem(String(error)));
    }, [readSchedules, onProblem]);

    const took = (answer: Promise<Schedule[]>) =>
        readSchedules(api, answer).then(
            () => onProblem(null),
            (error: unknown) => onProblem(String(error)),
        );
    const runNow = (id: number) =>
        api.scheduleRunNow(id).then(
            () => {
                onProblem(null);
                setRanNow(id);
            },
            (error: unknown) => onProblem(String(error)),
        );
    const listed = inListOrder(schedules ?? []);
    const reopen = (schedule: Schedule, session: number) =>
        void took(reopened(session, () => api.schedulePause(schedule.id, false)));
    return (
        <section className="schedules-section" aria-label="Schedules">
            <SectionHead
                title="Schedules"
                count={schedules === null ? null : listed.length}
                add="Add schedule"
                start
                onAdd={() => askToSchedule({ editing: null, fromBox: null, fromNewTask: null })}
            />
            {schedules !== null && listed.length === 0 && (
                <p className="schedules-empty">
                    A schedule sends a prompt at a time, or again and again, into a session or a new
                    one.
                </p>
            )}
            {listed.length > 0 && (
                <>
                    <p className="schedules-hint">
                        Schedules run while Swarmed runs. A run missed while it was closed, or while
                        the last run was still busy, is counted here and not sent.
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
                                onReopen={(session) => reopen(schedule, session)}
                                onEdit={() =>
                                    askToSchedule({
                                        editing: schedule,
                                        fromBox: null,
                                        fromNewTask: null,
                                    })
                                }
                                onRemove={() => onRemove("schedule", schedule)}
                            />
                        ))}
                    </ul>
                </>
            )}
        </section>
    );
}

function WatchList({ onProblem, onRemove }: SectionProps) {
    const watches = useStore((state) => state.watches);
    const readWatches = useStore((state) => state.readWatches);
    const askToWatch = useStore((state) => state.askToWatch);
    const now = new Date(useNow(true, CLOCK_MS));

    // Read as it opens; every change and look after, here or elsewhere, is heard and read again.
    useEffect(() => {
        readWatches(api).catch((error: unknown) => onProblem(String(error)));
    }, [readWatches, onProblem]);

    const took = (answer: Promise<Watch[]>) =>
        readWatches(api, answer).then(
            () => onProblem(null),
            (error: unknown) => onProblem(String(error)),
        );
    const listed = watches ?? [];
    const reopen = (watch: Watch, session: number) =>
        void took(reopened(session, () => api.watchPause(watch.id, false)));
    return (
        <section className="schedules-section" aria-label="Watches">
            <SectionHead
                title="Watches"
                count={watches === null ? null : listed.length}
                add="Add watch"
                onAdd={() => askToWatch({ editing: null })}
            />
            {watches !== null && listed.length === 0 && (
                <p className="schedules-empty">
                    A watch starts a prompt when something happens on GitHub: a failed run, a new
                    issue or a new pull request.
                </p>
            )}
            {listed.length > 0 && (
                <>
                    <p className="schedules-hint">
                        Watches look every few minutes while Swarmed runs, with your own gh, and
                        start only what appears after they were made.
                    </p>
                    <ul className="schedule-list">
                        {listed.map((watch) => (
                            <WatchRow
                                key={watch.id}
                                watch={watch}
                                now={now}
                                onPause={() =>
                                    void took(api.watchPause(watch.id, watch.paused === null))
                                }
                                onReopen={(session) => reopen(watch, session)}
                                onEdit={() => askToWatch({ editing: watch })}
                                onRemove={() => onRemove("watch", watch)}
                            />
                        ))}
                    </ul>
                </>
            )}
        </section>
    );
}

/**
 * Reopens session `id`, closed, which paused a schedule or a watch, reads the tree again for it,
 * and then resumes what it paused (`resume`): what that answers. Either refused says why.
 */
async function reopened<T>(id: number, resume: () => Promise<T>): Promise<T> {
    await api.sessionReopen(id);
    void useStore.getState().refresh(api).catch(useStore.getState().report);
    return resume();
}

interface SectionHeadProps {
    title: string;
    /** How many there are; `null` until they are read. */
    count: number | null;
    /** What the Add button says. */
    add: string;
    /** Whether the keyboard starts on its Add as the dialog opens. */
    start?: boolean;
    onAdd(): void;
}

/** A section's heading, with how many it holds, and its Add at the end. */
function SectionHead({ title, count, add, start = false, onAdd }: SectionHeadProps) {
    return (
        <div className="schedules-head">
            <h3>
                {title}
                {count !== null && <span className="schedules-count">{count}</span>}
            </h3>
            <button
                type="button"
                className="button"
                data-dialog-start={start ? "" : undefined}
                onClick={onAdd}
            >
                <svg className="button-icon" viewBox="0 0 16 16" aria-hidden="true">
                    <PlusIcon />
                </svg>
                {add}
            </button>
        </div>
    );
}

interface RowProps {
    schedule: Schedule;
    now: Date;
    /** Whether Run now was pressed for it last, which says when the run goes. */
    ranNow: boolean;
    onPause(): void;
    onRunNow(): void;
    /** Reopens session `session`, whose closing paused it, and resumes it. */
    onReopen(session: number): void;
    onEdit(): void;
    onRemove(): void;
}

/**
 * One schedule: a dot for whether it runs, what it sends and where, when it runs and when next,
 * why it is paused, how its last run went and what it missed, and what can be done with it.
 */
function ScheduleRow({ schedule, now, ranNow, onReopen, ...actions }: RowProps) {
    const { prompt, paused } = schedule;
    return (
        <li className="schedule-row" data-paused={paused === null ? undefined : ""}>
            <span
                className="schedule-dot"
                data-paused={paused !== null}
                title={paused === null ? "Active" : "Paused"}
            />
            <div className="schedule-said">
                <p className="schedule-prompt" title={prompt}>
                    {prompt}
                </p>
                <p className="schedule-where">{schedule.where}</p>
                <p className="schedule-went">{timesSaid(schedule, now)}</p>
                <PausedNotice
                    paused={schedule}
                    label={`schedule ${schedule.id}`}
                    onReopen={onReopen}
                />
                <LastRun schedule={schedule} now={now} />
                {ranNow && (
                    <p className="schedule-went" aria-live="polite">
                        {RUN_NOW_SAID}
                    </p>
                )}
            </div>
            <ScheduleButtons schedule={schedule} {...actions} />
        </li>
    );
}

/**
 * How a schedule's last run went, marked in the colour of how it went, with a way to the
 * session it went to, and what it missed, on one line; nothing before its first run with none
 * missed. The words are the core's, which say how late it went or what stopped it.
 */
function LastRun({ schedule, now }: { schedule: Schedule; now: Date }) {
    const last = lastSaid(schedule, now);
    const missed = missedSaid(schedule.missed);
    const lastSession = schedule.last_session;
    if (last === null && missed === null) {
        return null;
    }
    const tone = last === null ? undefined : runTone(schedule.last_kind);
    return (
        <p className="schedule-went schedule-last" data-tone={tone}>
            {tone !== undefined && <span className="run-dot" aria-hidden="true" />}
            {last}
            {last !== null && lastSession !== null && (
                <>
                    {" "}
                    <OpenSession
                        sessionId={lastSession}
                        label={`Open the session schedule ${schedule.id} last went to`}
                    />
                </>
            )}
            {last !== null && missed !== null && " · "}
            {missed}
        </p>
    );
}

/** A triangle pointing on: run it now. */
function PlayIcon() {
    return <path d="M5 3.5v9l7-4.5z" />;
}

/**
 * Pause or Resume where there is a next run; Run now, which goes while paused too; Edit and
 * Remove.
 */
function ScheduleButtons({
    schedule,
    onPause,
    onRunNow,
    onEdit,
    onRemove,
}: Omit<RowProps, "now" | "ranNow" | "onReopen">) {
    const { id, paused } = schedule;
    return (
        <span className="schedule-buttons">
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
                <svg className="button-icon" viewBox="0 0 16 16" aria-hidden="true">
                    <PlayIcon />
                </svg>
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
    );
}
