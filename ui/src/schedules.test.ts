import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import { CLAUDE_MODELS, plainAgent, WORK_MODELS } from "./api/mockAgents";
import type {
    AgentInfo,
    PausedKind,
    RoleDefault,
    RoleInfo,
    RunKind,
    Schedule,
    SessionSetup,
    TaskSetup,
} from "./api/types";
import { modelChoices } from "./models";
import {
    clockOf,
    dayAndTime,
    formOf,
    formProblem,
    inListOrder,
    keptChoice,
    keptWhole,
    lastSaid,
    missedSaid,
    type NewTaskAsk,
    newForm,
    newTaskLines,
    newTaskSaveLabel,
    newTaskSaveProblem,
    newTaskSchedules,
    newTaskStarts,
    nextFullHour,
    nextSaid,
    oneOffChoices,
    oneOffProblem,
    PLAIN_TASK,
    pausable,
    placeFor,
    placesFor,
    repositoryChoices,
    ruleSaid,
    runTone,
    type ScheduleCalls,
    type ScheduleForm,
    saveAllOrNone,
    scheduledSaid,
    scheduleOf,
    sessionChoices,
    sessionToReopen,
    startAccount,
    taskChoices,
    taskSetupLines,
    timesSaid,
    whenSaid,
    whyPaused,
    withDay,
    withWhen,
} from "./schedules";
import { fieldTime, snoozeChoices } from "./snooze";
import { wordsFor } from "./wording";

// Noon on Saturday 28 November 2026, in the time zone the tests run in.
const NOW = new Date(2026, 10, 28, 12, 0);
const at = (...parts: [number, number, number, number, number]) =>
    Math.floor(new Date(...parts).getTime() / 1000);
const START: SessionSetup = { agent: null, model: null, supervision: "auto", effort: null };
const PLACE = { where: "session" as const, sessionId: 7, taskId: 3, projectId: 1 };

function schedule(change: Partial<Schedule>): Schedule {
    return {
        id: 1,
        prompt: "Check the dependencies",
        rule: { kind: "daily", time: "09:00" },
        target: { kind: "session", session_id: 7 },
        where: "Fix login (demo / one)",
        target_parts: { session_title: "Fix login", repository: "demo", task: "one" },
        next_at: null,
        paused: null,
        paused_kind: null,
        last_at: null,
        last: null,
        last_kind: null,
        last_session: null,
        missed: 0,
        created_at: at(2026, 10, 1, 9, 0),
        ...change,
    };
}

const form = (change: Partial<ScheduleForm> = {}): ScheduleForm => ({
    ...newForm(NOW, PLACE, START, "Run the flaky tests"),
    ...change,
});

describe("times in words", () => {
    it("writes a time of day with two digits each", () => {
        expect(clockOf(at(2026, 10, 28, 9, 5))).toBe("09:05");
    });

    it("writes a day and a time, with the year only when it is another", () => {
        expect(dayAndTime(at(2026, 11, 1, 9, 0), NOW)).toBe("Tue 1 Dec 09:00");
        expect(dayAndTime(at(2027, 0, 4, 9, 0), NOW)).toBe("Mon 4 Jan 2027 09:00");
    });

    it("says today, tomorrow and yesterday near now, and the day further off", () => {
        expect(whenSaid(at(2026, 10, 28, 18, 0), NOW)).toBe("today 18:00");
        expect(whenSaid(at(2026, 10, 29, 9, 0), NOW)).toBe("tomorrow 09:00");
        expect(whenSaid(at(2026, 10, 27, 9, 0), NOW)).toBe("yesterday 09:00");
        expect(whenSaid(at(2026, 11, 1, 9, 0), NOW)).toBe("Tue 1 Dec 09:00");
    });
});

