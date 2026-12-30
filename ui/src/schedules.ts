// Schedules: a prompt, a time, and where it goes (`schedules.rs` in the core). Pure, so it can be
// tested; the list, the editor and Send later only act on it.
//
// A schedule sends its prompt once at a date and time, or again and again: every N hours from a
// first time, daily at a time, or on chosen weekdays at a time, all in local time. It goes into
// a session (sent at once to an idle one, queued behind a busy one), into a new session of a task
// each run, or, for a one-off only, into a new task of a repository. The core keeps them, fires
// them in the Swarmed that keeps house, and says how each run went; the window only shows that
// (`ruleSaid`, `nextSaid`, `lastSaid`) and builds what the editor sends (`scheduleOf`), refusing
// in the form what the core would refuse (`formProblem`). A run due while the previous one is
// still busy is skipped and counted as missed, and a one-off more than a day late is missed,
// not sent: the core decides both, and the row says so.
//
// The core says why a schedule or a watch is paused, how a run went and where it goes in words,
// and as kinds and parts beside them (#641). The window reads the kinds, never the words: it
// colours a run by how it went (`runTone`), words a pause in the user's style where the kind
// says it all (`whyPaused`), and offers to reopen a session whose closing paused one
// (`sessionToReopen`). How late a run went, and what stopped a start, are in the words alone.
//
// A message a schedule sent carries `scheduled` (`AgentEvent`'s `user_message`): the transcript
// says so over it (`scheduledSaid`), ↑ in the message box passes over it, as the user did not
// type it, and it wakes no snoozed session.
//
// Send later in New task (⌘⌥↩, or its clock) opens the editor on everything the task would
// start with now (`NewTaskAsk`): the prompt, the first session's setup and one more for each
// other agent chosen, and what the task is set up with beyond that (`TaskSetup`: its issue or
// pull request, branch, environment, files, mentions and pasted images). Only the time is
// chosen there; each agent makes a schedule of its own, at the same time (`newTaskSchedules`),
// as New task starts a task for each, saved all or none (`saveAllOrNone`). The core keeps the pasted images until the run. A
// schedule into a new task set up beyond its repository's default (`keptWhole`) is shown so
// when it is changed, and keeps its repository. A one-off's time offers the choices snoozing a
// session does (`oneOffChoices`), by the same hours, so that the two read alike.

import { accountRunOn, MAIN_ACCOUNT_LABEL } from "./accounts";
import type {
    AccountChoice,
    NewSchedule,
    PausedKind,
    Project,
    RoleDefault,
    RoleInfo,
    RunKind,
    Schedule,
    Scheduled,
    ScheduleRule,
    ScheduleTarget,
    SessionSetup,
    Supervision,
    TaskSetup,
    Weekday,
} from "./api/types";
import { repositoriesOf } from "./chats";
import { CLAUDE } from "./claude";
import type { PillTone } from "./components/Pill";
import type { PastedImage } from "./images";
import { type IssueLink, trackerWords } from "./issues";
import type { PullLink } from "./reviewing";
import { roleHolds } from "./roles";
import { fieldTime, type SnoozeHours, snoozeChoices, timeOfField, wakeTime } from "./snooze";
import { capitalized, type Words, wordsFor } from "./wording";

/** The days of the week in the order a week is written, Monday first. */
export const WEEKDAYS: Weekday[] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/** Each day's short name, as a schedule's line writes it. */
export const DAY_NAMES: Record<Weekday, string> = {
    mon: "Mon",
    tue: "Tue",
    wed: "Wed",
    thu: "Thu",
    fri: "Fri",
    sat: "Sat",
    sun: "Sun",
};

/** The working days, which a schedule on weekdays starts on. */
const WORKDAYS: Weekday[] = ["mon", "tue", "wed", "thu", "fri"];

/** The most hours apart a repeating schedule runs, as the core allows: a week. */
export const MOST_HOURS = 168;

/** Short names by `Date.getDay()`, Sunday first, as a date is written. */
const SHORT_DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

const MINUTE_MS = 60 * 1000;
const HOUR_MS = 60 * MINUTE_MS;

const two = (n: number) => String(n).padStart(2, "0");

/**
 * A time, in seconds since 1970, as a local time of day: "09:00". In 24 hours for everybody, not as
 * `clock.ts` has it: it stands beside the times of a schedule's rule, which the core writes so.
 */
export function clockOf(at: number): string {
    const date = new Date(at * 1000);
    return `${two(date.getHours())}:${two(date.getMinutes())}`;
}

