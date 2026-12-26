import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import { addSampleGroup, type GroupHost } from "./api/mockGroups";
import { pullFixRecorded } from "./api/mockPullFixes";
import type { Project, PullFix, PullFixes, Session, SessionEvent } from "./api/types";
import { membersOf } from "./groups";
import { pullFixesSaid, pullFixSaid, pullNewsHeard, pullNewsTasks, timesSaid } from "./pullFixes";
import { wordsFor } from "./wording";

const fix = (counts: Partial<PullFix> = {}): PullFix => ({
    number: 142,
    url: "https://github.com/o/r/pull/142",
    checks: 0,
    conflicts: false,
    remarks: 0,
    ...counts,
});

const NOW = 1_800_000_000;

const stands = (fixes: Partial<PullFixes> = {}): PullFixes => ({
    paused: false,
    per_hour: 3,
    sent_last_hour: 0,
    last_sent_at: null,
    ...fixes,
});

describe("timesSaid", () => {
    it("says once and twice in words, more as a number", () => {
        expect([1, 2, 3, 20].map(timesSaid)).toEqual(["once", "twice", "3 times", "20 times"]);
    });
});

describe("pullFixSaid", () => {
    it("says what the news held, in counts only", () => {
        expect(pullFixSaid(fix({ checks: 2 }))).toBe(
            "Sent by Swarmed: 2 failed checks on pull request #142",
        );
        expect(pullFixSaid(fix({ checks: 1, conflicts: true, remarks: 3 }))).toBe(
            "Sent by Swarmed: 1 failed check, a conflict with its base and 3 reviews and comments on pull request #142",
        );
        expect(pullFixSaid(fix({ conflicts: true, remarks: 1 }))).toBe(
            "Sent by Swarmed: a conflict with its base and 1 review or comment on pull request #142",
        );
        expect(pullFixSaid(fix({ remarks: 1 }), "From Swarmed")).toBe(
            "From Swarmed: 1 review or comment on pull request #142",
        );
    });

    it("says in plain words what the core records, for every mix of parts", () => {
        for (const checks of [0, 1, 2]) {
            for (const conflicts of [false, true]) {
                for (const remarks of [0, 1, 3]) {
                    const news = fix({ checks, conflicts, remarks });
                    if (checks + remarks > 0 || conflicts) {
                        expect(pullFixSaid(news)).toBe(pullFixRecorded(news));
                    }
                }
            }
        }
        expect(pullFixRecorded(fix({ checks: 2, conflicts: true, remarks: 3 }))).toBe(
            "Sent by Swarmed: 2 failed checks, a conflict with its base and 3 reviews and comments on pull request #142",
        );
        expect(pullFixRecorded(fix({ checks: 1, remarks: 1 }))).toBe(
            "Sent by Swarmed: 1 failed check and 1 review or comment on pull request #142",
        );
    });

    it("says it was news even with nothing counted, in the style's words", () => {
        expect(pullFixSaid(fix(), "Sent by Swarmed", wordsFor("colony"))).toBe(
            "Sent by Swarmed: news of offering #142",
        );
    });
});

describe("pullFixesSaid", () => {
    it("says news goes unasked, at the setting's cap while nothing is kept", () => {
        expect(pullFixesSaid(null, 5, NOW)).toBe(
            "Failed checks, conflicts and reviews go to the agent unasked, at most 5 an hour.",
        );
        expect(pullFixesSaid(stands({ per_hour: 4 }), 5, NOW)).toBe(
            "Failed checks, conflicts and reviews go to the agent unasked, at most 4 an hour.",
        );
    });

    it("says how often it went in the last hour, and when last", () => {
        const twice = stands({ sent_last_hour: 2, last_sent_at: NOW - 12 * 60 });
        expect(pullFixesSaid(twice, 3, NOW)).toBe(
            "Failed checks, conflicts and reviews go to the agent unasked, at most 3 an hour. Sent twice in the last hour, last 12 min ago.",
        );
        const once = stands({ sent_last_hour: 1, last_sent_at: NOW - 20 });
        expect(pullFixesSaid(once, 3, NOW, wordsFor("colony"))).toContain(
            "to the species unasked, at most 3 an hour. Sent once in the last hour, last just now.",
        );
    });

    it("says why sending paused, at the cap within the last hour or before", () => {
        const full = stands({ paused: true, sent_last_hour: 3, last_sent_at: NOW - 600 });
        expect(pullFixesSaid(full, 3, NOW)).toBe(
            "Paused: its news went to the agent 3 times in the last hour, the most it may. Nothing more goes until you resume.",
        );
        const older = stands({ paused: true, sent_last_hour: 1, last_sent_at: NOW - 3000 });
        expect(pullFixesSaid(older, 3, NOW)).toBe(
            "Paused: its news went to the agent 3 times in an hour, the most it may. Nothing more goes until you resume.",
        );
    });

    it("says that it paused without a message from the user, which one ends too", () => {
        const alone = stands({ paused: true, sent_last_hour: 2, without_you: true });
        expect(pullFixesSaid(alone, 3, NOW)).toBe(
            "Paused: its news went to the agent 3 times without a message from you, the most it may. Nothing more goes until you write in the task or resume.",
        );
        expect(pullFixesSaid({ ...alone, per_hour: 1 }, 3, NOW, wordsFor("colony"))).toBe(
            "Paused: its news went to the species once without a message from you, the most it may. Nothing more goes until you write in the brood or resume.",
        );
    });
});