describe("ruleSaid", () => {
    it("says each kind of rule", () => {
        expect(ruleSaid({ kind: "once", at: at(2026, 11, 1, 9, 0) }, NOW)).toBe(
            "Once, Tue 1 Dec 09:00",
        );
        expect(ruleSaid({ kind: "every", hours: 6, from: 0 }, NOW)).toBe("Every 6 hours");
        expect(ruleSaid({ kind: "every", hours: 1, from: 0 }, NOW)).toBe("Every hour");
        expect(ruleSaid({ kind: "daily", time: "09:00" }, NOW)).toBe("Daily at 09:00");
    });

    it("lists the weekdays in the week's order, whatever order they were chosen in", () => {
        const rule = {
            kind: "weekdays" as const,
            days: ["wed" as const, "mon" as const],
            time: "09:00",
        };
        expect(ruleSaid(rule, NOW)).toBe("Mon, Wed at 09:00");
    });

    it("says weekdays only for exactly Monday to Friday", () => {
        const workweek = ["fri", "mon", "thu", "tue", "wed"] as const;
        const rule = { kind: "weekdays" as const, days: [...workweek], time: "09:00" };
        expect(ruleSaid(rule, NOW)).toBe("Weekdays at 09:00");
        const weekend = { ...rule, days: [...workweek, "sat" as const] };
        expect(ruleSaid(weekend, NOW)).toBe("Mon, Tue, Wed, Thu, Fri, Sat at 09:00");
    });
});

describe("a schedule's row", () => {
    it("says when it runs next, that it is paused, or that a one-off went", () => {
        expect(nextSaid(schedule({ next_at: at(2026, 10, 29, 9, 0) }), NOW)).toBe(
            "Next tomorrow 09:00",
        );
        expect(nextSaid(schedule({ paused: "Its session is closed" }), NOW)).toBe("Paused");
        const once = schedule({ rule: { kind: "once", at: at(2026, 10, 27, 9, 0) } });
        expect(nextSaid(once, NOW)).toBe("Not again: it ran once");
    });

    it("says when it runs and when next on one line", () => {
        const daily = schedule({ rule: { kind: "daily", time: "18:00" }, paused: "Paused by you" });
        expect(timesSaid(daily, NOW)).toBe("Daily at 18:00 · Paused");
    });

    it("says how the last run went, and nothing before the first", () => {
        expect(lastSaid(schedule({}), NOW)).toBeNull();
        const ran = schedule({ last_at: at(2026, 10, 28, 9, 0), last: "Queued behind a turn" });
        expect(lastSaid(ran, NOW)).toBe("Last today 09:00: Queued behind a turn");
    });

    it("offers Pause or Resume, but not for a one-off that went", () => {
        expect(pausable(schedule({ next_at: 100 }))).toBe(true);
        expect(pausable(schedule({ paused: "Paused by you" }))).toBe(true);
        expect(pausable(schedule({ rule: { kind: "once", at: 100 } }))).toBe(false);
    });

    it("counts missed runs, and says nothing of none", () => {
        expect(missedSaid(0)).toBeNull();
        expect(missedSaid(1)).toBe("Missed 1 run");
        expect(missedSaid(3)).toBe("Missed 3 runs");
    });

    it("lists the next to run first, and those that will not run last", () => {
        const later = schedule({ id: 1, next_at: 200 });
        const sooner = schedule({ id: 2, next_at: 100 });
        const paused = schedule({ id: 3, next_at: null });
        expect(inListOrder([paused, later, sooner]).map((one) => one.id)).toEqual([2, 1, 3]);
    });
});