/** Whether two dates fall on the same local day. */
function sameDay(one: Date, other: Date): boolean {
    return one.toDateString() === other.toDateString();
}

/** `now`'s local day moved on by `days`. */
function dayAfter(now: Date, days: number): Date {
    const day = new Date(now.getTime());
    day.setDate(day.getDate() + days);
    return day;
}

/** A day, local: "Tue 1 Dec", with the year when it is not `now`'s. */
function dayOf(date: Date, now: Date): string {
    const day = `${SHORT_DAYS[date.getDay()]} ${date.getDate()} ${MONTHS[date.getMonth()]}`;
    return date.getFullYear() === now.getFullYear() ? day : `${day} ${date.getFullYear()}`;
}

/** A time, in seconds since 1970, as a day and a time of day: "Tue 1 Dec 09:00". */
export function dayAndTime(at: number, now: Date): string {
    return `${dayOf(new Date(at * 1000), now)} ${clockOf(at)}`;
}

/** A day, local, as seen from `now`: "today", "tomorrow", "yesterday", or further off "Tue 1 Dec". */
export function daySaid(date: Date, now: Date): string {
    const near: [Date, string][] = [
        [now, "today"],
        [dayAfter(now, 1), "tomorrow"],
        [dayAfter(now, -1), "yesterday"],
    ];
    return near.find(([day]) => sameDay(day, date))?.[1] ?? dayOf(date, now);
}

/**
 * A time, in seconds since 1970, as seen from `now`: "today 09:00", "tomorrow 09:00",
 * "yesterday 09:00", or further off its day and time.
 */
export function whenSaid(at: number, now: Date): string {
    return `${daySaid(new Date(at * 1000), now)} ${clockOf(at)}`;
}

/** Days as a schedule's line lists them, in the week's order: "Mon, Wed". */
export function daysSaid(days: Weekday[]): string {
    return WEEKDAYS.filter((day) => days.includes(day))
        .map((day) => DAY_NAMES[day])
        .join(", ");
}

/** Whether days are exactly Monday to Friday, which alone are called weekdays. */
function workweek(days: Weekday[]): boolean {
    return days.length === WORKDAYS.length && WORKDAYS.every((day) => days.includes(day));
}

/**
 * When a schedule runs, in words: "Once, Tue 1 Dec 09:00", "Every 6 hours", "Daily at 09:00",
 * "Weekdays at 09:00" for Monday to Friday and the days otherwise, "Mon, Wed at 09:00".
 */
export function ruleSaid(rule: ScheduleRule, now: Date): string {
    switch (rule.kind) {
        case "once":
            return `Once, ${dayAndTime(rule.at, now)}`;
        case "every":
            return rule.hours === 1 ? "Every hour" : `Every ${rule.hours} hours`;
        case "daily":
            return `Daily at ${rule.time}`;
        case "weekdays":
            return `${workweek(rule.days) ? "Weekdays" : daysSaid(rule.days)} at ${rule.time}`;
    }
}

/** When a schedule runs next, in words: "Next today 09:00", or why it does not run again. */
export function nextSaid(schedule: Schedule, now: Date): string {
    if (schedule.paused !== null) {
        return "Paused";
    }
    if (schedule.next_at !== null) {
        return `Next ${whenSaid(schedule.next_at, now)}`;
    }
    return schedule.rule.kind === "once" ? "Not again: it ran once" : "No next run";
}

/** When a schedule runs and when next, on one line: "Weekdays at 09:00 · Next Mon 7 Dec 09:00". */
export function timesSaid(schedule: Schedule, now: Date): string {
    return `${ruleSaid(schedule.rule, now)} · ${nextSaid(schedule, now)}`;
}

/** How a schedule's last run went, in words: "Last today 09:00: Sent"; `null` before any. */
export function lastSaid(schedule: Schedule, now: Date): string | null {
    if (schedule.last_at === null && schedule.last === null) {
        return null;
    }
    const when = schedule.last_at === null ? "Last" : `Last ${whenSaid(schedule.last_at, now)}`;
    return schedule.last === null ? when : `${when}: ${schedule.last}`;
}

/**
 * Whether a schedule offers Pause or Resume: not a one-off that went or was missed, which has
 * nothing left to pause.
 */
export function pausable(schedule: Schedule): boolean {
    return schedule.paused !== null || schedule.next_at !== null;
}

