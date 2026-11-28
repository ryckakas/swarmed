import { LONGEST_WAIT_MS } from "../rateLimit";
import { WEEKDAYS } from "../schedules";
import type { Api } from "./client";
import type {
    AgentEvent,
    NewSchedule,
    Project,
    QueuedMessage,
    Schedule,
    Scheduled,
    ScheduleRule,
    ScheduleTarget,
    SessionSetup,
} from "./types";

// The sample's schedules, kept and fired as the core does it (`schedules.rs`): each has a timer
// to its next time; when it comes, its prompt goes through the session's queue (at once to an
// idle session, behind a busy one), into a new session of a task, or into a new task, marked
// `scheduled`. A run due while the previous one is still busy is skipped and counted as missed.
// Every change, and every run, is told on session 0 as `config_changed` of kind `schedule`, and
// a schedule that cannot send is paused and told as `schedule_paused`. What the core refuses is
// refused here too, with its words.

/** What the schedules need of the sample agent. */
export interface ScheduleHost {
    projects(): Project[];
    /** Whether session `id` is open in a task, closed, or not there at all. */
    sessionState(id: number): "open" | "closed" | "gone";
    /** Whether session `id`'s agent is in a turn, or waits on the user in one. */
    isBusy(id: number): boolean;
    /** What session `id` was told, and what waits in its queue. */
    history(id: number): AgentEvent[];
    queue(id: number): QueuedMessage[];
    /** Sends `text` through session `id`'s queue, marked; whether it went at once. */
    deliver(id: number, text: string, scheduled: Scheduled): boolean;
    /** Starts a new session of task `taskId` as `start` says, sent `text`, marked; its id. */
    startSession(taskId: number, start: SessionSetup, text: string, scheduled: Scheduled): number;
    /** Starts a new task of repository `projectId`, its first session sent `text`; its id. */
    startTask(
        projectId: number,
        start: SessionSetup,
        text: string,
        scheduled: Scheduled,
    ): Promise<number>;
    /** Tells every window something that belongs to no session. */
    announce(event: AgentEvent): void;
}

const HOUR = 3600;
const DAY = 24 * HOUR;

/** How long after Run now the run goes: within seconds, as the core's clock looks. */
const RUN_NOW_MS = 1500;

/** How long after the window opens the sample's one-off is due. */
export const SAMPLE_ONE_OFF_SECONDS = 60;

const seconds = (ms: number) => Math.floor(ms / 1000);

/** `HH:MM` on the local day of `day`, in seconds since 1970. */
function atTimeOn(day: Date, time: string): number {
    const [hours = 0, minutes = 0] = time.split(":").map(Number);
    const at = new Date(day.getTime());
    at.setHours(hours, minutes, 0, 0);
    return seconds(at.getTime());
}

/** The first `HH:MM` after `after`, in seconds since 1970, on a day `fits` takes. */
function nextOnDays(after: number, time: string, fits: (day: Date) => boolean): number | null {
    const day = new Date(after * 1000);
    for (let days = 0; days <= 7; days += 1) {
        const at = atTimeOn(day, time);
        if (at > after && fits(day)) {
            return at;
        }
        day.setDate(day.getDate() + 1);
    }
    return null;
}

/** The weekday of a local day, as a schedule names it. */
const weekdayOf = (day: Date) => WEEKDAYS[(day.getDay() + 6) % 7];

/**
 * When a rule runs next after `after`, in seconds since 1970, as the core works it out in local
 * time; `null` for a one-off whose time is not after it.
 */
export function nextAfter(rule: ScheduleRule, after: number): number | null {
    switch (rule.kind) {
        case "once":
            return rule.at > after ? rule.at : null;
        case "every": {
            const step = rule.hours * HOUR;
            const runs = rule.from > after ? 0 : Math.floor((after - rule.from) / step) + 1;
            return rule.from + runs * step;
        }
        case "daily":
            return nextOnDays(after, rule.time, () => true);
        case "weekdays":
            return nextOnDays(after, rule.time, (day) => {
                const weekday = weekdayOf(day);
                return weekday !== undefined && rule.days.includes(weekday);
            });
    }
}