describe("what the core says as kinds", () => {
    it("colours a run by how it went, and nothing before the first or of a newer kind", () => {
        const tones: [RunKind, string | undefined][] = [
            ["sent", "moss"],
            ["started_session", "moss"],
            ["started_task", "moss"],
            ["queued", "busy"],
            ["skipped", "sand"],
            ["missed", "sand"],
            ["passed_over", "sand"],
            ["no_room", "sand"],
            ["not_sent", "clay"],
            ["failed", "clay"],
            ["other", undefined],
        ];
        for (const [kind, tone] of tones) {
            expect(runTone(kind), kind).toBe(tone);
        }
        expect(runTone(null)).toBeUndefined();
    });

    it("says a pause in the core's own words in the plain style", () => {
        const plain = wordsFor("plain");
        const said: [PausedKind, string][] = [
            ["by_you", "Paused by you"],
            ["session_closed", "Its session is closed"],
            ["session_gone", "Its session is gone"],
            ["task_removed", "Its task was removed"],
            ["repository_gone", "Its repository is gone"],
        ];
        for (const [kind, why] of said) {
            expect(whyPaused(kind, why, plain)).toBe(why);
        }
    });

    it("says a pause in the user's style, and the core's words where they say more", () => {
        const colony = wordsFor("colony");
        expect(whyPaused("session_closed", "Its session is closed", colony)).toBe(
            "Its spawn is closed",
        );
        expect(whyPaused("task_removed", "Its task was removed", colony)).toBe(
            "Its brood was removed",
        );
        expect(whyPaused("repository_gone", "Its repository is gone", colony)).toBe(
            "Its colony is gone",
        );
        // What stopped a start, and how many runs a limit allows, are in the words alone.
        const failed = "It could not start its session: no agent `ghost`";
        expect(whyPaused("start_failed", failed, colony)).toBe(failed);
        const limit = "It reached its limit of 3 runs an hour";
        expect(whyPaused("at_limit", limit, colony)).toBe(limit);
        expect(whyPaused("other", "Asleep", colony)).toBe("Asleep");
        expect(whyPaused(null, "Its session is closed", colony)).toBe("Its session is closed");
    });

    it("offers to reopen only the session whose closing paused it", () => {
        const closed = schedule({ paused: "Its session is closed", paused_kind: "session_closed" });
        expect(sessionToReopen(closed)).toBe(7);
        const byYou = schedule({ paused: "Paused by you", paused_kind: "by_you" });
        expect(sessionToReopen(byYou)).toBeNull();
        expect(sessionToReopen(schedule({}))).toBeNull();
        const newSession = schedule({
            paused: "Its session is closed",
            paused_kind: "session_closed",
            target: { kind: "new_session", task_id: 3, start: START },
        });
        expect(sessionToReopen(newSession)).toBeNull();
    });
});

describe("scheduledSaid", () => {
    it("says a message came from a schedule", () => {
        const scheduled = { schedule: 1, due: at(2026, 10, 28, 9, 0), late: false };
        expect(scheduledSaid(scheduled, NOW)).toBe("Sent by a schedule");
    });

    it("says when a late one was due: the time alone today, with its day before", () => {
        const today = { schedule: 1, due: at(2026, 10, 28, 9, 0), late: true };
        expect(scheduledSaid(today, NOW)).toBe("Sent by a schedule, late: it was due at 09:00");
        const before = { ...today, due: at(2026, 10, 27, 9, 0) };
        expect(scheduledSaid(before, NOW)).toBe(
            "Sent by a schedule, late: it was due at Fri 27 Nov, 09:00",
        );
        expect(scheduledSaid(today, NOW, "From a schedule")).toBe(
            "From a schedule, late: it was due at 09:00",
        );
    });
});