/**
 * What a run looks like by how it went, as its kind says: moss went, busy waits its turn, sand
 * was passed over or missed, clay did not go; none for a kind a newer Swarmed knows, and before
 * the first run.
 */
export function runTone(kind: RunKind | null): PillTone | undefined {
    return kind === null ? undefined : RUN_TONES[kind];
}

const RUN_TONES: Record<RunKind, PillTone | undefined> = {
    sent: "moss",
    started_session: "moss",
    started_task: "moss",
    queued: "busy",
    skipped: "sand",
    missed: "sand",
    passed_over: "sand",
    no_room: "sand",
    not_sent: "clay",
    failed: "clay",
    other: undefined,
};

/**
 * Why a schedule or a watch is paused, in the user's style: from its kind where that says it
 * all, the core's words (`why`) where they say more, what stopped a start or how many runs a
 * limit allows, or where the kind is a newer Swarmed's. In the plain style, the core's words.
 */
export function whyPaused(kind: PausedKind | null, why: string, words: Words): string {
    switch (kind) {
        case "by_you":
            return "Paused by you";
        case "session_closed":
            return `Its ${words.session} is closed`;
        case "session_gone":
            return `Its ${words.session} is gone`;
        case "task_removed":
            return `Its ${words.terms.task} was removed`;
        case "repository_gone":
            return `Its ${words.terms.repository} is gone`;
        default:
            return why;
    }
}

/**
 * The session to reopen for a schedule or a watch paused because that session was closed, so
 * that it can go again; `null` for any other pause, and for one that runs.
 */
export function sessionToReopen(paused: {
    paused_kind: PausedKind | null;
    target: ScheduleTarget;
}): number | null {
    const { paused_kind: kind, target } = paused;
    return kind === "session_closed" && target.kind === "session" ? target.session_id : null;
}

/** How many runs a schedule missed, in words; `null` for none. */
export function missedSaid(missed: number): string | null {
    if (missed <= 0) {
        return null;
    }
    return missed === 1 ? "Missed 1 run" : `Missed ${missed} runs`;
}

/** The schedules as the list shows them: the next to run first, then those that will not. */
export function inListOrder(schedules: Schedule[]): Schedule[] {
    const next = (schedule: Schedule) => schedule.next_at ?? Number.POSITIVE_INFINITY;
    return schedules.toSorted((one, other) => next(one) - next(other) || one.id - other.id);
}

/**
 * What the transcript says over a message a schedule sent: that it did, and when it was due if
 * it went late, by the time alone on `now`'s day and by its day further off. A message still
 * waiting in the queue says so by `lead`.
 */
export function scheduledSaid(
    scheduled: Scheduled,
    now: Date,
    lead = "Sent by a schedule",
): string {
    if (!scheduled.late) {
        return lead;
    }
    const due = new Date(scheduled.due * 1000);
    const at = sameDay(due, now)
        ? clockOf(scheduled.due)
        : `${dayOf(due, now)}, ${clockOf(scheduled.due)}`;
    return `${lead}, late: it was due at ${at}`;
}

/** When a schedule sends: the kinds of its rule. */
export type When = ScheduleRule["kind"];

/** Where a schedule sends: the kinds of its target. */
export type Where = ScheduleTarget["kind"];

/** A schedule as the editor holds it while it is written: every field, used or not. */
export interface ScheduleForm {
    prompt: string;
    when: When;
    /** A one-off's time, and every N hours' first run, as a `datetime-local` field holds it. */
    at: string;
    /** Every how many hours, as typed. */
    hours: string;
    /** The time of day of a daily schedule and one on weekdays, `HH:MM`. */
    time: string;
    days: Weekday[];
    where: Where;
    sessionId: number | null;
    taskId: number | null;
    projectId: number | null;
    /** How a new session, or a new task's first one, starts. */
    start: SessionSetup;
    /**
     * What a new task is set up with beyond its first session, as the schedule being changed
     * keeps it; `null` for a new schedule, whose task is set up as its repository's default.
     */
    task: TaskSetup | null;
}

/** Where a new schedule starts out going: the session on screen if there is one. */
export interface Place {
    where: Where;
    sessionId: number | null;
    taskId: number | null;
    projectId: number | null;
}

/** The open tasks, in the tree's order: those a schedule can go into. */
function openTasks(projects: Project[]) {
    return projects.flatMap((project) =>
        project.tasks.filter((task) => !task.archived).map((task) => ({ project, task })),
    );
}

