import { SAMPLE_WATCHED_TASK } from "./mockWatches";
import type { AgentEvent, Check, Pull, PullFix, PullFixes } from "./types";

// The sample's sending of a task's pull request news to its agent by itself, kept per task as
// the core keeps it (`pull_fixes.rs`): the times it sent in the last hour, and whether it
// paused at the cap. Turned off in the settings, nothing is said of it, as the core says
// nothing. Resume forgets what was kept, count included, as the core's does: what came during
// the pause is not sent, and the card says only that news goes unasked again. There is no
// GitHub here: what is sent is what the sample says it was. With agents asked to push their
// fixes, the message for one says so and the sample's agent answers that it pushed; the pause
// that comes of sending without the user is the core's alone, as the sample has no second round.

const MINUTE = 60;
const HOUR = 60 * MINUTE;

/**
 * The pull request of the task whose sending paused (`issue-57`, which the sample watch
 * started): its tests failed after it paused, five checks of them, and its base moved on so that
 * it conflicts, both unsent.
 */
export function pausedPull(): Pull {
    return {
        number: 96,
        title: "Keep no-unused from crashing on an empty file",
        url: "https://github.com/example/bonsai-lint/pull/96",
        state: "open",
        draft: false,
        review: "changes_requested",
        checks: [
            {
                name: "Lint",
                workflow: "CI",
                outcome: "passed",
                url: "https://github.com/example/bonsai-lint/runs/11",
                required: null,
            },
            // Several failed, as a matrix does on every system at once: the card lists them all
            // under its headline, which folds them away.
            ...["ubuntu", "macos", "windows"].map(
                (system, at): Check => ({
                    name: `Test (${system})`,
                    workflow: "CI",
                    outcome: "failed",
                    url: `https://github.com/example/bonsai-lint/runs/${12 + at}`,
                    required: null,
                }),
            ),
            {
                name: "Clippy",
                workflow: "CI",
                outcome: "failed",
                url: "https://github.com/example/bonsai-lint/runs/15",
                required: null,
            },
            { name: "Docs", workflow: "CI", outcome: "failed", url: null, required: null },
        ],
        conflicts: true,
        head: "e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4",
        base: "main",
        auto_merge: null,
        merge_state: "dirty",
        merged_at: null,
    };
}

/** What the paused task's last message sent by itself held, before sending paused. */
const SENT_BEFORE_PAUSE: PullFix = {
    number: 96,
    url: "https://github.com/example/bonsai-lint/pull/96",
    checks: 1,
    conflicts: false,
    remarks: 2,
};

/**
 * The line the core records for a message it sent by itself, word for word: counts only, never
 * GitHub's text. "Sent by Swarmed: 2 failed checks, a conflict with its base and 3 reviews and
 * comments on pull request #142", each part there only when it counts.
 */
export function pullFixRecorded(fix: PullFix): string {
    const parts = [
        ...(fix.checks > 0
            ? [`${fix.checks} ${fix.checks === 1 ? "failed check" : "failed checks"}`]
            : []),
        ...(fix.conflicts ? ["a conflict with its base"] : []),
        ...(fix.remarks > 0
            ? [`${fix.remarks} ${fix.remarks === 1 ? "review or comment" : "reviews and comments"}`]
            : []),
    ];
    const last = parts.pop() ?? "";
    const listed = parts.length === 0 ? last : `${parts.join(", ")} and ${last}`;
    return `Sent by Swarmed: ${listed} on pull request #${fix.number}`;
}

/**
 * What the agent answers news sent by itself with, having been told not to reply, and to push
 * nothing or, with `push`, its fix.
 */
export function pullFixReply(push: boolean): string {
    const fixed =
        "I read what failed and why, fixed the cause in this worktree and ran the tests again; they pass here.";
    return push
        ? `${fixed} I committed the fix and pushed it to the pull request's branch, and have not replied on GitHub.`
        : `${fixed} I have not pushed or replied on GitHub.`;
}

/**
 * What the core ends its message about `pull` with, to be fixed in `place`: to push nothing, or
 * with `push`, the setting, to push the fix (`push_told`). Only an open one's is pushed; none of
 * the sample's is from a fork.
 */
