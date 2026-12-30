import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AgentSetup, AgentUpkeep, UpkeepOutcome } from "./api/types";
import { roomiest, type UpkeepSeen, upkeepLine } from "./upkeep";
import { wordsFor } from "./wording";

/** A local time on 28 November 2026, or that day moved on by `days`, in seconds since 1970. */
const at = (hour: number, minute = 0, days = 0) =>
    new Date(2026, 10, 28 + days, hour, minute).getTime() / 1000;
const NOW = new Date(2026, 10, 28, 12, 0);

const ON: UpkeepSeen = { on: true, now: NOW, words: wordsFor("plain") };
const OFF: UpkeepSeen = { ...ON, on: false };

const NOTHING_YET: AgentUpkeep = { method: "itself", held: null, update: null, models: null };

function setup(upkeep: Partial<AgentUpkeep>, configured = true): AgentSetup {
    return { configured, upkeep: { ...NOTHING_YET, ...upkeep } } as AgentSetup;
}

/** The line of an agent whose program was looked at at 09:12, with `outcome`. */
const looked = (outcome: UpkeepOutcome, seen = ON) =>
    upkeepLine(setup({ update: { at: at(9, 12), outcome } }), seen);

/** The line of an agent that is up to date, with what came of reading its models. */
const read = (outcome: UpkeepOutcome, seen = ON) => {
    const update = { at: at(9, 12), outcome: { kind: "current", version: "2.1.350" } } as const;
    return upkeepLine(setup({ update, models: { at: at(9, 13), outcome } }), seen);
};

// The times are written as the reader's language does: here British English, whatever the computer's.
beforeEach(() => {
    const written = Date.prototype.toLocaleTimeString;
    vi.spyOn(Date.prototype, "toLocaleTimeString").mockImplementation(function (
        this: Date,
        _,
        options,
    ) {
        return written.call(this, "en-GB", options);
    });
});
afterEach(() => vi.restoreAllMocks());

const REASON = "Error: <b>no</b> `bottle` for **this** Mac";
const FAILED: UpkeepOutcome = { kind: "failed", reason: REASON, retry_at: at(13, 12) };