/**
 * Where a new schedule goes until the user says otherwise: the session on screen, its task and
 * repository; with none on screen, a new session of the first open task, or a new task of the
 * first repository.
 */
export function placeFor(projects: Project[], selected: number | null): Place {
    const tasks = openTasks(projects);
    const home = tasks.find(({ task }) => task.sessions.some((one) => one.id === selected));
    const repositories = repositoriesOf(projects);
    const repository = home && repositories.includes(home.project) ? home.project : repositories[0];
    const task = home?.task ?? tasks[0]?.task;
    const session = home ? selected : (tasks.flatMap(({ task }) => task.sessions)[0]?.id ?? null);
    const where: Where = home ? "session" : task ? "new_session" : "new_task";
    return {
        where,
        sessionId: session,
        taskId: task?.id ?? null,
        projectId: repository?.id ?? null,
    };
}

/**
 * The time a new one-off starts on: the next full hour at least a quarter of an hour from
 * `now`, in seconds since 1970.
 */
export function nextFullHour(now: Date): number {
    const at = new Date(now.getTime() + 15 * MINUTE_MS + HOUR_MS - 1);
    at.setMinutes(0, 0, 0);
    return Math.floor(at.getTime() / 1000);
}

/** A form for a new schedule, going to `place`, its new sessions started as `start`. */
export function newForm(now: Date, place: Place, start: SessionSetup, prompt = ""): ScheduleForm {
    return {
        prompt,
        when: "once",
        at: fieldTime(nextFullHour(now)),
        hours: "6",
        time: "09:00",
        days: WORKDAYS,
        ...place,
        start,
        task: null,
    };
}

/** The form for changing `schedule`, every field it does not use as a new form has it. */
export function formOf(schedule: NewSchedule, blank: ScheduleForm): ScheduleForm {
    return {
        ...blank,
        prompt: schedule.prompt,
        ...ruleFields(schedule.rule),
        ...targetFields(schedule.target),
    };
}

function ruleFields(rule: ScheduleRule): Partial<ScheduleForm> {
    switch (rule.kind) {
        case "once":
            return { when: "once", at: fieldTime(rule.at) };
        case "every":
            return { when: "every", hours: String(rule.hours), at: fieldTime(rule.from) };
        case "daily":
            return { when: "daily", time: rule.time };
        case "weekdays":
            return { when: "weekdays", time: rule.time, days: rule.days };
    }
}

function targetFields(target: ScheduleTarget): Partial<ScheduleForm> {
    switch (target.kind) {
        case "session":
            return { where: "session", sessionId: target.session_id };
        case "new_session":
            return { where: "new_session", taskId: target.task_id, start: target.start };
        case "new_task":
            return {
                where: "new_task",
                projectId: target.project_id,
                start: target.start,
                task: target.task ?? null,
            };
    }
}

/**
 * The form with its schedule running `when`. A new task each run is for a one-off only: one
 * that comes to repeat goes to a new session of a task instead.
 */
export function withWhen(form: ScheduleForm, when: When): ScheduleForm {
    const where = when !== "once" && form.where === "new_task" ? "new_session" : form.where;
    return { ...form, when, where };
}

/** The form with `day` chosen, or no longer. */
export function withDay(form: ScheduleForm, day: Weekday): ScheduleForm {
    const days = form.days.includes(day)
        ? form.days.filter((one) => one !== day)
        : WEEKDAYS.filter((one) => one === day || form.days.includes(one));
    return { ...form, days };
}

/** Where a schedule running `when` can go: a new task only for a one-off. */
export function placesFor(when: When): Where[] {
    return when === "once" ? ["session", "new_session", "new_task"] : ["session", "new_session"];
}

/** Every how many hours the form says, if it is a whole number the core takes. */
function hoursOf(form: ScheduleForm): number | null {
    const hours = Number(form.hours.trim());
    const fits = form.hours.trim() !== "" && Number.isInteger(hours);
    return fits && hours >= 1 && hours <= MOST_HOURS ? hours : null;
}

/** Whether a time of day is written as the core takes it: `HH:MM`, 00:00 to 23:59. */
export function isTimeOfDay(time: string): boolean {
    const parts = /^(\d{2}):(\d{2})$/.exec(time);
    return parts !== null && Number(parts[1]) < 24 && Number(parts[2]) < 60;
}

/**
 * What is wrong with a one-off's time, as the date field holds it, at `now` (in milliseconds
 * since 1970): none, or one already past; `null` if nothing.
 */
