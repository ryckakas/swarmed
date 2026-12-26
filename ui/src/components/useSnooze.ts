import { useState } from "react";
import { api } from "../api";
import type { Session } from "../api/types";
import {
    fieldTime,
    type SnoozeChoice,
    snoozeChoices,
    snoozed,
    snoozeHours,
    timeOfField,
} from "../snooze";
import { useStore } from "../store";
import type { SaidHere } from "./useSaidHere";

/** What a session can be snoozed until, and what does it. */
export interface Snoozing {
    /** Whether it sleeps already, and so can be woken. */
    asleep: boolean;
    /** The moment the choices are of: the one they were first shown at. */
    now: Date;
    choices: SnoozeChoice[];
    /** The user's own time, as its field holds it. */
    own: string;
    setOwn(own: string): void;
    /** That time, in seconds since 1970; `null` while it is none. */
    ownAt: number | null;
    ownPast: boolean;
    /** Snoozes it until `until`, or with `null` wakes it. */
    snooze(until: number | null): void;
}

/**
 * Snoozing `session`, for the dialog and the phone's sheet: both only draw it. `run` says what went
 * wrong, and `onDone` is called once it is snoozed or awake.
 */
export function useSnooze(session: Session, run: SaidHere["run"], onDone: () => void): Snoozing {
    const refresh = useStore((state) => state.refresh);
    const settings = useStore((state) => state.settings);
    const asleep = useStore((state) => snoozed(session, state.snoozeNow));
    const [now] = useState(() => new Date());
    const choices = snoozeChoices(now, snoozeHours(settings));
    const [own, setOwn] = useState(() => fieldTime(choices.at(-1)?.at ?? now.getTime() / 1000));
    const ownAt = timeOfField(own);
    const ownPast = ownAt !== null && ownAt * 1000 <= Date.now();
    const snooze = (until: number | null) =>
        void run(async () => {
            await api.sessionSnooze(session.id, until);
            onDone();
            await refresh(api);
        });
    return { asleep, now, choices, own, setOwn, ownAt, ownPast, snooze };
}