/** What the core refuses of a schedule, in its words; `null` if nothing. */
export function refusal(schedule: NewSchedule, host: ScheduleHost, now: number): string | null {
    const { prompt, rule, target } = schedule;
    if (prompt.trim() === "") {
        return "the prompt is empty: write what to send";
    }
    if (rule.kind === "once" && rule.at <= now) {
        return "that time has passed: choose a time still to come";
    }
    if (
        rule.kind === "every" &&
        !(Number.isInteger(rule.hours) && rule.hours >= 1 && rule.hours <= 168)
    ) {
        return "every 1 to 168 hours, in whole hours";
    }
    if (rule.kind === "weekdays" && rule.days.length === 0) {
        return "choose at least one weekday";
    }
    if (target.kind === "new_task" && rule.kind !== "once") {
        return "a new task each run is only for a schedule that runs once";
    }
    return targetRefusal(target, host);
}

/** What the core refuses of where a schedule goes; `null` if nothing. */
function targetRefusal(target: ScheduleTarget, host: ScheduleHost): string | null {
    if (target.kind === "session") {
        const state = host.sessionState(target.session_id);
        if (state === "open") {
            return null;
        }
        return `session ${target.session_id} ${state === "closed" ? "is closed" : "not found"}`;
    }
    const projects = host.projects();
    if (target.kind === "new_session") {
        const found = projects.some((project) =>
            project.tasks.some((task) => task.id === target.task_id && !task.archived),
        );
        return found ? null : `task ${target.task_id} not found`;
    }
    const found = projects.some((project) => project.id === target.project_id && !project.chats);
    return found ? null : `repository ${target.project_id} not found`;
}

/** Where a schedule goes, in words, as the core names it. */
export function whereOf(target: ScheduleTarget, projects: Project[]): string {
    const tasks = projects.flatMap((project) => project.tasks.map((task) => ({ project, task })));
    if (target.kind === "session") {
        const home = tasks.find(({ task }) =>
            task.sessions.some((one) => one.id === target.session_id),
        );
        const session = home?.task.sessions.find((one) => one.id === target.session_id);
        return home && session
            ? `${session.title || "New session"} (${home.project.name} / ${home.task.name})`
            : `Session ${target.session_id}`;
    }
    if (target.kind === "new_session") {
        const home = tasks.find(({ task }) => task.id === target.task_id);
        return home
            ? `A new session in ${home.project.name} / ${home.task.name}`
            : `A new session in task ${target.task_id}`;
    }
    const project = projects.find((one) => one.id === target.project_id);
    return `A new task in ${project?.name ?? `repository ${target.project_id}`}`;
}

const CLAUDE_AUTO: SessionSetup = { agent: null, model: null, supervision: "auto", effort: null };

/** The previous working day before `now`, at `HH:MM`, in seconds since 1970. */
function lastWorkday(now: Date, time: string): number {
    const day = new Date(now.getTime());
    do {
        day.setDate(day.getDate() - 1);
    } while (day.getDay() === 0 || day.getDay() === 6);
    return atTimeOn(day, time);
}

/**
 * What the sample holds as the window opens: a one-off into "Why does the CSV export drop the
 * VAT column?", due a minute after load; a weekdays one at 09:00 into a new session of
 * `rule-engine` that missed two runs; and one paused, its session closed.
 */