export function oneOffProblem(field: string, now: number): string | null {
    const at = timeOfField(field);
    if (at === null) {
        return "Choose the date and time to send it at.";
    }
    return at * 1000 <= now ? "That time has passed: choose one still to come." : null;
}

/** What is wrong with when the form sends, as `formProblem` says it; `null` if nothing. */
function whenProblem(form: ScheduleForm, now: number): string | null {
    const at = timeOfField(form.at);
    switch (form.when) {
        case "once":
            return oneOffProblem(form.at, now);
        case "every":
            if (hoursOf(form) === null) {
                return `Every 1 to ${MOST_HOURS} hours, in whole hours: a week at most.`;
            }
            return at === null ? "Choose when it runs first." : null;
        case "weekdays":
            if (form.days.length === 0) {
                return "Choose at least one day.";
            }
            return isTimeOfDay(form.time) ? null : "Choose the time of day.";
        case "daily":
            return isTimeOfDay(form.time) ? null : "Choose the time of day.";
    }
}

/** What is wrong with where the form sends, as `formProblem` says it; `null` if nothing. */
function whereProblem(form: ScheduleForm, words: Words): string | null {
    const { task, repository } = words.terms;
    switch (form.where) {
        case "session":
            return form.sessionId === null ? `Choose the ${words.session} to send it to.` : null;
        case "new_session":
            return form.taskId === null ? `Choose the ${task} to start it in.` : null;
        case "new_task":
            if (form.when !== "once") {
                return (
                    `A new ${task} each run is only for a schedule that runs once: send one ` +
                    `that repeats to a ${words.session}, or to a new ${words.session} of a ${task}.`
                );
            }
            return form.projectId === null ? `Choose the ${repository} to start it in.` : null;
    }
}

/**
 * What stops the form from being saved, as the core would refuse it: no prompt, a one-off at a
 * time already past at `now` (in milliseconds since 1970), every N hours outside 1 to 168, no
 * weekday, no time of day, nowhere to go, or a new task each run for one that repeats. `null`
 * when it can be saved.
 */
export function formProblem(
    form: ScheduleForm,
    now: number,
    words: Words = wordsFor("plain"),
): string | null {
    if (form.prompt.trim() === "") {
        return `Write the ${words.terms.prompt} to send.`;
    }
    return whenProblem(form, now) ?? whereProblem(form, words);
}

/** The rule the form says; its fields are as `formProblem` lets through. */
function ruleOf(form: ScheduleForm): ScheduleRule {
    const at = timeOfField(form.at) ?? 0;
    switch (form.when) {
        case "once":
            return { kind: "once", at };
        case "every":
            return { kind: "every", hours: hoursOf(form) ?? 1, from: at };
        case "daily":
            return { kind: "daily", time: form.time };
        case "weekdays":
            return {
                kind: "weekdays",
                days: WEEKDAYS.filter((day) => form.days.includes(day)),
                time: form.time,
            };
    }
}

/** Where the form sends; its fields are as `formProblem` lets through. */
function targetOf(form: ScheduleForm): ScheduleTarget {
    switch (form.where) {
        case "session":
            return { kind: "session", session_id: form.sessionId ?? 0 };
        case "new_session":
            return { kind: "new_session", task_id: form.taskId ?? 0, start: form.start };
        case "new_task": {
            const into = { kind: "new_task" as const, project_id: form.projectId ?? 0 };
            // Put back as it was read, its kept images by name, so that changing the time or
            // the prompt loses nothing of it.
            const { start, task } = form;
            return task === null ? { ...into, start } : { ...into, start, task };
        }
    }
}

/** The schedule the form says, to save: check it with `formProblem` first. */
export function scheduleOf(form: ScheduleForm): NewSchedule {
    return { prompt: form.prompt.trim(), rule: ruleOf(form), target: targetOf(form) };
}

/** A choice in one of the editor's menus: its value, and what it says. */
export type Choice = [value: string, label: string];

/**
 * The open sessions a schedule can go to, as the editor's menu lists them: "title (repository /
 * task)", as the core names where a schedule goes. One it goes to already that is not among
 * them, such as a closed one, is listed first by `kept`, so that the menu still shows it.
 */
export function sessionChoices(
    projects: Project[],
    untitled: string,
    kept: Choice | null = null,
): Choice[] {
    const open = openTasks(projects).flatMap(({ project, task }) =>
        task.sessions.map(
            (session): Choice => [
                String(session.id),
                `${session.title || untitled} (${project.name} / ${task.name})`,
            ],
        ),
    );
    const missing = kept !== null && !open.some(([value]) => value === kept[0]);
    return missing ? [kept, ...open] : open;
}