export function pushAsked(pull: Pull, place: string, push: boolean): string {
    return push && pull.state === "open"
        ? `Commit what you changed in ${place}, and push it to the pull request's branch with an ordinary \`git push\`. Never force a push, push to another branch or merge the pull request, and do not reply on GitHub. If the push is refused, say why.`
        : "Do not push.";
}

/** What the paused task's agent answered the last news sent by itself with. */
const PULL_FIX_ANSWER =
    "I read the failed check's log and the comments. The empty-file case returned early before the rule's state was set, so `no-unused` read an undefined scope. I set the scope up first and added the test the reviewer asked for; the suite passes here. I have not pushed or replied on GitHub.";

/**
 * The paused task's session after the watch's prompt was answered: a pull request opened, its
 * news sent by itself and answered, then sending paused at the cap, as the core records it, and
 * then its branch conflicted with its base, which went unsent.
 */
export function pausedEvents(): AgentEvent[] {
    const { number, url } = SENT_BEFORE_PAUSE;
    return [
        { type: "pull_changed", number, url, change: { kind: "commented", by: ["mira"] } },
        {
            type: "user_message",
            text: pullFixRecorded(SENT_BEFORE_PAUSE),
            pull_fix: SENT_BEFORE_PAUSE,
        },
        { type: "text", text: PULL_FIX_ANSWER },
        { type: "turn_done", is_error: false, result: null, cost_usd: 0.03, duration_ms: 41_000 },
        { type: "pull_changed", number, url, change: { kind: "fixes_paused", per_hour: 3 } },
        { type: "pull_changed", number, url, change: { kind: "conflicts" } },
    ];
}

/** What a sample task's news being due comes to: sent, paused just now, or nothing. */
export type PullFixDue = "send" | "paused" | "none";

interface Kept {
    /** When it sent, in seconds since 1970. */
    sent: number[];
    paused: boolean;
}

/**
 * The sample's tasks' sending by itself. `fix-login-redirect` last sent two hours before the
 * window opened, so its card says only that news goes; `issue-57` sent three times in the last
 * hour, and paused.
 */
export class MockPullFixes {
    private readonly kept = new Map<string, Kept>();
    /**
     * Whether the setting is on, the cap, and whether agents are asked to push what they fix:
     * the settings', as the sample changes them.
     */
    on = true;
    perHour = 3;
    push = false;

    constructor(now: number) {
        this.kept.set("fix-login-redirect", { sent: [now - 2 * HOUR], paused: false });
        this.kept.set(SAMPLE_WATCHED_TASK.name, {
            sent: [now - 52 * MINUTE, now - 31 * MINUTE, now - 14 * MINUTE],
            paused: true,
        });
    }

    /** How sending stands for task `name` at `now`; `null` while off, or with nothing kept. */
    stands(name: string, now: number): PullFixes | null {
        const kept = this.kept.get(name);
        if (!(this.on && kept)) {
            return null;
        }
        const recent = kept.sent.filter((at) => at > now - HOUR);
        return {
            paused: kept.paused,
            per_hour: this.perHour,
            sent_last_hour: recent.length,
            last_sent_at: kept.sent.at(-1) ?? null,
        };
    }

    /** Ends task `name`'s pause, forgetting what was kept: the next look takes stock anew. */
    resume(name: string): boolean {
        const paused = this.kept.get(name)?.paused === true;
        if (paused) {
            this.kept.delete(name);
        }
        return paused;
    }

    /**
     * News of task `name` is due at `now`: counted as sent, or, at the cap, the task pauses.
     * Nothing while off or paused.
     */
    due(name: string, now: number): PullFixDue {
        const kept = this.kept.get(name) ?? { sent: [], paused: false };
        if (!this.on || kept.paused) {
            return "none";
        }
        const recent = kept.sent.filter((at) => at > now - HOUR);
        if (recent.length >= this.perHour) {
            this.kept.set(name, { ...kept, paused: true });
            return "paused";
        }
        this.kept.set(name, { sent: [...recent, now], paused: false });
        return "send";
    }
}