describe("the editor's form", () => {
    it("starts a one-off on the next full hour at least a quarter of an hour away", () => {
        expect(nextFullHour(NOW)).toBe(at(2026, 10, 28, 13, 0));
        expect(nextFullHour(new Date(2026, 10, 28, 12, 50))).toBe(at(2026, 10, 28, 14, 0));
        expect(form().at).toBe(fieldTime(at(2026, 10, 28, 13, 0)));
    });

    it("builds each kind of rule from the form", () => {
        const once = scheduleOf(form({ at: "2026-12-01T09:00" }));
        expect(once.rule).toEqual({ kind: "once", at: at(2026, 11, 1, 9, 0) });
        const every = scheduleOf(form({ when: "every", hours: " 6 ", at: "2026-12-01T09:00" }));
        expect(every.rule).toEqual({ kind: "every", hours: 6, from: at(2026, 11, 1, 9, 0) });
        expect(scheduleOf(form({ when: "daily", time: "08:30" })).rule).toEqual({
            kind: "daily",
            time: "08:30",
        });
        const weekdays = scheduleOf(form({ when: "weekdays", days: ["fri", "mon"] }));
        expect(weekdays.rule).toEqual({ kind: "weekdays", days: ["mon", "fri"], time: "09:00" });
    });

    it("builds each kind of target, and trims the prompt", () => {
        const into = scheduleOf(form({ prompt: "  Go on \n" }));
        expect(into.prompt).toBe("Go on");
        expect(into.target).toEqual({ kind: "session", session_id: 7 });
        expect(scheduleOf(form({ where: "new_session" })).target).toEqual({
            kind: "new_session",
            task_id: 3,
            start: START,
        });
        expect(scheduleOf(form({ where: "new_task" })).target).toEqual({
            kind: "new_task",
            project_id: 1,
            start: START,
        });
    });

    it("reads a schedule back into the form it was made from", () => {
        const made = form({ when: "weekdays", days: ["mon", "wed"], time: "07:15" });
        const back = formOf(scheduleOf(made), newForm(NOW, PLACE, START));
        expect(back).toEqual(made);
    });

    it("sends a schedule that comes to repeat to a new session, never a new task", () => {
        const one = form({ where: "new_task" });
        expect(withWhen(one, "daily").where).toBe("new_session");
        expect(withWhen(form(), "daily").where).toBe("session");
        expect(withWhen(withWhen(one, "daily"), "once").where).toBe("new_session");
        expect(placesFor("once")).toContain("new_task");
        expect(placesFor("every")).not.toContain("new_task");
    });

    it("toggles a day, keeping the week's order", () => {
        const days = withDay(withDay(form({ days: ["fri"] }), "mon"), "fri").days;
        expect(days).toEqual(["mon"]);
        expect(withDay(form({ days: ["fri"] }), "mon").days).toEqual(["mon", "fri"]);
    });
});

describe("formProblem", () => {
    const now = NOW.getTime();
    const words = wordsFor("plain");

    it("lets a complete form through", () => {
        expect(formProblem(form(), now, words)).toBeNull();
    });

    it("refuses an empty prompt", () => {
        expect(formProblem(form({ prompt: "  " }), now, words)).toBe("Write the prompt to send.");
    });

    it("refuses a one-off at a time already past, or none", () => {
        expect(formProblem(form({ at: "2026-11-28T11:00" }), now, words)).toMatch(/has passed/);
        expect(formProblem(form({ at: "" }), now, words)).toMatch(/Choose the date/);
    });

    it("takes every 1 to 168 whole hours, and nothing else", () => {
        const every = (hours: string) => formProblem(form({ when: "every", hours }), now, words);
        expect(every("1")).toBeNull();
        expect(every("168")).toBeNull();
        for (const hours of ["0", "169", "2.5", "", "six"]) {
            expect(every(hours)).toMatch(/1 to 168/);
        }
    });

    it("refuses weekdays with none chosen, and a time of day that is not one", () => {
        expect(formProblem(form({ when: "weekdays", days: [] }), now, words)).toBe(
            "Choose at least one day.",
        );
        expect(formProblem(form({ when: "daily", time: "25:00" }), now, words)).toBe(
            "Choose the time of day.",
        );
    });

    it("refuses a new task each run for a schedule that repeats", () => {
        const repeating = form({ when: "daily", where: "new_task" });
        expect(formProblem(repeating, now, words)).toMatch(/only for a schedule that runs once/);
        expect(formProblem(form({ where: "new_task" }), now, words)).toBeNull();
    });

    it("refuses nowhere to go", () => {
        expect(formProblem(form({ sessionId: null }), now, words)).toMatch(/session to send/);
        const task = form({ where: "new_session", taskId: null });
        expect(formProblem(task, now, words)).toMatch(/task to start/);
        const repository = form({ where: "new_task", projectId: null });
        expect(formProblem(repository, now, words)).toMatch(/repository to start/);
    });
});