/** The open tasks a schedule can start a session in, as "repository / task". */
export function taskChoices(projects: Project[], kept: Choice | null = null): Choice[] {
    const open = openTasks(projects).map(
        ({ project, task }): Choice => [String(task.id), `${project.name} / ${task.name}`],
    );
    const missing = kept !== null && !open.some(([value]) => value === kept[0]);
    return missing ? [kept, ...open] : open;
}

/** Where a schedule or a watch goes, as its form holds it, for the account it runs on. */
export interface StartPlace {
    where: Where;
    sessionId: number | null;
    taskId: number | null;
}

/**
 * The account what a schedule or a watch sends runs on, by name (`null`: the main account),
 * whose models its menus offer, as the core starts it (`schedules.rs`): a new task runs on the
 * account its kept setup names (`kept`), else its repository's default (`usual`, as
 * `defaultFor` reads it; the main account while it is not read); a new session of a task on
 * that task's account, as any new session there does; an existing session on its own.
 */
export function startAccount(
    projects: Project[],
    place: StartPlace,
    kept: AccountChoice | undefined,
    usual: string | null | undefined,
): string | null {
    if (place.where === "new_task") {
        return accountRunOn(kept ?? "default", usual);
    }
    const tasks = projects.flatMap((project) => project.tasks);
    if (place.where === "session") {
        const sessions = tasks.flatMap((task) => task.sessions);
        return sessions.find((session) => session.id === place.sessionId)?.account ?? null;
    }
    return tasks.find((task) => task.id === place.taskId)?.account ?? null;
}

/** The repositories a one-off can start a task in. */
export function repositoryChoices(projects: Project[], kept: Choice | null = null): Choice[] {
    const open = repositoriesOf(projects).map(
        (project): Choice => [String(project.id), project.name],
    );
    const missing = kept !== null && !open.some(([value]) => value === kept[0]);
    return missing ? [kept, ...open] : open;
}

/**
 * The choice that keeps a schedule's own target in the editor's menu, named as the core names
 * it, for when it is no longer among the open ones; `null` for a new schedule.
 */
export function keptChoice(schedule: Schedule | null, where: Where): Choice | null {
    if (schedule === null || schedule.target.kind !== where) {
        return null;
    }
    return [String(targetId(schedule.target)), schedule.where];
}

/** The id of what a schedule goes to: the session, the task or the repository. */
function targetId(target: ScheduleTarget): number {
    switch (target.kind) {
        case "session":
            return target.session_id;
        case "new_session":
            return target.task_id;
        case "new_task":
            return target.project_id;
    }
}

/**
 * What the editor is asked to open on: a schedule to change, or a new one, with the words of a
 * session's message box, or all New task holds, when Send later opened it.
 */
export interface ScheduleAsk {
    /** The schedule to change; `null` for a new one. */
    editing: Schedule | null;
    /** The session whose box the prompt was taken from, and its words, emptied once saved. */
    fromBox: { sessionId: number; text: string } | null;
    /** What New task holds, to start later as it would start now; its box emptied once saved. */
    fromNewTask: NewTaskAsk | null;
}

/**
 * What Send later in New task opens the editor on: everything the task would start with now,
 * shown as it is, with only the time left to choose.
 */
export interface NewTaskAsk {
    /** The repository by name, which New task keeps its box under, and by id. */
    project: string;
    projectId: number;
    /** The prompt as typed, with its tokens: they are forgotten once it is saved. */
    typed: string;
    /** The prompt as it is sent: pastes and quotes in full, as New task sends it. */
    prompt: string;
    /** The issue the task is for and the pull request it works on, as their chips name them. */
    issue: IssueLink | null;
    pull: PullLink | null;
    /** How each task's first session starts: the first, then one for each other agent chosen. */
    starts: SessionSetup[];
    task: TaskSetup;
    /** The images pasted into the box, which the core keeps until the run. */
    images: PastedImage[];
}

/** A new task set up as its repository's default: nothing more than its first session's setup. */
export const PLAIN_TASK: TaskSetup = {
    name: null,
    branch: null,
    environment: "default",
    issue: null,
    tracker_issue: null,
    pull: null,
    files: [],
    sessions: [],
    github: [],
    images: [],
};

