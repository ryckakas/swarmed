// Voice input as the sample has it: no microphone, a script, sent as the app sends what its
// recogniser hears (`dictation.rs`). A run listens, hears `SAID` a word at a time, each time all
// it heard so far, and then listens on in silence until it is stopped, when it says what it
// heard once more, finished with a full stop, and ends. With voice input turned off it is
// unavailable; in the language `xx` there is no model on the device for it, and in `zz` the
// microphone is refused: each is said, and the run ends at once. In `dd` it listens, and the
// recogniser refuses at once because Dictation is off in System Settings, as Apple's does. In
// `yy` it listens and hears only silence, as macOS has an app whose microphone it refused hear,
// until it is stopped: then it says so if it listened for at least `QUIET_ENOUGH`, as the app
// does as a run ends, and just ends if it was stopped sooner.

import type { Api } from "./client";
import type { DictationEvent, Settings } from "./types";

/** How long the sample recogniser takes between words, in milliseconds. */
export const PACE = 350;

/** What the sample hears; "send" in it is text, as every word said is. */
export const SAID =
    "fix the redirect loop after login and add a test that signs in twice then send";

/** The languages the sample has a model for on the device, and the four that say what fails. */
export const SAMPLE_LANGUAGES = ["en-US", "en-GB", "de-DE", "fr-FR", "dd", "xx", "yy", "zz"];

/** How long a run in `yy` listens before its silence is said as it stops, in milliseconds. */
export const QUIET_ENOUGH = 4000;

/** How a sample run that listens goes: hearing `SAID`, or only silence, or refused at once. */
type Hearing = "words" | "silence" | "dictation_off";

/** How a run in the language the settings name goes, once it listens. */
function hearingFor(settings: Settings): Hearing {
    switch (settings.voice_language) {
        case "yy":
            return "silence";
        case "dd":
            return "dictation_off";
        default:
            return "words";
    }
}

/** What a run in `language` says instead of listening, if it cannot. */
function refusal(settings: Settings): DictationEvent | null {
    if (!settings.voice_input) {
        return { kind: "unavailable" };
    }
    if (settings.voice_language === "xx") {
        return { kind: "no_local_model", language: "xx" };
    }
    return settings.voice_language === "zz" ? { kind: "refused", what: "microphone" } : null;
}

/** The first `count` words of `SAID`, as a recogniser has them before it is done. */
function heardSoFar(count: number): string {
    return SAID.split(" ").slice(0, count).join(" ");
}

/** What it heard, as a recogniser finishes it: with a full stop. */
function finished(text: string): string {
    return text === "" ? "" : `${text}.`;
}

/** A run of the sample recogniser: its timer, the words it heard, and how long it heard nothing. */
interface Run {
    timer: ReturnType<typeof setInterval>;
    words: number;
    hearing: Hearing;
    /** When it started listening, as `Date.now()` gives it. */
    since: number;
}

/** The sample recogniser, which says what it hears to `say`, as the app sends it on. */
class MockDictation {
    // The run going, and a run started that does not listen yet.
    private run: Run | null = null;
    private starting: ReturnType<typeof setTimeout> | null = null;

    constructor(
        private readonly settings: () => Settings,
        private readonly say: (event: DictationEvent) => void,
    ) {}

    /** Starts a run, ending one already going, as the app does. */
    start() {
        this.end();
        const refused = refusal(this.settings());
        const hearing = hearingFor(this.settings());
        this.starting = setTimeout(() => {
            this.starting = null;
            if (refused === null) {
                this.listen(hearing);
                return;
            }
            this.say(refused);
            this.say({ kind: "ended" });
        }, PACE);
    }

    /** Ends the run: what it heard once more, finished, then `ended`. */
    end() {
        if (this.starting !== null) {
            clearTimeout(this.starting);
            this.starting = null;
            this.say({ kind: "ended" });
        }
        const { run } = this;
        if (run === null) {
            return;
        }
        clearInterval(run.timer);
        this.run = null;
        const last = heardSoFar(run.words);
        if (last !== "") {
            this.say({ kind: "text", text: finished(last) });
        }
        if (run.hearing === "silence" && Date.now() - run.since >= QUIET_ENOUGH) {
            this.say({ kind: "silent" });
        }
        this.say({ kind: "ended" });
    }

    private listen(hearing: Hearing) {
        const run: Run = {
            words: 0,
            hearing,
            since: Date.now(),
            timer: setInterval(() => this.hear(run), PACE),
        };
        this.run = run;
        this.say({ kind: "listening" });
    }

    // Silence is heard as nothing, until the run is stopped (`end`).
    private hear(run: Run) {
        if (run.hearing === "words") {
            this.hearWord(run);
        } else if (run.hearing === "dictation_off") {
            this.refusedMidway(run);
        }
    }

    /** The recogniser refused, as Apple's does with Dictation off: said, and the run ends. */
    private refusedMidway(run: Run) {
        clearInterval(run.timer);
        this.run = null;
        this.say({ kind: "dictation_off" });
        this.say({ kind: "ended" });
    }

    private hearWord(run: Run) {
        if (run.words < SAID.split(" ").length) {
            run.words += 1;
            this.say({ kind: "text", text: heardSoFar(run.words) });
        }
    }
}

/** Voice input, scripted, for the settings `settings` gives. */
export function dictationApi(
    settings: () => Settings,
): Pick<
    Api,
    "dictationAvailable" | "dictationLanguages" | "dictationStart" | "dictationStop" | "onDictation"
> {
    const listeners = new Set<(event: DictationEvent) => void>();
    const recogniser = new MockDictation(settings, (event) => {
        for (const listener of listeners) {
            listener(event);
        }
    });
    return {
        dictationAvailable: async () => true,
        // Asked of the recogniser in the app, which takes a moment.
        dictationLanguages: async () => {
            await new Promise((resolve) => setTimeout(resolve, PACE * 3));
            return [...SAMPLE_LANGUAGES];
        },
        dictationStart: async () => recogniser.start(),
        dictationStop: async () => {
            setTimeout(() => recogniser.end(), PACE / 2);
        },
        onDictation: async (listener) => {
            listeners.add(listener);
            return () => listeners.delete(listener);
        },
    };
}
