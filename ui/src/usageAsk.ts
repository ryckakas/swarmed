// Asking the session's usage reader from the overview its coins button opens. Opening the
// overview or pressing its refresh button asks. Between requests the overview shows the
// latest figures any session using that reader has heard. Claude Code
// answers from its own copy of the figures for a minute after it fetched them, so while that
// copy is younger the core holds the question back until it is not (`waiting`), and the answer
// is fetched after the user asked. Each step shows: the question going, the time it goes when
// held back, counting down, and the answer to the second, new or the same as before: an
// answer that changed nothing would otherwise look like no answer. The figures last heard
// stay drawn as they are meanwhile, never dimmed (the user's choice): what is refreshing is
// said beside them.

import type { AccountUsage, AgentEvent } from "./api/types";

/** How many usage figures a session has heard: a new one is the answer to asking. */
export function usageFigures(events: AgentEvent[]): number {
    return events.filter(
        (event) =>
            event.type === "usage_limits" ||
            event.type === "extra_usage" ||
            event.type === "agent_usage",
    ).length;
}

/** Failures are separate from figures, so a failed refresh cannot look like an answer. */
export function usageFailures(events: AgentEvent[]): string[] {
    return events.flatMap((event) => (event.type === "usage_read_failed" ? [event.error] : []));
}

/** What is said when Claude Code gave no figures in time: it gives none to an API key. */
export const NO_FIGURES =
    "Claude Code gave no usage figures: it gives them when signed in to a Claude plan";

/** A reader that did not answer, with Claude's existing subscription guidance preserved. */
export function noFigures(reader: string): string {
    return reader === "Claude Code"
        ? NO_FIGURES
        : `${reader} gave no usage figures. Check its sign-in and try again`;
}

/**
 * Where asking stands: asked, held back until Claude Code's copy of the figures (fetched at
 * `copyFrom`) is old enough for it to fetch them again at `goesAt`, answered, or not.
 */
export type Asked =
    | { state: "asking" }
    | { state: "waiting"; goesAt: Date; copyFrom: Date }
    | { state: "asked"; at: Date }
    | { state: "failed"; error: string };

/** A time to the second, for a wait of under a minute. */
function toTheSecond(at: Date): string {
    return at.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
}

/** Where asking stands at `now`: a question held back until a time now past has gone. */
function standing(asked: Asked, now: Date): Asked {
    return asked.state === "waiting" && asked.goesAt.getTime() <= now.getTime()
        ? { state: "asking" }
        : asked;
}

/**
 * What the overview says of its figures at `now`: refreshing now, refreshing once held back
 * with the seconds left, when they were given and whether they are `same` as before asking,
 * or why not.
 */
export function askedLine(asked: Asked, now: Date, same: boolean, reader = "Claude Code"): string {
    const stands = standing(asked, now);
    switch (stands.state) {
        case "asking":
            return "Refreshing now…";
        case "waiting": {
            const left = Math.ceil((stands.goesAt.getTime() - now.getTime()) / 1000);
            return `Refreshing in ${left} s`;
        }
        case "asked":
            return `${reader} gave ${same ? "the same" : "new"} figures at ${toTheSecond(stands.at)}.`;
        case "failed":
            return `${stands.error.replace(/\.$/, "")}. These are the latest any session heard.`;
    }
}

/**
 * Why the overview is refreshing at `now`, and what the figures it shows meanwhile are: the
 * latest heard, drawn as they are. `null` once it is not refreshing.
 */
export function askedDetail(asked: Asked, now: Date, reader = "Claude Code"): string | null {
    const stands = standing(asked, now);
    switch (stands.state) {
        case "asking":
            return `Asking ${reader} for the figures as they are now. Until it answers, these are the latest heard.`;
        case "waiting":
            return `${reader} reuses the figures it fetched at ${toTheSecond(stands.copyFrom)} for a minute. Until it fetches them again, these are the latest heard.`;
        case "asked":
        case "failed":
            return null;
    }
}

/**
 * How much of the wait for Claude Code's copy of the figures to run out has passed at `now`,
 * from 0 to 1: the copy's minute, from when it was fetched to when the question goes. `null`
 * when nothing is held back, while the question is asked and there is no telling how long the
 * answer takes.
 */
export function waitedShare(asked: Asked, now: Date): number | null {
    const stands = standing(asked, now);
    if (stands.state !== "waiting") {
        return null;
    }
    const whole = stands.goesAt.getTime() - stands.copyFrom.getTime();
    const passed = now.getTime() - stands.copyFrom.getTime();
    return whole > 0 ? Math.min(1, Math.max(0, passed / whole)) : 1;
}

/**
 * The account's figures as the overview shows them, in one string to compare: every window and
 * the extra usage, but not when each was heard, which changes with every answer. A window is
 * taken as it is drawn: its share in whole percent, since a report after a turn gives a
 * fraction and an answer to asking a whole percent of the same usage (0.4263 and 0.43), and
 * whether a report said it is reached, not the words of either for how near it is
 * (`allowed_warning` and `warning`). A reset is taken to the minute: claude.ai gives the same
 * one a fraction of a second either side of it at each fetch, such as 19:59:59.51 and then
 * 20:00:00.09.
 */
export function figuresKey(usage: AccountUsage | null): string {
    const minute = (at: number | null) => (at === null ? null : Math.round(at / 60));
    const windows = (usage?.windows ?? []).map(({ kind, used, resets_at, status }) => [
        kind,
        Math.round(used * 100),
        minute(resets_at),
        status === "rejected",
    ]);
    const extra = usage?.extra ?? null;
    const spent = extra && [extra.enabled, extra.used, extra.limit, extra.limit_reached];
    return JSON.stringify([windows, spent]);
}

/** Whether asking is under way, so that it is not asked again meanwhile. */
export function underWay(asked: Asked | null): boolean {
    return asked?.state === "asking" || asked?.state === "waiting";
}

/**
 * What the session's figures, `figures` of them where there were `from` when the question was
 * asked, say of it at `now` (milliseconds since 1970): no new one (`none`), one that came before
 * the question went and answers something else (`early`), or the answer.
 */
export function answerHeard(
    asked: Asked | null,
    from: number,
    figures: number,
    now: number,
): "none" | "early" | "answer" {
    if (figures <= from) {
        return "none";
    }
    return asked?.state === "waiting" && now < asked.goesAt.getTime() ? "early" : "answer";
}

/** How long to wait for an answer, from `now`: from when the question goes, if it waits. */
export function answerWait(asked: Asked | null, now: number, wait: number): number {
    const goes = asked?.state === "waiting" ? asked.goesAt.getTime() - now : 0;
    return Math.max(0, goes) + wait;
}