/**
 * Whether a schedule's new task is set up beyond its repository's default, as New task sets one
 * up: then the editor shows what it holds, and keeps it in its repository.
 */
export function keptWhole(task: TaskSetup | null | undefined): task is TaskSetup {
    if (task === null || task === undefined) {
        return false;
    }
    const named = task.name !== null || task.branch !== null || task.environment !== "default";
    const account = (task.account ?? "default") !== "default";
    const listed = [task.files, task.sessions, task.github, task.images].some((one) => one.length);
    const tracked = (task.tracker_issue ?? null) !== null;
    const linked = task.issue !== null || tracked || task.pull !== null;
    return named || account || linked || listed;
}

/**
 * How each task New task starts begins: `first`, then one for each other agent chosen. A task on
 * an existing branch, or a pull request's, has no others: a branch is checked out once.
 */
export function newTaskStarts(
    first: SessionSetup,
    others: SessionSetup[],
    task: Pick<TaskSetup, "branch" | "pull">,
): SessionSetup[] {
    return task.branch === null && task.pull === null ? [first, ...others] : [first];
}

/**
 * The schedules Send later in New task saves, to go once at `at`, in seconds since 1970: one
 * for each task it would start, each with the same prompt, task setup and pasted images.
 */
export function newTaskSchedules(ask: NewTaskAsk, at: number): NewSchedule[] {
    const images = ask.images.map((image) => image.data);
    const kept = images.length > 0 ? { images } : {};
    return ask.starts.map(
        (start): NewSchedule => ({
            prompt: ask.prompt,
            rule: { kind: "once", at },
            target: { kind: "new_task", project_id: ask.projectId, start, task: ask.task },
            ...kept,
        }),
    );
}

/** What Send later in New task saves, as Save says it: one schedule, or how many. */
export function newTaskSaveLabel(ask: NewTaskAsk): string {
    const count = ask.starts.length;
    return count === 1 ? "Save schedule" : `Save ${count} schedules`;
}

/** Why Send later's schedules were not saved, none of them: what the core said. */
export function newTaskSaveProblem(error: unknown): string {
    const why = error instanceof Error ? error.message : String(error);
    return `Nothing was saved: ${why}`;
}

/** The calls that add and remove schedules, each answered with every schedule as it is then. */
export interface ScheduleCalls {
    list(): Promise<Schedule[]>;
    add(schedule: NewSchedule): Promise<Schedule[]>;
    remove(id: number): Promise<Schedule[]>;
}

/**
 * Saves `schedules` all or none, one after another in their order, as Send later in New task
 * saves one for each agent. Once every one is saved, `saved` is handed the schedules as the last
 * answer has them, and only then may New task's box be emptied. If one is refused, those this
 * save made are removed again, `saved` is never called, and the refusal is thrown: the box is
 * left as it is, to try again with nothing kept twice. A schedule this save made is one the
 * answer to its adding holds that the answer before did not.
 */
export async function saveAllOrNone(
    schedules: NewSchedule[],
    calls: ScheduleCalls,
    saved: (listed: Schedule[]) => Promise<void> | void,
): Promise<void> {
    let listed = await calls.list();
    const made: number[] = [];
    try {
        for (const schedule of schedules) {
            const before = new Set(listed.map((one) => one.id));
            listed = await calls.add(schedule);
            made.push(...listed.filter((one) => !before.has(one.id)).map((one) => one.id));
        }
    } catch (error) {
        for (const id of made) {
            // One that cannot be removed is still listed when the schedules are read again.
            await calls.remove(id).catch(() => undefined);
        }
        throw error;
    }
    await saved(listed);
}

/** One of the times a one-off can be set to at a click: those snoozing a session offers. */
export interface OneOffChoice {
    label: string;
    /** The time, as the date field holds it. */
    field: string;
    /** The time, as said beside its name. */
    when: string;
}

/**
 * The times a one-off can be set to at a click, as of `now`: in an hour, this evening, the next
 * morning and next Monday, by the hours the settings give the morning and the evening, as
 * snoozing a session offers them.
 */
export function oneOffChoices(now: Date, hours: SnoozeHours): OneOffChoice[] {
    return snoozeChoices(now, hours).map(({ label, at }) => ({
        label,
        field: fieldTime(at),
        when: wakeTime(at, now),
    }));
}

/** A line of what a schedule's new task is set up with, as the editor shows it. */
export type SetupLine = [what: string, value: string];