describe("pullNewsTasks", () => {
    const projects = sampleProjects();
    const published = (session_id: number, event: SessionEvent["event"]): SessionEvent => ({
        session_id,
        status: null,
        background: null,
        event,
    });
    const url = "https://github.com/example/storefront/pull/412";

    it("finds the task of a reading, of a change in its session, and of its news sent", () => {
        const tasks = (event: SessionEvent) => pullNewsTasks(projects, {}, event);
        expect(tasks(published(0, { type: "pull_read", task_id: 4, pull: null }))).toEqual([4]);
        const paused = { kind: "fixes_paused" as const, per_hour: 3 };
        const changed = published(2, { type: "pull_changed", number: 412, url, change: paused });
        expect(tasks(changed)).toEqual([1]);
        const notSent = { kind: "fix_not_sent" as const, why: "session 1 runs in another Swarmed" };
        const failed = published(1, { type: "pull_changed", number: 412, url, change: notSent });
        expect(tasks(failed)).toEqual([1]);
        const news = fix({ number: 412, url, checks: 1 });
        const sent = published(1, {
            type: "user_message",
            text: "Sent by Swarmed",
            pull_fix: news,
        });
        expect(tasks(sent)).toEqual([1]);
        const queued = published(1, {
            type: "queue",
            messages: [{ id: 3, text: "Sent by Swarmed", pull_fix: news }],
        });
        expect(tasks(queued)).toEqual([1]);
    });

    it("finds none for anything else, or a session no task holds", () => {
        const tasks = (event: SessionEvent) => pullNewsTasks(projects, {}, event);
        expect(tasks(published(1, { type: "user_message", text: "hi" }))).toEqual([]);
        expect(tasks(published(1, { type: "queue", messages: [{ id: 3, text: "x" }] }))).toEqual(
            [],
        );
        const merged = { kind: "merged" as const };
        expect(
            tasks(published(999, { type: "pull_changed", number: 1, url, change: merged })),
        ).toEqual([]);
    });

    it("counts news for its task, and keeps the same record for anything else", () => {
        const heard = { 1: 2 };
        const read = published(0, { type: "pull_read", task_id: 1, pull: null });
        expect(pullNewsHeard(heard, projects, {}, read)).toEqual({ 1: 3 });
        const other = published(1, { type: "text", text: "hi" });
        expect(pullNewsHeard(heard, projects, {}, other)).toBe(heard);
    });

    /** The sample projects with the sample group `shop`, its task's session and its members. */
    function withGroupSession() {
        const projects: Project[] = sampleProjects();
        const base = projects[0]?.tasks[0];
        if (!base) {
            throw new Error("the sample has a task");
        }
        let id = 5000;
        const host: GroupHost = {
            projects: () => projects,
            task: (project, name, branch, worktree) => {
                id += 1;
                const made = { ...structuredClone(base), id, project_id: project.id, name, branch };
                return { ...made, worktree_path: worktree, sessions: [], pull: null };
            },
            branch: (name) => `you/${name}`,
            newSession: (task_id) =>
                ({ ...structuredClone(base.sessions[0]), id: 900, task_id }) as Session,
        };
        addSampleGroup(host);
        const task = projects.find((one) => one.group)?.tasks[0];
        const [storefront, fsum] = task ? membersOf(projects, task.id) : [];
        if (!(task && fsum && storefront)) {
            throw new Error("the sample group has a task with two members");
        }
        return { projects, task, fsum: fsum.task, storefront: storefront.task };
    }

    it("counts a group task's session's news for the member whose pull request it names", () => {
        const { projects, task, fsum, storefront } = withGroupSession();
        const pulls = { [storefront.id]: storefront.pull, [fsum.id]: null };
        const at = storefront.pull?.url ?? "";
        const paused = { kind: "fixes_paused" as const, per_hour: 3 };
        const changed = published(900, {
            type: "pull_changed",
            number: 421,
            url: at,
            change: paused,
        });
        expect(pullNewsTasks(projects, pulls, changed)).toEqual([storefront.id]);
        const news = fix({ number: 421, url: at, checks: 1 });
        const sent = published(900, { type: "user_message", text: "Sent", pull_fix: news });
        expect(pullNewsTasks(projects, pulls, sent)).toEqual([storefront.id]);
        const queued = published(900, {
            type: "queue",
            messages: [{ id: 3, text: "Sent", pull_fix: news }],
        });
        expect(pullNewsHeard({ [task.id]: 4 }, projects, pulls, queued)).toEqual({
            [task.id]: 4,
            [storefront.id]: 1,
        });
    });

    it("counts a group task's session's news for every member when none's pull request is named", () => {
        const { projects, fsum, storefront } = withGroupSession();
        const elsewhere = "https://github.com/example/fsum/pull/18";
        const merged = { kind: "merged" as const };
        const changed = published(900, {
            type: "pull_changed",
            number: 18,
            url: elsewhere,
            change: merged,
        });
        // Nothing read yet: the news is of no member's kept pull request.
        expect(pullNewsTasks(projects, {}, changed)).toEqual([storefront.id, fsum.id]);
        expect(pullNewsHeard({ [fsum.id]: 2 }, projects, {}, changed)).toEqual({
            [fsum.id]: 3,
            [storefront.id]: 1,
        });
    });
});