describe("where a schedule goes", () => {
    const projects = sampleProjects();
    const repositories = projects.filter((project) => !project.chats);
    const firstRepository = repositories[0];
    const home = repositories.find((project) => project.tasks.some((t) => t.sessions.length > 0));
    const task = home?.tasks.find((one) => one.sessions.length > 0);
    const session = task?.sessions[0];

    it("goes to the session on screen, in its task and repository", () => {
        expect(session).toBeDefined();
        const place = placeFor(projects, session?.id ?? null);
        expect(place).toEqual({
            where: "session",
            sessionId: session?.id,
            taskId: task?.id,
            projectId: home?.id,
        });
    });

    it("goes to a new session of the first task with none on screen", () => {
        const place = placeFor(projects, null);
        expect(place.where).toBe("new_session");
        expect(place.projectId).toBe(firstRepository?.id);
    });

    it("lists open sessions by title, repository and task, keeping a closed one it had", () => {
        const choices = sessionChoices(projects, "New session");
        const label = `${session?.title} (${home?.name} / ${task?.name})`;
        expect(choices).toContainEqual([String(session?.id), label]);
        const kept = sessionChoices(projects, "New session", ["9999", "Gone (demo / one)"]);
        expect(kept[0]).toEqual(["9999", "Gone (demo / one)"]);
        const again = sessionChoices(projects, "New session", choices[0] ?? null);
        expect(again).toEqual(choices);
    });

    it("lists tasks and repositories, never the chats as a repository", () => {
        expect(taskChoices(projects)).toContainEqual([
            String(task?.id),
            `${home?.name} / ${task?.name}`,
        ]);
        const names = repositoryChoices(projects).map(([, name]) => name);
        expect(names).toEqual(repositories.map((project) => project.name));
    });

    it("keeps a schedule's own target in its menu by the core's name for it", () => {
        const into = schedule({ target: { kind: "new_session", task_id: 4, start: START } });
        expect(keptChoice(into, "new_session")).toEqual(["4", "Fix login (demo / one)"]);
        expect(keptChoice(into, "session")).toBeNull();
        expect(keptChoice(null, "session")).toBeNull();
    });
});