/** A number of an issue or a pull request, with its title where it is known. */
function linkSaid(number: number, link: { number: number; title: string } | null): string {
    return link?.number === number ? `#${number} ${link.title}` : `#${number}`;
}

/** The issue a new task is for, GitHub's or a tracker's, with its title where it is known. */
function issueLinkSaid(task: TaskSetup, link: IssueLink | null): string | null {
    // Left out of a setup for none, as the core writes one (`TaskSetup`).
    const tracked = task.tracker_issue ?? null;
    if (tracked === null) {
        return task.issue === null ? null : linkSaid(task.issue, link);
    }
    const said = `${trackerWords(tracked.tracker)} ${tracked.key}`;
    return link?.tracker_issue?.key === tracked.key ? `${said} ${link.title}` : said;
}

/** The environment a new task is set up in, in words. */
function environmentSaid(task: TaskSetup, words: Words): string {
    const { environment } = task;
    if (environment === "default") {
        return `The ${words.terms.repository}'s default`;
    }
    return environment === "own" ? words.ownSetup : environment.named;
}

/** The account a new task runs on, in words, where one is chosen; `null` for the default. */
function accountSaid(task: TaskSetup): string | null {
    const account = task.account ?? "default";
    if (account === "default") {
        return null;
    }
    return account === "main" ? MAIN_ACCOUNT_LABEL : account.named;
}

/**
 * What a schedule's new task is set up with beyond its first session, line by line: its
 * environment, the account it runs on where one is chosen, its branch, the issue it is for,
 * the pull request it works on, and how many
 * pasted images it keeps, as the editor shows them. The titles of the issue and the pull
 * request where `links` holds them; its files are shown apart, as chips.
 */
export function taskSetupLines(
    task: TaskSetup,
    words: Words,
    links: { issue: IssueLink | null; pull: PullLink | null } = { issue: null, pull: null },
): SetupLine[] {
    const { branch, pullRequest } = words.terms;
    const account = accountSaid(task);
    const issue = issueLinkSaid(task, links.issue);
    const lines: (SetupLine | null)[] = [
        [capitalized(words.environment), environmentSaid(task, words)],
        account === null ? null : ["Account", account],
        task.branch === null ? null : [capitalized(branch), task.branch],
        issue === null ? null : ["Issue", issue],
        task.pull === null ? null : [capitalized(pullRequest), linkSaid(task.pull, links.pull)],
        task.images.length === 0 ? null : ["Pasted images", String(task.images.length)],
    ];
    return lines.filter((line) => line !== null);
}

/**
 * How the window names what a session starts on, handed to `newTaskLines`: an agent and its
 * model, as an added agent is named, and each mode.
 */
export interface StartsNamed {
    agent(start: SessionSetup): string;
    modes: Record<Supervision, string>;
}

/** The agents each task's first session runs on, in a line: each a task of its own if several. */
function agentsSaid(starts: SessionSetup[], named: StartsNamed, words: Words): string {
    const said = starts.map((start) => named.agent(start)).join(" · ");
    return starts.length > 1 ? `${said} (a ${words.terms.task} each)` : said;
}

/**
 * What Send later in New task starts, line by line, as its editor shows it: the repository, the
 * agents, the mode (the one the role holds on the first agent, by `roleHolds` with the Role
 * `defaults`, where it holds one), the role, then what the task is set up with
 * (`taskSetupLines`). The mode is the first agent's alone, as New task's menu shows it: a task
 * on another agent may start in another, such as plan mode on Codex where it says Auto.
 */
export function newTaskLines(
    ask: NewTaskAsk,
    named: StartsNamed,
    roles: RoleInfo[],
    defaults: Record<string, RoleDefault> | undefined,
    words: Words,
): SetupLine[] {
    const first = ask.starts[0];
    const role = first?.role ?? null;
    const held = roleHolds(role, roles, defaults, first?.agent ?? CLAUDE);
    const mode = held ?? first?.supervision ?? "auto";
    const { agent, agents, repository } = words.terms;
    const lines: (SetupLine | null)[] = [
        [capitalized(repository), ask.project],
        [capitalized(ask.starts.length > 1 ? agents : agent), agentsSaid(ask.starts, named, words)],
        ["Mode", named.modes[mode]],
        role === null ? null : ["Role", words.role(role)],
    ];
    const links = { issue: ask.issue, pull: ask.pull };
    return [...lines.filter((line) => line !== null), ...taskSetupLines(ask.task, words, links)];
}
