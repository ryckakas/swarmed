// A task's pull request news sent to its agent by itself (`fix_pull_requests`), as the window
// says it. Pure, so it can be tested.
//
// With the setting on, the Swarmed that keeps house sends a task's failed checks, a conflict
// with its base, and comments from people with write access and GitHub Apps into the task's
// session, queued, at most so many times an hour per task (`pull_fixes.rs`). What the session
// records is Swarmed's own line, marked `pull_fix` with the counts alone: GitHub's text went to
// the agent only, and is never shown, kept or searched here. Past the cap, sending pauses for
// the task until the user resumes it on the pull request's card. With the agent asked to push
// its fixes (`push_pull_request_fixes`), it also pauses after as many in a row without a message
// from the user, which one ends too: the house's next look says so, and until then the card
// still offers Resume. The card asks how sending stands once it shows, and again when a reading
// of the pull request or a change of it is heard for the task (`pullNewsTasks`), and after
// Resume: never on a timer.

import type { AgentEvent, Project, PullFix, PullFixes, SessionEvent } from "./api/types";
import { membersOf, type PullsByTask } from "./groups";
import { taskIdOf } from "./tree";
import { type Words, wordsFor } from "./wording";

/** How many times, as people say it: "once", "twice", "3 times". */
export function timesSaid(count: number): string {
    if (count === 1) {
        return "once";
    }
    return count === 2 ? "twice" : `${count} times`;
}

/** A count of something, with its noun in the singular or the plural. */
function counted(count: number, one: string, many: string): string {
    return `${count} ${count === 1 ? one : many}`;
}

/** Parts of a list joined as a sentence lists them: "a, b and c". */
function listed(parts: string[]): string {
    const last = parts.at(-1) ?? "";
    return parts.length < 2 ? last : `${parts.slice(0, -1).join(", ")} and ${last}`;
}

/**
 * What a message Swarmed sent by itself held, in counts, under `lead`: "Sent by Swarmed: 2
 * failed checks, a conflict with its base and 3 reviews and comments on pull request #142",
 * the nouns of the line the core records, with the style's words for the pull request. Never
 * GitHub's text, which went to the agent alone.
 */
export function pullFixSaid(
    fix: PullFix,
    lead = "Sent by Swarmed",
    words: Words = wordsFor("plain"),
): string {
    const parts = [
        ...(fix.checks > 0 ? [counted(fix.checks, "failed check", "failed checks")] : []),
        ...(fix.conflicts ? ["a conflict with its base"] : []),
        ...(fix.remarks > 0
            ? [counted(fix.remarks, "review or comment", "reviews and comments")]
            : []),
    ];
    const pull = `${words.terms.pullRequest} #${fix.number}`;
    return parts.length === 0 ? `${lead}: news of ${pull}` : `${lead}: ${listed(parts)} on ${pull}`;
}

/** How long ago a moment was, in seconds since 1970, seen from `now`: "12 min ago". */
function agoSaid(at: number, now: number): string {
    const minutes = Math.floor(Math.max(0, now - at) / 60);
    if (minutes < 1) {
        return "just now";
    }
    if (minutes < 60) {
        return `${minutes} min ago`;
    }
    const hours = Math.floor(minutes / 60);
    if (hours < 48) {
        return hours === 1 ? "an hour ago" : `${hours} hours ago`;
    }
    return `${Math.floor(hours / 24)} days ago`;
}

/**
 * Why sending paused and what ends it: so many times in an hour, which the user resumes, or
 * without a message from them, which one in the task ends too.
 */
function pausedSaid(fixes: PullFixes, words: Words): string {
    const { agent, task } = words.terms;
    const went = `Paused: its news went to the ${agent} ${timesSaid(fixes.per_hour)}`;
    if (fixes.without_you) {
        return `${went} without a message from you, the most it may. Nothing more goes until you write in the ${task} or resume.`;
    }
    const within = fixes.sent_last_hour >= fixes.per_hour ? "in the last hour" : "in an hour";
    return `${went} ${within}, the most it may. Nothing more goes until you resume.`;
}

/**
 * What a pull request's card says of its news going to the agent by itself, with the setting
 * on: that failures, conflicts and reviews go unasked, at most so many an hour, and how often
 * they went in the last hour; or, paused, why. `fixes` is `null` before anything was kept for
 * the task, when `perHour` (the setting's) is said. `now` in seconds since 1970.
 */
export function pullFixesSaid(
    fixes: PullFixes | null,
    perHour: number,
    now: number,
    words: Words = wordsFor("plain"),
): string {
    if (fixes?.paused) {
        return pausedSaid(fixes, words);
    }
    const goes = `Failed checks, conflicts and reviews go to the ${words.terms.agent} unasked, at most ${fixes?.per_hour ?? perHour} an hour.`;
    if (!fixes || fixes.sent_last_hour === 0 || fixes.last_sent_at === null) {
        return goes;
    }
    return `${goes} Sent ${timesSaid(fixes.sent_last_hour)} in the last hour, last ${agoSaid(fixes.last_sent_at, now)}.`;
}

/**
 * The addresses of the pull requests `event` is news of, if it is any: a change of one recorded
 * in a session, or news Swarmed sent by itself, recorded or put in a session's queue.
 */
function newsAddresses(event: AgentEvent): string[] {
    if (event.type === "pull_changed") {
        return [event.url];
    }
    if (event.type === "user_message") {
        return event.pull_fix ? [event.pull_fix.url] : [];
    }
    if (event.type === "queue") {
        return event.messages.flatMap((message) =>
            message.pull_fix ? [message.pull_fix.url] : [],
        );
    }
    return [];
}

/**
 * The tasks whose pull request news `published` is, for their cards to ask again how sending by
 * itself stands: a reading of a task's pull request, a change of it recorded in one of its
 * sessions (a pause, or news not delivered, among them), or its news sent into one of them,
 * which counts. A group task's session holds its members' news: it is counted for the member
 * whose pull request, as last read, is at the address the news names, or for every member when
 * none is. None for anything else.
 */
export function pullNewsTasks(
    projects: Project[],
    pulls: PullsByTask,
    published: SessionEvent,
): number[] {
    const { event } = published;
    if (event.type === "pull_read") {
        return [event.task_id];
    }
    const addresses = newsAddresses(event);
    const home = addresses.length > 0 ? taskIdOf(projects, published.session_id) : undefined;
    if (home === undefined) {
        return [];
    }
    const members = membersOf(projects, home);
    if (members.length === 0) {
        return [home];
    }
    const named = members.filter(({ task }) => addresses.includes(pulls[task.id]?.url ?? ""));
    return (named.length > 0 ? named : members).map(({ task }) => task.id);
}

/**
 * `heard` with one more for each task whose pull request news `published` is, which its card
 * follows to ask again; the same record for anything else, so nothing draws again.
 */
export function pullNewsHeard(
    heard: Record<number, number>,
    projects: Project[],
    pulls: PullsByTask,
    published: SessionEvent,
): Record<number, number> {
    const tasks = pullNewsTasks(projects, pulls, published);
    if (tasks.length === 0) {
        return heard;
    }
    const counted = { ...heard };
    for (const task of tasks) {
        counted[task] = (counted[task] ?? 0) + 1;
    }
    return counted;
}
