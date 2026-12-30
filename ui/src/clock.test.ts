import { afterEach, describe, expect, it, vi } from "vitest";
import type { Snapshot, Stylesheet } from "./api/types";
import { asOf, clockTime, resetWhen } from "./rateLimit";
import { screenHtml } from "./screens";
import { takenAt } from "./snapshots";
import { wakeTime } from "./snooze";
import { changedAt } from "./stylesheet";
import { askedLine } from "./usageAsk";

// The UI's source, as text: every module but the tests, the sample's and the game's.
const sources = import.meta.glob<string>(
    ["./**/*.{ts,tsx}", "!./**/*.test.ts", "!./api/mock*.ts", "!./game/**"],
    { query: "?raw", import: "default", eager: true },
);

/** What writes a time of day by itself, and not as `clock.ts` has it. */
const BY_ITSELF =
    /timeStyle|\bhour: "|\bhourCycle:|\bhour12\b|\bgetHours\(|toLocaleTimeString\((?!\[\], timeOfDay\()/;

/** Those that have to, and why. */
const HAVE_TO = {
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

const MIDNIGHT = new Date(2026, 4, 4, 0, 5, 9);
const MORNING = new Date(2026, 4, 4, 7, 5, 9);
const NOON = new Date(2026, 4, 4, 12, 0, 9);
const EVENING = new Date(2026, 4, 4, 19, 22, 9);

/** The times of a day, as a screen writes them. */
const written = () =>
    [MIDNIGHT, MORNING, NOON, EVENING].map((at) => plain(clockTime(at.getTime() / 1000, at)));

afterEach(() => vi.restoreAllMocks());

describe("a time of day", () => {
    it.each([
        ["en-US", ["12:05 AM", "7:05 AM", "12:00 PM", "7:22 PM"]],
        ["en-GB", ["00:05", "07:05", "12:00", "19:22"]],
        ["de-DE", ["00:05", "07:05", "12:00", "19:22"]],
    ])("in %s is %j", (language, times) => {
        speaks(language);
        expect(written()).toEqual(times);
    });
});

describe("every time on the screens", () => {
    const evening = EVENING.getTime() / 1000;
    const daysBefore = new Date(2026, 3, 20);
    const all = () => ({
        clockTime: clockTime(evening, daysBefore),
        resetWhen: resetWhen(evening, daysBefore),
        asOf: asOf(evening, daysBefore),
        wakeTime: wakeTime(evening, daysBefore),
        asked: askedLine({ state: "asked", at: EVENING }, EVENING, false),
        snapshot: takenAt({ taken_at: evening } as Snapshot),
        stylesheet: changedAt({ changed_at: evening } as Stylesheet),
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
            screen: "Resets Mon, May 4, 7:22 PM",
        });
    });

    // A date's bare `toLocaleString()` is not found, as a number has one too.
    it("is written by no file on its own, but for those that have to", () => {
        const found = Object.entries(sources).filter(([, text]) => BY_ITSELF.test(text));
        const others = found.map(([path]) => path).filter((path) => path !== "./clock.ts");
        expect(others.sort()).toEqual(Object.keys(HAVE_TO));
    });
});