describe("Send later in New task", () => {
    const words = wordsFor("plain");
    const ROLE: SessionSetup = { ...START, role: "reviewer" };
    const CODEX: SessionSetup = {
        ...START,
        agent: "codex",
        model: "gpt-6.2-sol",
        role: "reviewer",
    };
    const task = (change: Partial<TaskSetup> = {}): TaskSetup => ({ ...PLAIN_TASK, ...change });
    const IMAGE = { key: 1, format: "png" as const, data: "iVBORw0KGgo=" };
    const ask = (change: Partial<NewTaskAsk> = {}): NewTaskAsk => ({
        project: "storefront",
        projectId: 1,
        typed: "Fix the [#142 VAT column] export",
        prompt: "Fix the [#142 VAT column] export",
        issue: { number: 142, tracker_issue: null, title: "VAT column", prompt: "" },
        pull: null,
        starts: [ROLE, CODEX],
        task: task({ issue: 142, environment: { named: "staging" }, files: ["/a/b.ts"] }),
        images: [IMAGE],
        ...change,
    });
    const named = {
        agent: (start: SessionSetup) =>
            start.agent === null ? "Claude Code" : `Codex, ${start.model ?? ""}`,
        modes: {
            ask: "Ask before commands",
            auto: "Auto mode",
            bypass: "Never ask",
            plan: "Plan mode",
        },
    };
    const reviewer: RoleInfo = {
        name: "reviewer",
        description: "reads and reviews",
        supervision: "plan",
        approved_supervision: null,
        changes_files: false,
        starts: [],
        child: null,
    };

    it("starts the other agents only on a new branch of the task's own", () => {
        expect(newTaskStarts(ROLE, [CODEX], task())).toEqual([ROLE, CODEX]);
        expect(newTaskStarts(ROLE, [CODEX], task({ branch: "feature/vat" }))).toEqual([ROLE]);
        expect(newTaskStarts(ROLE, [CODEX], task({ pull: 433 }))).toEqual([ROLE]);
    });

    it("makes a one-off into a new task for each agent, the same in all but the agent", () => {
        const when = at(2026, 10, 29, 9, 0);
        const made = newTaskSchedules(ask(), when);
        expect(made).toHaveLength(2);
        expect(made.map((one) => one.target.kind === "new_task" && one.target.start)).toEqual([
            ROLE,
            CODEX,
        ]);
        for (const one of made) {
            expect(one.prompt).toBe("Fix the [#142 VAT column] export");
            expect(one.rule).toEqual({ kind: "once", at: when });
            expect(one.target).toMatchObject({ kind: "new_task", project_id: 1, task: ask().task });
            expect(one.images).toEqual(["iVBORw0KGgo="]);
        }
        const none = newTaskSchedules(ask({ images: [], starts: [ROLE] }), when);
        expect(none).toHaveLength(1);
        expect(none[0]).not.toHaveProperty("images");
    });

    it("says how many schedules Save saves, and that none was when one is refused", () => {
        expect(newTaskSaveLabel(ask({ starts: [ROLE] }))).toBe("Save schedule");
        expect(newTaskSaveLabel(ask())).toBe("Save 2 schedules");
        expect(newTaskSaveProblem(new Error("no such environment"))).toBe(
            "Nothing was saved: no such environment",
        );
        expect(newTaskSaveProblem("gone")).toBe("Nothing was saved: gone");
    });

    /**
     * Schedule calls kept in memory, as the core answers them, the `refused`-th add (counted
     * from 1) refused; with every call made, in order.
     */
    function calls(refused: number | null = null) {
        let listed: Schedule[] = [schedule({ id: 7 })];
        let added = 0;
        const made: string[] = [];
        const said: ScheduleCalls = {
            list: async () => listed,
            add: async (one) => {
                added += 1;
                if (added === refused) {
                    made.push(`refused ${added}`);
                    throw new Error("no such environment");
                }
                const id = 100 + added;
                made.push(`add ${id}`);
                listed = [...listed, schedule({ ...one, id })];
                return listed;
            },
            remove: async (id) => {
                made.push(`remove ${id}`);
                listed = listed.filter((one) => one.id !== id);
                return listed;
            },
        };
        return { said, made, listed: () => listed.map((one) => one.id) };
    }

    it("saves every schedule, in order, and only then hands the list on", async () => {
        const { said, made, listed } = calls();
        const handed: number[][] = [];
        const three = newTaskSchedules(
            ask({ starts: [ROLE, CODEX, START] }),
            at(2026, 10, 29, 9, 0),
        );
        await saveAllOrNone(three, said, (all) => {
            handed.push(all.map((one) => one.id));
        });
        expect(made).toEqual(["add 101", "add 102", "add 103"]);
        expect(handed).toEqual([[7, 101, 102, 103]]);
        expect(listed()).toEqual([7, 101, 102, 103]);
    });

    it("removes what it saved when one is refused, and hands nothing on, so nothing is emptied", async () => {
        const { said, made, listed } = calls(2);
        let emptied = false;
        const three = newTaskSchedules(
            ask({ starts: [ROLE, CODEX, START] }),
            at(2026, 10, 29, 9, 0),
        );
        const saving = saveAllOrNone(three, said, () => {
            emptied = true;
        });
        await expect(saving).rejects.toThrow("no such environment");
        expect(made).toEqual(["add 101", "refused 2", "remove 101"]);
        expect(listed()).toEqual([7]);
        expect(emptied).toBe(false);
    });

    it("removes nothing when the first is refused, and still throws when a removal fails", async () => {
        const first = calls(1);
        const one = newTaskSchedules(ask({ starts: [ROLE] }), at(2026, 10, 29, 9, 0));
        await expect(saveAllOrNone(one, first.said, () => undefined)).rejects.toThrow("no such");
        expect(first.made).toEqual(["refused 1"]);
        const stuck = calls(2);
        stuck.said.remove = async () => {
            throw new Error("busy");
        };
        const two = newTaskSchedules(ask(), at(2026, 10, 29, 9, 0));
        await expect(saveAllOrNone(two, stuck.said, () => undefined)).rejects.toThrow(
            "no such environment",
        );
    });

    it("tells a task set up beyond its repository's default", () => {
        expect(keptWhole(undefined)).toBe(false);
        expect(keptWhole(null)).toBe(false);
        expect(keptWhole(task())).toBe(false);
        expect(keptWhole(task({ environment: "own" }))).toBe(true);
        expect(keptWhole(task({ issue: 7 }))).toBe(true);
        expect(keptWhole(task({ images: ["pasted-1.png"] }))).toBe(true);
        expect(keptWhole(task({ name: "feature-vat", branch: "feature/vat" }))).toBe(true);
        // An account chosen is kept; the default, written or left out, is not.
        expect(keptWhole(task({ account: { named: "work" } }))).toBe(true);
        expect(keptWhole(task({ account: "main" }))).toBe(true);
        expect(keptWhole(task({ account: "default" }))).toBe(false);
        // A tracker's issue is kept too.
        const linear = { tracker: "linear", key: "BON-12" } as const;
        expect(keptWhole(task({ tracker_issue: linear }))).toBe(true);
    });

    it("reads a setup the core wrote for no tracker issue, which leaves the key out", () => {
        const { tracker_issue: _, ...written } = task({ issue: 142 });
        expect(written).not.toHaveProperty("tracker_issue");
        expect(keptWhole(written)).toBe(true);
        const { tracker_issue: _none, ...plain } = task();
        expect(keptWhole(plain)).toBe(false);
        expect(taskSetupLines(written, words)).toEqual([
            ["Environment", "The repository's default"],
            ["Issue", "#142"],
        ]);
        expect(taskSetupLines(plain, words)).toEqual([["Environment", "The repository's default"]]);
    });

    it("keeps a new task's setup through the editor, its images by name", () => {
        const kept = task({ issue: 142, images: ["pasted-1.png"] });
        const made = form({ where: "new_task", task: kept });
        expect(scheduleOf(made).target).toEqual({
            kind: "new_task",
            project_id: 1,
            start: START,
            task: kept,
        });
        expect(formOf(scheduleOf(made), newForm(NOW, PLACE, START))).toEqual(made);
        expect(scheduleOf(form({ where: "new_task" })).target).not.toHaveProperty("task");
    });

    it("shows what the task is set up with, line by line", () => {
        const issue = { number: 142, tracker_issue: null, title: "VAT column", prompt: "" };
        const links = { issue, pull: null };
        expect(taskSetupLines(task({ issue: 142, branch: "feature/vat" }), words, links)).toEqual([
            ["Environment", "The repository's default"],
            ["Branch", "feature/vat"],
            ["Issue", "#142 VAT column"],
        ]);
        const linear = { tracker: "linear", key: "BON-12" } as const;
        const tracked = { issue: { ...issue, number: 12, tracker_issue: linear }, pull: null };
        expect(taskSetupLines(task({ tracker_issue: linear }), words, tracked)[1]).toEqual([
            "Issue",
            "Linear BON-12 VAT column",
        ]);
        expect(taskSetupLines(task({ tracker_issue: linear }), words)[1]).toEqual([
            "Issue",
            "Linear BON-12",
        ]);
        const kept = task({ environment: { named: "staging" }, pull: 433, images: ["a", "b"] });
        expect(taskSetupLines(kept, words)).toEqual([
            ["Environment", "staging"],
            ["Pull request", "#433"],
            ["Pasted images", "2"],
        ]);
        expect(taskSetupLines(task({ environment: "own" }), words)[0]).toEqual([
            "Environment",
            "Repository's own setup",
        ]);
        // The account only where one is chosen.
        const onWork = task({ account: { named: "work" } });
        expect(taskSetupLines(onWork, words)[1]).toEqual(["Account", "work"]);
        expect(taskSetupLines(task({ account: "main" }), words)[1]).toEqual([
            "Account",
            "Main account",
        ]);
        expect(taskSetupLines(task({ account: "default" }), words)).toHaveLength(1);
    });

    it("shows the repository, each agent, the mode the role holds and the role", () => {
        expect(newTaskLines(ask(), named, [reviewer], undefined, words).slice(0, 5)).toEqual([
            ["Repository", "storefront"],
            ["Agents", "Claude Code · Codex, gpt-6.2-sol (a task each)"],
            ["Mode", "Plan mode"],
            ["Role", "Reviewer"],
            ["Environment", "staging"],
        ]);
        const alone = newTaskLines(ask({ starts: [START] }), named, [], undefined, words);
        expect(alone.slice(1, 3)).toEqual([
            ["Agent", "Claude Code"],
            ["Mode", "Auto mode"],
        ]);
    });

    it("shows Auto where the role holds it on Claude Code, and plan mode elsewhere", () => {
        const auto: RoleInfo = { ...reviewer, supervision: "auto" };
        const mode = (change: Partial<NewTaskAsk>, defaults?: Record<string, RoleDefault>) =>
            newTaskLines(ask(change), named, [auto], defaults, words)[2];
        const asked = { ...ROLE, supervision: "ask" as const };
        expect(mode({ starts: [asked] })).toEqual(["Mode", "Auto mode"]);
        expect(mode({ starts: [CODEX, ROLE] })).toEqual(["Mode", "Plan mode"]);
        const held = { reviewer: { supervision: "plan" as const } };
        expect(mode({ starts: [asked] }, held)).toEqual(["Mode", "Plan mode"]);
    });

    it("offers a one-off the times snoozing offers, as the date field holds them", () => {
        const hours = { morning: 9, evening: 18 };
        const choices = oneOffChoices(NOW, hours);
        expect(choices.map((choice) => choice.label)).toEqual(
            snoozeChoices(NOW, hours).map((choice) => choice.label),
        );
        expect(choices[0]).toEqual({
            label: "In 1 hour",
            field: "2026-11-28T13:00",
            when: expect.any(String),
        });
        expect(choices.find((one) => one.label === "Tomorrow morning")?.field).toBe(
            "2026-11-29T09:00",
        );
    });

    it("refuses a one-off's time that has passed, or none", () => {
        const now = NOW.getTime();
        expect(oneOffProblem("2026-11-28T13:00", now)).toBeNull();
        expect(oneOffProblem("2026-11-28T11:00", now)).toMatch(/has passed/);
        expect(oneOffProblem("", now)).toMatch(/Choose the date/);
    });
});