export function sampleSchedules(projects: Project[], now: Date): Schedule[] {
    const loaded = seconds(now.getTime());
    const base = { last_at: null, last: null, last_session: null, missed: 0, paused: null };
    const oneOff: NewSchedule = {
        prompt: "Check whether the CSV export keeps the VAT column now, and say what changed.",
        rule: { kind: "once", at: loaded + SAMPLE_ONE_OFF_SECONDS },
        target: { kind: "session", session_id: 3 },
    };
    const weekdays: NewSchedule = {
        prompt: "Run the flaky tests three times and tell me which ones failed.",
        rule: { kind: "weekdays", days: ["mon", "tue", "wed", "thu", "fri"], time: "09:00" },
        target: { kind: "new_session", task_id: 7, start: CLAUDE_AUTO },
    };
    const closed: NewSchedule = {
        prompt: "Write the release notes for what merged this week.",
        rule: { kind: "daily", time: "18:00" },
        target: { kind: "session", session_id: 14 },
    };
    return [
        {
            ...base,
            ...oneOff,
            id: 1,
            where: whereOf(oneOff.target, projects),
            next_at: nextAfter(oneOff.rule, loaded),
            created_at: loaded - DAY,
        },
        {
            ...base,
            ...weekdays,
            id: 2,
            where: whereOf(weekdays.target, projects),
            next_at: nextAfter(weekdays.rule, loaded),
            last_at: lastWorkday(now, "09:00"),
            last: "Started session 11",
            last_session: 11,
            missed: 2,
            created_at: loaded - 30 * DAY,
        },
        {
            ...base,
            ...closed,
            id: 3,
            where: "Draft the release notes (storefront / dark-mode)",
            next_at: null,
            paused: "Its session is closed",
            last_at: lastWorkday(now, "18:00"),
            last: "Failed: session 14 is closed",
            created_at: loaded - 14 * DAY,
        },
    ];
}

/** The schedules, and the timers that run each at its next time. */
export class MockSchedules {
    private schedules: Schedule[];
    private readonly timers = new Map<number, ReturnType<typeof setTimeout>>();
    private nextId = 100;
    private readonly host: ScheduleHost;

    constructor(host: ScheduleHost) {
        this.host = host;
        this.schedules = sampleSchedules(host.projects(), new Date());
        for (const schedule of this.schedules) {
            this.arm(schedule);
        }
    }

    list(): Schedule[] {
        return structuredClone(this.schedules);
    }

    add(made: NewSchedule): Schedule[] {
        this.refuse(made);
        const now = seconds(Date.now());
        const schedule: Schedule = {
            ...made,
            id: this.nextId++,
            where: whereOf(made.target, this.host.projects()),
            next_at: nextAfter(made.rule, now),
            paused: null,
            last_at: null,
            last: null,
            last_session: null,
            missed: 0,
            created_at: now,
        };
        this.schedules.push(schedule);
        this.arm(schedule);
        return this.changed();
    }

    edit(id: number, made: NewSchedule): Schedule[] {
        const schedule = this.found(id);
        this.refuse(made);
        Object.assign(schedule, made, {
            where: whereOf(made.target, this.host.projects()),
            next_at: schedule.paused === null ? nextAfter(made.rule, seconds(Date.now())) : null,
        });
        this.arm(schedule);
        return this.changed();
    }

    pause(id: number, paused: boolean): Schedule[] {
        const schedule = this.found(id);
        if (paused) {
            schedule.paused = "Paused by you";
            schedule.next_at = null;
        } else {
            const why = targetRefusal(schedule.target, this.host);
            if (why !== null) {
                throw new Error(`${why}: point the schedule somewhere else to resume it`);
            }
            const next = nextAfter(schedule.rule, seconds(Date.now()));
            if (next === null) {
                throw new Error("its time has passed: edit it to a time still to come");
            }
            schedule.paused = null;
            schedule.next_at = next;
        }
        this.arm(schedule);
        return this.changed();
    }

    remove(id: number): Schedule[] {
        this.found(id);
        clearTimeout(this.timers.get(id));
        this.timers.delete(id);
        this.schedules = this.schedules.filter((one) => one.id !== id);
        return this.changed();
    }

    /** Runs a schedule within seconds, as if due, without moving its next time. */
    runNow(id: number) {
        this.found(id);
        setTimeout(() => {
            const schedule = this.schedules.find((one) => one.id === id);
            if (schedule) {
                void this.run(schedule, seconds(Date.now())).then(() => this.changed());
            }
        }, RUN_NOW_MS);
    }

    private found(id: number): Schedule {
        const schedule = this.schedules.find((one) => one.id === id);
        if (!schedule) {
            throw new Error(`schedule ${id} not found`);
        }
        return schedule;
    }

    private refuse(made: NewSchedule) {
        const why = refusal(made, this.host, seconds(Date.now()));
        if (why !== null) {
            throw new Error(why);
        }
    }

    /** Tells every window the schedules changed; the list, for whoever changed them. */
    private changed(): Schedule[] {
        this.host.announce({ type: "config_changed", kind: "schedule" });
        return this.list();
    }

