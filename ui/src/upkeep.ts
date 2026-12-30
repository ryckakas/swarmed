// What Settings say of an agent being kept up to date: its program, and which models it offers.
// The words come from what the core says of it (`AgentUpkeep`), so an outcome only a newer Swarmed
// knows says no more than that there was a look. Pure, so it can be tested.

import type { AgentSetup, AgentUpkeep, UpkeepHeld, UpkeepLook, UpkeepOutcome } from "./api/types";
import { timeOfDay } from "./clock";
import { daySaid } from "./schedules";
import type { Words } from "./wording";

/** What the words of a line go by, besides the agent itself. */
export interface UpkeepSeen {
    /** Whether agents are kept up to date at all (`agent_updates`). */
    on: boolean;
    now: Date;
    words: Words;
}

/** An agent's line, all of it plain text: a reason in it is what a program printed. */
export interface UpkeepLine {
    /** Whether something of it runs now, which `said` then says and nothing else. */
    running: boolean;
    /** What runs, else how its program stands. */
    said: string;
    /** That its models could not be read the last time, said beside that; else nothing. */
    models: string | null;
}

/** Said of an agent that runs on a command of the user's own, as every one set up by hand does. */
const OWN_COMMAND = "Left alone: it runs on a command of your own in agents.toml.";

/**
 * How an agent is kept up to date, in words: `null` stands for one set up by hand in
 * `agents.toml`, of which the core says nothing. What Swarmed does not touch says why, and never
 * that it is to be updated; with updates off, nothing is said to be done later.
 */
export function upkeepLine(setup: AgentSetup | null, seen: UpkeepSeen): UpkeepLine {
    if (setup === null) {
        return { running: false, said: OWN_COMMAND, models: null };
    }
    const runs = runningSaid(setup.upkeep, seen);
    return {
        running: runs !== null,
        said: runs ?? programSaid(setup, seen),
        models: modelsSaid(setup.upkeep.models, seen),
    };
}

/** What of an agent's upkeep runs now, if anything does. */
function runningSaid({ update, models }: AgentUpkeep, { words }: UpkeepSeen): string | null {
    if (update?.outcome.kind === "running") {
        return "Updating…";
    }
    return models?.outcome.kind === "running" ? `Reading its ${words.terms.models}…` : null;
}

/** How the agent's program stands: why it is left alone, else how the last look went. */
function programSaid({ configured, upkeep }: AgentSetup, seen: UpkeepSeen): string {
    const { update, held } = upkeep;
    if (held !== null) {
        return heldSaid(held);
    }
    if (!configured) {
        return "Left alone until you set it up.";
    }
    if (update === null) {
        return seen.on ? "Not looked at yet." : "Not looked at.";
    }
    return lookSaid(update.outcome, update.at, seen);
}

/** Why an agent's program is left as it is. */
function heldSaid({ why, place }: UpkeepHeld): string {
    switch (why) {
        case "own_setting":
            return place === null
                ? "Left alone: its own updates are turned off."
                : `Left alone: its own updates are turned off by ${place}.`;
        case "custom_command":
            return OWN_COMMAND;
        case "unknown_install":
            return "Left alone: Swarmed does not know how to update it the way it was installed.";
        default:
            return "Left alone.";
    }
}

/** When a look was or is to be, `at` in seconds since 1970, as seen from `now`: "today 9:12 AM". */
function whenLooked(at: number, now: Date): string {
    const date = new Date(at * 1000);
    return `${daySaid(date, now)} ${date.toLocaleTimeString([], timeOfDay())}`;
}

/** How the last look for a newer version went, at `at`. */
function lookSaid(outcome: UpkeepOutcome, at: number, seen: UpkeepSeen): string {
    const when = whenLooked(at, seen.now);
    switch (outcome.kind) {
        case "current":
            return `Up to date at ${outcome.version}, looked at ${when}.`;
        case "updated":
            return `Updated from ${outcome.from} to ${outcome.to}, ${when}.`;
        case "waiting":
            return seen.on
                ? `${outcome.version} is out. It goes in once no session runs on it.`
                : `${outcome.version} is out.`;
        case "pinned":
            return `Pinned in Homebrew at ${outcome.version}, so it stays there.`;
        case "failed":
            return failedSaid("Updating failed", outcome, when, seen);
        default:
            return `Looked at ${when}.`;
    }
}

/** That an agent's models could not be read the last time; nothing where they could. */
function modelsSaid(look: UpkeepLook | null, seen: UpkeepSeen): string | null {
    if (look?.outcome.kind !== "failed") {
        return null;
    }
    const what = `Reading its ${seen.words.terms.models} failed`;
    return failedSaid(what, look.outcome, whenLooked(look.at, seen.now), seen);
}

/**
 * `what` failed, when it is tried again, and why. The reason comes last: it is a program's own
 * text, of any length and with an end of its own. Not tried again while updates are off.
 */
function failedSaid(
    what: string,
    { reason, retry_at }: Extract<UpkeepOutcome, { kind: "failed" }>,
    when: string,
    { on, now }: UpkeepSeen,
): string {
    const again = retry_at * 1000 > now.getTime() ? whenLooked(retry_at, now) : "soon";
    return `${what} ${when}${on ? `, tried again ${again}` : ""}: ${reason}`;
}

/**
 * The words that need the most room of those a line had, the longest, for it to keep that room:
 * `before` is what it kept so far. What is under a line then stays where it is as an update of it
 * begins, which is said in a word, and as it ends.
 */
export function roomiest(before: string, now: string): string {
    return now.length > before.length ? now : before;
}
