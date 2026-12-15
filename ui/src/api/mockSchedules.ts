import { checkImage } from "../images";
import { LONGEST_WAIT_MS } from "../rateLimit";
import { PLAIN_TASK, WEEKDAYS } from "../schedules";
import type { Api } from "./client";
import { decoded } from "./mockImages";
import { MOCK_SCREENSHOT } from "./mockScreenshot";
import type {
    AgentEvent,
    NewSchedule,
    PausedKind,
    Project,
    QueuedMessage,
    RunKind,
    Schedule,
    Scheduled,
    ScheduleRule,
    ScheduleTarget,
    SessionSetup,
    TargetParts,
    TaskSetup,
} from "./types";

// The sample's schedules, kept and fired as the core does it (`schedules.rs`): each has a timer
// to its next time; when it comes, its prompt goes through the session's queue (at once to an
// idle session, behind a busy one), into a new session of a task, or into a new task, marked
// `scheduled`. A run due while the previous one is still busy is skipped and counted as missed;
// Run now is not, goes while paused, and ends a one-off. A schedule whose place is closed or
// gone, or whose new session cannot start, is paused and told as `schedule_paused`, its run not
// used up: a one-off resumed after its time goes then, up to a day late. Every change, and
// every run, is told on session 0 as `config_changed` of kind `schedule`. What the core refuses
// is refused here too, with its words. Why one is paused and how its last run went are kept as
// words and as kinds together, and where it goes as words and in parts, as the core keeps them.
// A one-off into a new task keeps all New task set it up with (`TaskSetup`), and the images
// pasted for it, by name, until its run starts the task with them; a start that fails pauses
// it, its images kept, as the core does.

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
    /**
     * Starts a new task of repository `projectId`, set up as `task` says, its first session
     * started as `start` says and sent `text` with `images` (in base64); the session's id.
     */
    startTask(
        projectId: number,
        start: SessionSetup,
        task: TaskSetup,
        images: string[],
        text: string,
        scheduled: Scheduled,
    ): Promise<number>;
    /** Tells every window something that belongs to no session. */
    announce(event: AgentEvent): void;
}

const HOUR = 3600;
const DAY = 24 * HOUR;

/** How late a run may be and still count as on time, in seconds, as the core's `GRACE`. */
const GRACE = 10 * 60;

/** The pauses that say no more than their kind, in the core's words (`schedules/kinds.rs`). */
const PAUSED_WORDS = {
    by_you: "Paused by you",
    session_closed: "Its session is closed",
    session_gone: "Its session is gone",
    task_removed: "Its task was removed",
    repository_gone: "Its repository is gone",
} as const satisfies Partial<Record<PausedKind, string>>;

const START_FAILED = "It could not start its session";

/** Why a schedule or a watch pauses, as the core says it: its kind, and its words. */
export interface Pause {
    kind: PausedKind;
    why: string;
}

/** A pause of a kind that says no more than itself, in the core's words. */
export function pauseOf(kind: keyof typeof PAUSED_WORDS): Pause {
    return { kind, why: PAUSED_WORDS[kind] };
}

/** The pauses Swarmed made for a place, which an edit that sends it elsewhere takes off. */
const FOR_PLACE = new Set<PausedKind>([
    "session_closed",
    "session_gone",
    "task_removed",
    "repository_gone",
    "start_failed",
]);

/** Whether a pause of `kind` was made for a place, as the core's `PausedKind::for_place`. */
export function pausedForPlace(kind: PausedKind | null): boolean {
    return kind !== null && FOR_PLACE.has(kind);
}

/** A new session for a run could not be started; its message says why. */
class StartFailed extends Error {}

/** How a run that did not go because of `why` went, as the core says it. */
function notSent(why: string): { last: string; last_kind: RunKind } {
    return {
        last: `Not sent: ${why.charAt(0).toLowerCase()}${why.slice(1)}`,
        last_kind: "not_sent",
    };
}

/** Why a run into `target` cannot go, as the core says it; `null` if it can. */
function blockedBy(target: ScheduleTarget, host: ScheduleHost): Pause | null {
    if (target.kind === "session") {
        const state = host.sessionState(target.session_id);
        if (state === "open") {
            return null;
        }
        return pauseOf(state === "closed" ? "session_closed" : "session_gone");
    }
    if (targetRefusal(target, host) === null) {
        return null;
    }
    return pauseOf(target.kind === "new_session" ? "task_removed" : "repository_gone");
}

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
    return targetRefusal(target, host) ?? imagesRefusal(schedule);
}

