// Voice input as the sample has it: no microphone, a script, sent as the app sends what its
// recogniser hears (`dictation.rs`). A run listens, hears `SAID` a word at a time, each time all
// it heard so far, and then listens on in silence until it is stopped, when it says what it
// heard once more, finished with a full stop, and ends. With voice input turned off it is
// unavailable; in the language `xx` there is no model on the device for it, and in `zz` the
// microphone is refused: each is said, and the run ends at once. In `yy` it listens and hears
// silence, as macOS has an app whose microphone it refused hear, and fails after `SILENCE` with
// no speech detected, which is how such a refusal reaches the window from the app.

import type { Api } from "./client";
import type { DictationEvent, Settings } from "./types";

/** How long the sample recogniser takes between words, in milliseconds. */
export const PACE = 350;

/** What the sample hears; "send" in it is text, as every word said is. */
export const SAID =
    "fix the redirect loop after login and add a test that signs in twice then send";

/** The languages the sample has a model for on the device, and the three that say what fails. */
export const SAMPLE_LANGUAGES = ["en-US", "en-GB", "de-DE", "fr-FR", "xx", "yy", "zz"];

/** How many of `PACE` a run in `yy` hears silence before it fails. */
export const SILENCE = 6;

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
    quiet: number;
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
        const silent = this.settings().voice_language === "yy";
        this.starting = setTimeout(() => {
            this.starting = null;
            if (refused === null) {
                this.listen(silent);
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
        this.say({ kind: "ended" });
    }

    private listen(silent: boolean) {
        const run: Run = {
            words: 0,
            quiet: 0,
            timer: setInterval(() => (silent ? this.hearSilence(run) : this.hearWord(run)), PACE),
        };
        this.run = run;
        this.say({ kind: "listening" });
    }

    private hearWord(run: Run) {
        if (run.words < SAID.split(" ").length) {
            run.words += 1;
            this.say({ kind: "text", text: heardSoFar(run.words) });
        }
    }

    // Silence for long enough, as a refused microphone gives: the run fails, and ends.
    private hearSilence(run: Run) {
        run.quiet += 1;
        if (run.quiet < SILENCE) {
            return;
        }
        clearInterval(run.timer);
        this.run = null;
        this.say({ kind: "failed", reason: "No speech detected" });
        this.say({ kind: "ended" });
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