describe("upkeepLine", () => {
    it.each<[string, UpkeepOutcome, string]>([
        [
            "that it is up to date, at which version and when that was seen",
            { kind: "current", version: "2.1.350" },
            "Up to date at 2.1.350, looked at today 09:12.",
        ],
        [
            "from which version to which it was updated, and when",
            { kind: "updated", from: "2.1.341", to: "2.1.350" },
            "Updated from 2.1.341 to 2.1.350, today 09:12.",
        ],
        [
            "which version waits, and for what",
            { kind: "waiting", version: "2.18.0" },
            "2.18.0 is out. It goes in once no session runs on it.",
        ],
        [
            "where it is pinned",
            { kind: "pinned", version: "2.7.0" },
            "Pinned in Homebrew at 2.7.0, so it stays there.",
        ],
        [
            "that it failed, when it is tried again, and why as it was printed",
            FAILED,
            `Updating failed today 09:12, tried again today 13:12: ${REASON}`,
        ],
        [
            "only that there was a look, of a kind of another",
            { kind: "other" },
            "Looked at today 09:12.",
        ],
        [
            "the same of a kind this version does not know",
            { kind: "postponed", until: "spring" } as unknown as UpkeepOutcome,
            "Looked at today 09:12.",
        ],
    ])("says %s", (_, outcome, said) => {
        expect(looked(outcome)).toEqual({ running: false, said, models: null });
    });

    it("says of an update that runs that it does, and of nothing else", () => {
        const line = looked({ kind: "running" });
        expect(line).toEqual({ running: true, said: "Updating…", models: null });
    });

    it("says that it was not looked at yet", () => {
        const line = upkeepLine(setup({}), ON);
        expect(line).toEqual({ running: false, said: "Not looked at yet.", models: null });
    });

    it("promises no look where there was none while updates are off", () => {
        const line = upkeepLine(setup({}), OFF);
        expect(line).toEqual({ running: false, said: "Not looked at.", models: null });
    });

    it("says that it is tried again soon once the time for that has passed", () => {
        const late = { ...FAILED, retry_at: at(11, 59) };
        expect(looked(late).said).toBe(`Updating failed today 09:12, tried again soon: ${REASON}`);
    });

    describe("of an agent that is left alone", () => {
        const held = (why: string, place: string | null = null) =>
            upkeepLine(setup({ method: null, held: { why, place } as AgentUpkeep["held"] }), ON)
                .said;

        it.each(["~/.grok/config.toml", "DISABLE_AUTOUPDATER"])(
            "says that its own updates are turned off, and where: %s",
            (place) => {
                expect(held("own_setting", place)).toBe(
                    `Left alone: its own updates are turned off by ${place}.`,
                );
            },
        );

        it("says so without a place too", () => {
            expect(held("own_setting")).toBe("Left alone: its own updates are turned off.");
        });

        it("says that it runs on a command of the user's own, as one set up by hand does", () => {
            const said = "Left alone: it runs on a command of your own in agents.toml.";
            expect(held("custom_command")).toBe(said);
            expect(upkeepLine(null, ON)).toEqual({ running: false, said, models: null });
        });

        it("says that Swarmed does not know how to update it", () => {
            expect(held("unknown_install")).toBe(
                "Left alone: Swarmed does not know how to update it the way it was installed.",
            );
        });

        it("says no more than that for a reason this version does not know", () => {
            expect(held("frozen", "somewhere")).toBe("Left alone.");
        });

        it("says that it is to be set up first", () => {
            const line = upkeepLine(setup({}, false), ON);
            expect(line.said).toBe("Left alone until you set it up.");
        });

        it("still says that its models could not be read", () => {
            const line = upkeepLine(
                setup({
                    held: { why: "own_setting", place: null },
                    models: { at: at(9, 13), outcome: FAILED },
                }),
                ON,
            );
            expect(line.said).toContain("Left alone");
            expect(line.models).toContain("Reading its models failed");
        });
    });

    describe("of its models", () => {
        it("says that they could not be read, beside how its program stands", () => {
            expect(read(FAILED)).toEqual({
                running: false,
                said: "Up to date at 2.1.350, looked at today 09:12.",
                models: `Reading its models failed today 09:13, tried again today 13:12: ${REASON}`,
            });
        });

        it("says so in the style's words", () => {
            const seen = { ...ON, words: wordsFor("colony") };
            expect(read(FAILED, seen).models).toContain("Reading its minds failed");
            expect(read({ kind: "running" }, seen).said).toBe("Reading its minds…");
        });

        it("says in the line itself that they are being read, as something runs", () => {
            const line = read({ kind: "running" });
            expect(line).toEqual({ running: true, said: "Reading its models…", models: null });
        });

        it.each(["read", "other", "unheard"])("says nothing where that went by as %s", (kind) => {
            const line = read({ kind } as UpkeepOutcome);
            expect(line).toMatchObject({ running: false, models: null });
        });
    });

    it("says of nothing that it is done later while updates are off", () => {
        expect(looked({ kind: "waiting", version: "2.18.0" }, OFF).said).toBe("2.18.0 is out.");
        expect(looked(FAILED, OFF).said).toBe(`Updating failed today 09:12: ${REASON}`);
        expect(read(FAILED, OFF).models).toBe(`Reading its models failed today 09:13: ${REASON}`);
        // What was seen stays true, and what runs still ends.
        const current: UpkeepOutcome = { kind: "current", version: "2.1.350" };
        expect(looked(current, OFF)).toEqual(looked(current));
        expect(looked({ kind: "running" }, OFF).running).toBe(true);
    });

    it("names the day of another day's look", () => {
        const update = { at: at(18, 5, -1), outcome: { kind: "other" } } as const;
        expect(upkeepLine(setup({ update }), ON).said).toBe("Looked at yesterday 18:05.");
    });
});

describe("roomiest", () => {
    it("keeps the longest said so far", () => {
        expect(roomiest("", "Updating…")).toBe("Updating…");
        expect(roomiest("Updated today", "Updating…")).toBe("Updated today");
        expect(roomiest("Updating…", "Updated today")).toBe("Updated today");
    });
});