describe("the account a schedule or a watch runs on", () => {
    // In the sample, storefront's invoice-export (task 2, sessions 3 and 8) runs on work.
    const projects = sampleProjects();
    const newTask = { where: "new_task" as const, sessionId: null, taskId: null };
    const claude: AgentInfo = {
        ...plainAgent("claude", "Claude Code", [], null),
        models: CLAUDE_MODELS.models,
        model_default: CLAUDE_MODELS.default,
        account_models: { work: WORK_MODELS },
    };

    it("is a new task's kept account, else its repository's default", () => {
        expect(startAccount(projects, newTask, { named: "work" }, null)).toBe("work");
        expect(startAccount(projects, newTask, "main", "work")).toBeNull();
        expect(startAccount(projects, newTask, "default", "work")).toBe("work");
        // One kept before there were accounts, or a new schedule, chooses none.
        expect(startAccount(projects, newTask, undefined, "work")).toBe("work");
        // The main account's while the default is not read.
        expect(startAccount(projects, newTask, undefined, undefined)).toBeNull();
    });

    it("is the task's own for a new session of it, and a session's own", () => {
        const into = (taskId: number) => ({
            where: "new_session" as const,
            sessionId: null,
            taskId,
        });
        expect(startAccount(projects, into(2), undefined, null)).toBe("work");
        expect(startAccount(projects, into(1), { named: "work" }, "work")).toBeNull();
        const session = { where: "session" as const, sessionId: 8, taskId: null };
        expect(startAccount(projects, session, undefined, null)).toBe("work");
        expect(startAccount(projects, { ...session, sessionId: 999 }, undefined, null)).toBeNull();
    });

    it("offers the models of that account", () => {
        const listed = (account: string | null) =>
            modelChoices(claude, account).map((choice) => choice.label);
        const onWork = startAccount(projects, newTask, undefined, "work");
        expect(listed(onWork)).toEqual([
            "Default model",
            "Sonnet 5.5",
            "Haiku 5.5",
            "Sonnet 5",
            "Haiku 4.5",
        ]);
        const onMain = startAccount(projects, newTask, "main", "work");
        expect(listed(onMain)).toContain("Fable 5.1");
        expect(listed(onWork)).not.toContain("Fable 5.1");
    });
});