/** What the core refuses of a new task's setup and its pasted images; `null` if nothing. */
function imagesRefusal(schedule: NewSchedule): string | null {
    const { target, images = [] } = schedule;
    if (target.kind === "new_task" && target.task?.branch && target.task.pull !== null) {
        return "a task for a pull request is made on its branch, and takes no other to check out: choose the branch or the pull request";
    }
    if (images.length > 0 && target.kind !== "new_task") {
        return "only a schedule into a new task keeps pasted images: attach them as files instead";
    }
    for (const data of images) {
        const checked = checkImage(decoded(data));
        if ("refused" in checked) {
            return checked.refused;
        }
    }
    return null;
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

/** Where a schedule or a watch goes, in words and in parts, as the core says it. */
export function placeOf(
    target: ScheduleTarget,
    projects: Project[],
): { where: string; target_parts: TargetParts } {
    return { where: whereOf(target, projects), target_parts: partsOf(target, projects) };
}

/** Where a schedule goes, in parts, as the core says it; each `null` where it is gone. */
function partsOf(target: ScheduleTarget, projects: Project[]): TargetParts {
    const none: TargetParts = { session_title: null, repository: null, task: null };
    const tasks = projects.flatMap((project) => project.tasks.map((task) => ({ project, task })));
    const placed = ({ project, task }: (typeof tasks)[number]): TargetParts => ({
        ...none,
        repository: project.chats ? null : project.name,
        task: task.name,
    });
    if (target.kind === "session") {
        const home = tasks.find(({ task }) =>
            task.sessions.some((one) => one.id === target.session_id),
        );
        const title = home?.task.sessions.find((one) => one.id === target.session_id)?.title;
        return home ? { ...placed(home), session_title: title || null } : none;
    }
    if (target.kind === "new_session") {
        const home = tasks.find(({ task }) => task.id === target.task_id);
        return home ? placed(home) : none;
    }
    const project = projects.find((one) => one.id === target.project_id);
    return { ...none, repository: project?.name ?? null };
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

/** The session the sample's paused schedule goes into, closed: Reopen puts it back. */
export const SAMPLE_CLOSED_SESSION = {
    id: 14,
    taskId: 6,
    title: "Draft the release notes",
} as const;

/** The image pasted into the sample's one-off from New task, by the name it is kept under. */
export const SAMPLE_KEPT_IMAGE = "pasted-1.png";

/**
 * A new task's setup as the core keeps it: `tracker_issue` left out when it is for none, so that
 * older Swarmeds read the schedule (`TaskSetup` in `schedules.rs`).
 */
function asKept(task: TaskSetup): TaskSetup {
    const { tracker_issue, ...rest } = task;
    return tracker_issue == null ? rest : task;
}

/**
 * The sample's one-off from New task: into a new task of storefront for issue #142, set up in
 * `staging`, with a file and a pasted image, and planned by a reviewer. For no tracker issue, so
 * its setup leaves `tracker_issue` out, as the core writes it.
 */
export const SAMPLE_FROM_NEW_TASK: TaskSetup = asKept({
    ...PLAIN_TASK,
    environment: { named: "staging" },
    issue: 142,
    files: ["/Users/you/code/storefront/src/export/csv.ts"],
    images: [SAMPLE_KEPT_IMAGE],
});

/**
 * What the sample holds as the window opens: a one-off into "Why does the CSV export drop the
 * VAT column?", due a minute after load; a weekdays one at 09:00 into a new session of
 * `rule-engine` that missed two runs; one paused, its session closed; and one sent later from
 * New task, tomorrow at 09:00, into a new task of storefront set up as `SAMPLE_FROM_NEW_TASK`.
 */
export function sampleSchedules(projects: Project[], now: Date): Schedule[] {
    const loaded = seconds(now.getTime());
    const base = {
        last_at: null,
        last: null,
        last_kind: null,
        last_session: null,
        missed: 0,
        paused: null,
        paused_kind: null,
    };
    const closedSession = pauseOf("session_closed");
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
        target: { kind: "session", session_id: SAMPLE_CLOSED_SESSION.id },
    };
    const tomorrow = new Date(now.getTime());
    tomorrow.setDate(tomorrow.getDate() + 1);
    const fromNewTask: NewSchedule = {
        prompt: "Put the VAT column back into the CSV export, as #142 asks, and cover it with a test.",
        rule: { kind: "once", at: atTimeOn(tomorrow, "09:00") },
        target: {
            kind: "new_task",
            project_id: 1,
            start: { ...CLAUDE_AUTO, role: "reviewer" },
            task: SAMPLE_FROM_NEW_TASK,
        },
    };
    return [
        {
            ...base,
            ...oneOff,
            id: 1,
            ...placeOf(oneOff.target, projects),
            next_at: nextAfter(oneOff.rule, loaded),
            created_at: loaded - DAY,
        },
        {
            ...base,
            ...weekdays,
            id: 2,
            ...placeOf(weekdays.target, projects),
            next_at: nextAfter(weekdays.rule, loaded),
            last_at: lastWorkday(now, "09:00"),
            last: "Started session 11",
            last_kind: "started_session",
            last_session: 11,
            missed: 2,
            created_at: loaded - 30 * DAY,
        },
        {
            ...base,
            ...closed,
            id: 3,
            // Its session is closed, and the window's tree holds only those open.
            where: `${SAMPLE_CLOSED_SESSION.title} (storefront / dark-mode)`,
            target_parts: {
                session_title: SAMPLE_CLOSED_SESSION.title,
                repository: "storefront",
                task: "dark-mode",
            },
            next_at: null,
            paused: closedSession.why,
            paused_kind: closedSession.kind,
            last_at: lastWorkday(now, "18:00"),
            ...notSent(closedSession.why),
            created_at: loaded - 14 * DAY,
        },
        {
            ...base,
            ...fromNewTask,
            id: 4,
            ...placeOf(fromNewTask.target, projects),
            next_at: nextAfter(fromNewTask.rule, loaded),
            created_at: loaded - HOUR,
        },
    ];
}

/** The schedules, and the timers that run each at its next time. */
export class MockSchedules {
    private schedules: Schedule[];
    private readonly timers = new Map<number, ReturnType<typeof setTimeout>>();
    private nextId = 100;
    private readonly host: ScheduleHost;
    /** The images pasted for each schedule's new task, by name, in base64, until its run. */
    private readonly images = new Map<number, Map<string, string>>();
    private nextImage = 2;

    constructor(host: ScheduleHost) {
        this.host = host;
        this.schedules = sampleSchedules(host.projects(), new Date());
        this.images.set(4, new Map([[SAMPLE_KEPT_IMAGE, MOCK_SCREENSHOT]]));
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
        const id = this.nextId++;
        const { prompt, rule } = made;
        const target = this.keep(id, made);
        const schedule: Schedule = {
            prompt,
            rule,
            target,
            id,
            ...placeOf(made.target, this.host.projects()),
            next_at: nextAfter(made.rule, now),
            paused: null,
            paused_kind: null,
            last_at: null,
            last: null,
            last_kind: null,
            last_session: null,
            missed: 0,
            created_at: now,
        };
        this.schedules.push(schedule);
        this.arm(schedule);
        return this.changed();
    }

    /**
     * Changes a schedule. A pause Swarmed made, its place closed or gone, is taken off by an
     * edit that sends it elsewhere; the user's own stays.
     */
    edit(id: number, made: NewSchedule): Schedule[] {
        const schedule = this.found(id);
        this.refuse(made);
        const target = this.keep(id, made);
        const moved = JSON.stringify(target) !== JSON.stringify(schedule.target);
        if (moved && pausedForPlace(schedule.paused_kind)) {
            schedule.paused = null;
            schedule.paused_kind = null;
        }
        Object.assign(
            schedule,
            { prompt: made.prompt, rule: made.rule, target },
            {
                ...placeOf(made.target, this.host.projects()),
                next_at:
                    schedule.paused === null ? nextAfter(made.rule, seconds(Date.now())) : null,
            },
        );
        this.arm(schedule);
        return this.changed();
    }

    /**
     * Pauses a schedule, or resumes a paused one. A one-off that went has nothing to pause,
     * and a schedule that runs nothing to resume: either is left as it is.
     */
    pause(id: number, paused: boolean): Schedule[] {
        const schedule = this.found(id);
        const done = schedule.paused === null && schedule.next_at === null;
        if (paused && !done) {
            const byYou = pauseOf("by_you");
            schedule.paused = byYou.why;
            schedule.paused_kind = byYou.kind;
            schedule.next_at = null;
        } else if (!paused && schedule.paused !== null) {
            this.resume(schedule);
        } else {
            return this.list();
        }
        this.arm(schedule);
        return this.changed();
    }

    /**
     * Lets a paused schedule run again from now. A paused one-off never went: one whose time
     * passed goes now, late, up to a day late, and is missed past that.
     */
    private resume(schedule: Schedule) {
        const why = targetRefusal(schedule.target, this.host);
        if (why !== null) {
            throw new Error(`${why}: point the schedule somewhere else to resume it`);
        }
        const now = seconds(Date.now());
        const { rule } = schedule;
        schedule.paused = null;
        schedule.paused_kind = null;
        if (rule.kind !== "once" || rule.at > now) {
            schedule.next_at = nextAfter(rule, now);
        } else if (now - rule.at <= DAY) {
            schedule.next_at = rule.at;
        } else {
            schedule.next_at = null;
            schedule.missed += 1;
            schedule.last_at = now;
            schedule.last = "Missed: paused for more than a day past its time";
            schedule.last_kind = "missed";
        }
    }

    remove(id: number): Schedule[] {
        this.found(id);
        clearTimeout(this.timers.get(id));
        this.timers.delete(id);
        this.images.delete(id);
        this.schedules = this.schedules.filter((one) => one.id !== id);
        return this.changed();
    }

    /** Runs a schedule within seconds, as the core's Run now does (`runAsked`). */
    runNow(id: number) {
        this.found(id);
        setTimeout(() => void this.runAsked(id), RUN_NOW_MS);
    }

    /**
     * Run now: it goes whatever the previous run is doing, paused or not. A one-off is done
     * with then; asked while a repeating run is due, it is that run, and moves the schedule on.
     * A place closed or gone pauses it instead, told once.
     */
    private async runAsked(id: number) {
        const schedule = this.schedules.find((one) => one.id === id);
        if (!schedule) {
            return;
        }
        const pause = blockedBy(schedule.target, this.host);
        if (pause !== null) {
            this.pauseFor(schedule, pause, schedule.paused === null);
            this.changed();
            return;
        }
        const now = seconds(Date.now());
        const due = this.foldedDue(schedule, now);
        if (schedule.rule.kind === "once") {
            schedule.next_at = null;
        } else if (due !== null) {
            schedule.next_at = nextAfter(schedule.rule, now);
        }
        await this.run(schedule, due ?? now, true);
        this.arm(schedule);
        this.changed();
    }

    /** The time due a run asked for at `now` stands for: a repeating one's, due on time. */
    private foldedDue(schedule: Schedule, now: number): number | null {
        const due = schedule.next_at;
        const onTime = due !== null && due <= now && now - due <= GRACE;
        return schedule.rule.kind !== "once" && onTime ? due : null;
    }

    /**
     * Keeps the images pasted for schedule `id`'s new task, as the core does: those it had and
     * still names, then the new ones, each under a name of its own; the rest go, and all of them
     * for a schedule no longer into a new task. Where it goes, its task naming what it keeps.
     */
    private keep(id: number, made: NewSchedule): ScheduleTarget {
        const { target, images = [] } = made;
        if (target.kind !== "new_task") {
            this.images.delete(id);
            return target;
        }
        const had = this.images.get(id) ?? new Map<string, string>();
        const task = target.task ?? PLAIN_TASK;
        const unknown = task.images.find((name) => !had.has(name));
        if (unknown !== undefined) {
            throw new Error(`\`${unknown}\` is no image kept for this schedule: paste it again`);
        }
        const kept = new Map(task.images.map((name) => [name, had.get(name) ?? ""]));
        for (const data of images) {
            kept.set(`pasted-${this.nextImage++}.png`, data);
        }
        this.images.set(id, kept);
        return { ...target, task: asKept({ ...task, images: [...kept.keys()] }) };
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
        // A place closed or gone pauses it before the run is taken: a one-off keeps its time.
        const pause = blockedBy(schedule.target, this.host);
        if (pause !== null) {
            this.pauseFor(schedule, pause, true);
            this.changed();
            return;
        }
        schedule.next_at = nextAfter(schedule.rule, due);
        await this.run(schedule, due, false);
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

    /**
     * Sends the schedule's prompt where it goes, and keeps how that went. A due run is skipped
     * while the previous one is still busy; one asked for with Run now is not. A new session
     * that cannot start pauses the schedule; any other failure only says so.
     */
    private async run(schedule: Schedule, due: number, asked: boolean) {
        schedule.last_at = seconds(Date.now());
        if (!asked && this.stillBusy(schedule)) {
            schedule.missed += 1;
            schedule.last = "Skipped: the previous run is still busy";
            schedule.last_kind = "skipped";
            return;
        }
        const scheduled: Scheduled = { schedule: schedule.id, due, late: false };
        try {
            const { last, last_kind, session } = await this.send(schedule, scheduled);
            Object.assign(schedule, { last, last_kind, last_session: session });
        } catch (error) {
            const why = error instanceof Error ? error.message : String(error);
            if (error instanceof StartFailed) {
                const startFailed = {
                    kind: "start_failed",
                    why: `${START_FAILED}: ${why}`,
                } as const;
                this.pauseFor(schedule, startFailed, true);
            } else {
                schedule.last = `Failed: ${why}`;
                schedule.last_kind = "failed";
            }
        }
    }

    private async send(
        schedule: Schedule,
        scheduled: Scheduled,
    ): Promise<{ last: string; last_kind: RunKind; session: number }> {
        const { prompt, target } = schedule;
        if (target.kind === "session") {
            const now = this.host.deliver(target.session_id, prompt, scheduled);
            return {
                last: now ? "Sent" : "Queued behind a turn",
                last_kind: now ? "sent" : "queued",
                session: target.session_id,
            };
        }
        const session =
            target.kind === "new_session"
                ? this.startSession(target.task_id, target.start, prompt, scheduled)
                : await this.startTask(schedule, prompt, scheduled);
        return { last: `Started session ${session}`, last_kind: "started_session", session };
    }

    /**
     * Starts a run's new task, set up as its schedule kept it, with the images pasted for it,
     * which then go, as the core moves them into the new session's folder. One that cannot
     * start says so as `StartFailed`, its images kept.
     */
    private async startTask(schedule: Schedule, prompt: string, scheduled: Scheduled) {
        const { target } = schedule;
        if (target.kind !== "new_task") {
            throw new Error("not a schedule into a new task");
        }
        const task = target.task ?? PLAIN_TASK;
        const kept = this.images.get(schedule.id);
        const images = task.images.flatMap((name) => kept?.get(name) ?? []);
        try {
            const { project_id, start } = target;
            const session = await this.host.startTask(
                project_id,
                start,
                task,
                images,
                prompt,
                scheduled,
            );
            this.images.delete(schedule.id);
            schedule.target = { ...target, task: { ...task, images: [] } };
            return session;
        } catch (error) {
            throw new StartFailed(error instanceof Error ? error.message : String(error));
        }
    }

    /** Starts a run's new session; one that cannot start says so as `StartFailed`. */
    private startSession(
        taskId: number,
        start: SessionSetup,
        prompt: string,
        scheduled: Scheduled,
    ): number {
        try {
            return this.host.startSession(taskId, start, prompt, scheduled);
        } catch (error) {
            throw new StartFailed(error instanceof Error ? error.message : String(error));
        }
    }

    /**
     * Pauses a schedule that cannot send, as `pause` says, unless it is paused already, and
     * keeps that its run did not go; tells the windows when `told` says this pause is the one
     * that paused it.
     */
    private pauseFor(schedule: Schedule, pause: Pause, told: boolean) {
        if (schedule.paused === null) {
            schedule.paused = pause.why;
            schedule.paused_kind = pause.kind;
        }
        schedule.next_at = null;
        schedule.last_at = seconds(Date.now());
        Object.assign(schedule, notSent(pause.why));
        if (told) {
            const { why, kind } = pause;
            this.host.announce({ type: "schedule_paused", schedule: schedule.id, why, kind });
        }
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
