import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import { pullFixRecorded } from "./api/mockPullFixes";
import type { PullFix, PullFixes, SessionEvent } from "./api/types";
import { pullFixesSaid, pullFixSaid, pullNewsHeard, pullNewsTask, timesSaid } from "./pullFixes";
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
});

describe("pullNewsTask", () => {
    const projects = sampleProjects();
    const published = (session_id: number, event: SessionEvent["event"]): SessionEvent => ({
        session_id,
        status: null,
        background: null,
        event,
    });
    const url = "https://github.com/example/storefront/pull/412";

    it("finds the task of a reading, of a change in its session, and of its news sent", () => {
        expect(
            pullNewsTask(projects, published(0, { type: "pull_read", task_id: 4, pull: null })),
        ).toBe(4);
        const paused = { kind: "fixes_paused" as const, per_hour: 3 };
        const changed = published(2, { type: "pull_changed", number: 412, url, change: paused });
        expect(pullNewsTask(projects, changed)).toBe(1);
        const notSent = { kind: "fix_not_sent" as const, why: "session 1 runs in another Swarmed" };
        const failed = published(1, { type: "pull_changed", number: 412, url, change: notSent });
        expect(pullNewsTask(projects, failed)).toBe(1);
        const news = fix({ number: 412, url, checks: 1 });
        const sent = published(1, {
            type: "user_message",
            text: "Sent by Swarmed",
            pull_fix: news,
        });
        expect(pullNewsTask(projects, sent)).toBe(1);
        const queued = published(1, {
            type: "queue",
            messages: [{ id: 3, text: "Sent by Swarmed", pull_fix: news }],
        });
        expect(pullNewsTask(projects, queued)).toBe(1);
    });

    it("finds none for anything else, or a session no task holds", () => {
        expect(pullNewsTask(projects, published(1, { type: "user_message", text: "hi" }))).toBe(
            null,
        );
        expect(
            pullNewsTask(
                projects,
                published(1, { type: "queue", messages: [{ id: 3, text: "x" }] }),
            ),
        ).toBe(null);
        const merged = { kind: "merged" as const };
        expect(
            pullNewsTask(
                projects,
                published(999, { type: "pull_changed", number: 1, url, change: merged }),
            ),
        ).toBe(null);
    });

    it("counts news for its task, and keeps the same record for anything else", () => {
        const heard = { 1: 2 };
        const read = published(0, { type: "pull_read", task_id: 1, pull: null });
        expect(pullNewsHeard(heard, projects, read)).toEqual({ 1: 3 });
        const other = published(1, { type: "text", text: "hi" });
        expect(pullNewsHeard(heard, projects, other)).toBe(heard);
    });
});
