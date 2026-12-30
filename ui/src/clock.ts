import type { AppClock, PhoneApp } from "./api/client";

// How a time of day is written: the UI's one place for it, so that all of them read alike. Whatever
// writes one takes its options from here (`clock.test.ts` looks for others). Two are in 24 hours for
// everybody instead: a schedule's times (`clockOf` in `schedules.ts`) and the lines of the browser's
// console (`lineTime` in `browser.ts`).
//
// - A style and no fields: the browser then writes the time as its language does, "7:05 AM" or
//   "07:05". With `hour: "2-digit"` English gets "07:05 AM", and with `"numeric"` German "7:05".
// - A phone has a setting of its own for 12 or 24 hours, and Android's WebView does not follow it:
//   seen in WebView 149, which wrote "7:22 PM" on a phone whose own clock said "19:22". So the phone
//   app says what the phone is set to (`PhoneApp.clock`). A browser says nothing, nor does an older
//   app: then it is the language alone.
// - The app says it with its first word, before which nothing is drawn. So no time changes under the
//   user's eyes, and a setting changed while a page is open holds from the page's next load on.
// - 24 hours are asked for by `hourCycle`, as some browsers write midnight as 24:00 with
//   `hour12: false`. 12 hours are asked for by `hour12: true`, which leaves the language its own way
//   to count them: Japanese has 0 to 11, where `h12` would have 12 and 1 to 11.

/** What the phone is set to; `null` where nobody said. */
let phone: AppClock | null = null;

const HOURS = { 12: { hour12: true }, 24: { hourCycle: "h23" } } as const;

/**
 * Has every time written as the phone around `app` is set to, from its first word on. To be called
 * before React draws, so that nobody hears of that word earlier.
 */
export function takeClock(app: PhoneApp | undefined) {
    if (app === undefined) {
        return;
    }
    const take = () => {
        phone = app.clock();
    };
    app.onSaid(take);
    // In the sample it may have been said by now.
    if (app.said()) {
        take();
    }
}

/** The part of the options that is the phone's, for a date and a time written without a style. */
export function phoneHours() {
    return phone === null ? {} : HOURS[phone];
}

/** The options that write a time of day: to the minute, or to the second with `"medium"`. */
export function timeOfDay(timeStyle: "short" | "medium" = "short") {
    return { timeStyle, ...phoneHours() };
}
