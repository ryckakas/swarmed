import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppClock } from "./api/client";
import { MockApp } from "./api/mockApp";
import type { AgentSetup, Snapshot, Stylesheet } from "./api/types";
import { phoneHours, takeClock, timeOfDay } from "./clock";
import { asOf, clockTime, resetWhen } from "./rateLimit";
import { screenHtml } from "./screens";
import { takenAt } from "./snapshots";
import { wakeTime } from "./snooze";
import { changedAt } from "./stylesheet";
import { upkeepLine } from "./upkeep";
import { askedLine } from "./usageAsk";
import { wordsFor } from "./wording";

// The UI's source, as text: every module but the tests, the sample's and the game's.
const sources = import.meta.glob<string>(
    ["./**/*.{ts,tsx}", "!./**/*.test.ts", "!./api/mock*.ts", "!./game/**"],
    { query: "?raw", import: "default", eager: true },
);

/** What writes a time of day by itself, and not as `clock.ts` has it. */
const BY_ITSELF =
    /timeStyle|\bhour: "|\bhourCycle:|\bhour12\b|\bgetHours\(|toTimeString\(|toLocaleTimeString\((?!\[\], timeOfDay\()/g;

/** Those that have to, once each, and why. */
const HAVE_TO = {
    "./browser.ts": "a line of the browser's console, which has 24 hours for everybody",
    "./schedules.ts": "beside the times of a schedule's rule, which the core writes in 24 hours",
    "./snooze.ts": "as the value of a field for a date and a time, which is never shown",
};

/** A time in the way the tests write it: some browsers put a space of another kind before "PM". */
const plain = (time: string) => time.replace(/\s/g, " ");

/** Has the browser's language be `language`, whatever the computer's is. */
function speaks(language: string) {
    for (const name of ["toLocaleString", "toLocaleDateString", "toLocaleTimeString"] as const) {
        const written = Date.prototype[name];
        vi.spyOn(Date.prototype, name).mockImplementation(function (this: Date, _, options) {
            return written.call(this, language, options);
        });
    }
}

/** The page is in an app on a phone that is set to `clock`, or that does not say. */
const phoneSays = (clock: AppClock | null) => takeClock(new MockApp(0, null, [], clock));

const MIDNIGHT = new Date(2026, 4, 4, 0, 5, 9);
const MORNING = new Date(2026, 4, 4, 7, 5, 9);
const NOON = new Date(2026, 4, 4, 12, 0, 9);
const EVENING = new Date(2026, 4, 4, 19, 22, 9);

/** The times of a day, as a screen writes them. */
const written = () =>
    [MIDNIGHT, MORNING, NOON, EVENING].map((at) => plain(clockTime(at.getTime() / 1000, at)));

beforeEach(() => phoneSays(null));

afterEach(() => {
    vi.restoreAllMocks();
    vi.useRealTimers();
});

describe("a time of day", () => {
    it.each<[string, AppClock | null, string[]]>([
        ["en-US", null, ["12:05 AM", "7:05 AM", "12:00 PM", "7:22 PM"]],
        ["en-US", 12, ["12:05 AM", "7:05 AM", "12:00 PM", "7:22 PM"]],
        ["en-US", 24, ["00:05", "07:05", "12:00", "19:22"]],
        ["en-GB", null, ["00:05", "07:05", "12:00", "19:22"]],
        ["en-GB", 24, ["00:05", "07:05", "12:00", "19:22"]],
        ["de-DE", null, ["00:05", "07:05", "12:00", "19:22"]],
        ["de-DE", 12, ["12:05 AM", "07:05 AM", "12:00 PM", "07:22 PM"]],
        // Its 12 hours are 0 to 11.
        ["ja-JP", 12, ["午前0:05", "午前7:05", "午後0:00", "午後7:22"]],
    ])("in %s, with a phone that says %j, is %j", (language, clock, times) => {
        speaks(language);
        phoneSays(clock);
        expect(written()).toEqual(times);
    });

    it("is the language's in a browser, where no app says anything", () => {
        speaks("en-US");
        takeClock(undefined);
        expect(written()).toEqual(["12:05 AM", "7:05 AM", "12:00 PM", "7:22 PM"]);
    });

    it("is the phone's from the app's first word on", () => {
        vi.useFakeTimers();
        takeClock(new MockApp(1000, null, [], 24));
        expect(phoneHours()).toEqual({});
        vi.advanceTimersByTime(1000);
        expect(phoneHours()).toEqual({ hourCycle: "h23" });
        expect(timeOfDay()).toEqual({ timeStyle: "short", hourCycle: "h23" });
    });
});

describe("every time on the screens", () => {
    const evening = EVENING.getTime() / 1000;
    const daysBefore = new Date(2026, 3, 20);
    const looked = {
        configured: true,
        upkeep: { update: { at: evening, outcome: { kind: "other" } }, held: null, models: null },
    } as unknown as AgentSetup;
    const all = () => ({
        clockTime: clockTime(evening, daysBefore),
        resetWhen: resetWhen(evening, daysBefore),
        asOf: asOf(evening, daysBefore),
        wakeTime: wakeTime(evening, daysBefore),
        asked: askedLine({ state: "asked", at: EVENING }, EVENING, false),
        snapshot: takenAt({ taken_at: evening } as Snapshot),
        stylesheet: changedAt({ changed_at: evening } as Stylesheet),
        upkeep: upkeepLine(looked, { on: true, now: daysBefore, words: wordsFor("plain") }).said,
        screen: /Resets [^<]*/.exec(
            screenHtml({
                note: "",
                sections: [
                    {
                        title: "",
                        rows: [{ label: "", value: "", resets_at: EVENING.toISOString() }],
                    },
                ],
            }),
        )?.[0],
    });
    const said = () =>
        Object.fromEntries(Object.entries(all()).map(([name, time]) => [name, plain(time ?? "")]));

    it("is as American English has it", () => {
        speaks("en-US");
        expect(said()).toEqual({
            clockTime: "Mon 7:22 PM",
            resetWhen: "on Mon, May 4 at 7:22 PM",
            asOf: "as of Mon, May 4, 7:22 PM",
            wakeTime: "Mon, May 4 7:22 PM",
            asked: "Claude Code gave new figures at 7:22:09 PM.",
            snapshot: "May 4, 2026, 7:22 PM",
            stylesheet: "May 4, 2026, 7:22 PM",
            upkeep: "Looked at Mon 4 May 7:22 PM.",
            screen: "Resets Mon, May 4, 7:22 PM",
        });
    });

    it("is in 24 hours with a phone that is set to them", () => {
        speaks("en-US");
        phoneSays(24);
        expect(said()).toEqual({
            clockTime: "Mon 19:22",
            resetWhen: "on Mon, May 4 at 19:22",
            asOf: "as of Mon, May 4, 19:22",
            wakeTime: "Mon, May 4 19:22",
            asked: "Claude Code gave new figures at 19:22:09.",
            snapshot: "May 4, 2026, 19:22",
            stylesheet: "May 4, 2026, 19:22",
            upkeep: "Looked at Mon 4 May 19:22.",
            screen: "Resets Mon, May 4, 19:22",
        });
    });

    // A date's bare `toLocaleString()` is not found, as a number has one too.
    it("is written by no file on its own, but for those that have to", () => {
        const found = Object.entries(sources)
            .filter(([path]) => path !== "./clock.ts")
            .flatMap(([path, text]) => Array.from(text.matchAll(BY_ITSELF), () => path));
        // One for each find, so that a second one in the same file is one too many.
        expect(found.sort()).toEqual(Object.keys(HAVE_TO));
    });
});
