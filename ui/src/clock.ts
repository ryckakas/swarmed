// How a time of day is written: the one place that decides it, so that all of them read alike.
// Whatever writes one takes its options from here (`clock.test.ts` looks for others).
//
// - A style and no fields: the browser then writes the time as its language does, "7:05 AM" or
//   "07:05". With `hour: "2-digit"` English gets "07:05 AM", and with `"numeric"` German "7:05".

/** The options that write a time of day: to the minute, or to the second with `"medium"`. */
export function timeOfDay(timeStyle: "short" | "medium" = "short") {
    return { timeStyle };
}