    /** Sets the schedule's timer to its next time, or none while it has none. */
    private arm(schedule: Schedule) {
        clearTimeout(this.timers.get(schedule.id));
        this.timers.delete(schedule.id);
        const next = schedule.next_at;
        if (next === null) {
            return;
        }
        const wait = Math.min(Math.max(next * 1000 - Date.now(), 0), LONGEST_WAIT_MS);
        this.timers.set(
            schedule.id,
            setTimeout(() => void this.due(schedule.id), wait),
        );
    }

    /** A timer ran out: the schedule runs if its time has come, and is set for the next. */
    private async due(id: number) {
        const schedule = this.schedules.find((one) => one.id === id);
        if (!schedule || schedule.next_at === null) {
            return;
        }
        const due = schedule.next_at;
        if (due * 1000 > Date.now()) {
            this.arm(schedule);
            return;
        }
        schedule.next_at = nextAfter(schedule.rule, due);
        await this.run(schedule, due);
        this.arm(schedule);
        this.changed();
    }

    /** Whether the previous run is still busy: its message waits, or its turn goes on. */
    private stillBusy(schedule: Schedule): boolean {
        const session = schedule.last_session;
        if (session === null || this.host.sessionState(session) !== "open") {
            return false;
        }
        const mine = (scheduled: Scheduled | undefined) => scheduled?.schedule === schedule.id;
        if (this.host.queue(session).some((message) => mine(message.scheduled))) {
            return true;
        }
        const said = this.host.history(session).findLast((event) => event.type === "user_message");
        return this.host.isBusy(session) && said?.type === "user_message" && mine(said.scheduled);
    }

    /** Sends the schedule's prompt where it goes, and keeps how that went. */
    private async run(schedule: Schedule, due: number) {
        schedule.last_at = seconds(Date.now());
        if (this.stillBusy(schedule)) {
            schedule.missed += 1;
            schedule.last = "Skipped: the previous run is still busy";
            return;
        }
        const scheduled: Scheduled = { schedule: schedule.id, due, late: false };
        try {
            const { last, session } = await this.send(schedule, scheduled);
            schedule.last = last;
            schedule.last_session = session;
        } catch (error) {
            schedule.last = `Failed: ${error instanceof Error ? error.message : String(error)}`;
            this.pauseFor(schedule, error);
        }
    }

    private async send(
        schedule: Schedule,
        scheduled: Scheduled,
    ): Promise<{ last: string; session: number }> {
        const { prompt, target } = schedule;
        const why = targetRefusal(target, this.host);
        if (why !== null) {
            throw new Error(why);
        }
        if (target.kind === "session") {
            const now = this.host.deliver(target.session_id, prompt, scheduled);
            return { last: now ? "Sent" : "Queued behind a turn", session: target.session_id };
        }
        const session =
            target.kind === "new_session"
                ? this.host.startSession(target.task_id, target.start, prompt, scheduled)
                : await this.host.startTask(target.project_id, target.start, prompt, scheduled);
        return { last: `Started session ${session}`, session };
    }

    /** Pauses a schedule that could not send, and tells the windows why, once. */
    private pauseFor(schedule: Schedule, error: unknown) {
        const why = error instanceof Error ? error.message : String(error);
        const said = /closed/.test(why) ? "Its session is closed" : `It could not send: ${why}`;
        schedule.paused = said;
        schedule.next_at = null;
        this.host.announce({ type: "schedule_paused", schedule: schedule.id, why: said });
    }
}

/** The schedule calls, on the sample's schedules. */
export function schedulesApi(
    schedules: MockSchedules,
): Pick<
    Api,
    | "schedules"
    | "scheduleAdd"
    | "scheduleEdit"
    | "schedulePause"
    | "scheduleRemove"
    | "scheduleRunNow"
> {
    return {
        schedules: async () => schedules.list(),
        scheduleAdd: async (schedule) => schedules.add(schedule),
        scheduleEdit: async (id, schedule) => schedules.edit(id, schedule),
        schedulePause: async (id, paused) => schedules.pause(id, paused),
        scheduleRemove: async (id) => schedules.remove(id),
        scheduleRunNow: async (id) => schedules.runNow(id),
    };
}
