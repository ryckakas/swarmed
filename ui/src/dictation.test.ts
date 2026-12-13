import { describe, expect, it } from "vitest";
import {
    asked,
    boxOf,
    caretNoted,
    type Dictation,
    type DictationAsk,
    type DictationTarget,
    dictatingIn,
    droppedFor,
    heard,
    languageChoices,
    languageName,
    letGo,
    NO_DICTATION,
    noticeFor,
    noticeKept,
    placeWords,
    placingAt,
    sameTarget,
    stopped,
} from "./dictation";

const box: DictationTarget = { session: 7 };
const other: DictationTarget = { newTask: "storefront" };

/** What `transcripts` make of `draft` in turn, from a run started over `selection`. */
function dictated(draft: string, selection: [number, number] | null, transcripts: string[]) {
    let placing = placingAt(draft, selection);
    let value = draft;
    let caret = 0;
    for (const transcript of transcripts) {
        const placed = placeWords(value, placing, transcript, null);
        ({ value, caret, placing } = placed);
    }
    return { value, caret };
}

describe("placing what is heard", () => {
    it("puts the words at the caret, with a space before them after a word, and the caret after them", () => {
        expect(dictated("Fix the bug", null, ["in login"])).toEqual({
            value: "Fix the bug in login",
            caret: 20,
        });
    });

    it("needs no space at the start of the box or after one", () => {
        expect(dictated("", null, ["hello"]).value).toBe("hello");
        expect(dictated("Say ", null, ["hello"]).value).toBe("Say hello");
        expect(dictated("Line\n", null, ["hello"]).value).toBe("Line\nhello");
    });

    it("needs no space after an opening bracket or quote, and one after a closing quote", () => {
        for (const opening of ["(", "[", "{", '"', "'", "“", "‘", "«", "„"]) {
            expect(dictated(`Say ${opening}`, null, ["hello"]).value, opening).toBe(
                `Say ${opening}hello`,
            );
        }
        expect(dictated('"', null, ["hello"]).value).toBe('"hello');
        expect(dictated('Say "hi"', null, ["hello"]).value).toBe('Say "hi" hello');
        expect(dictated("Say ‘hi’", null, ["hello"]).value).toBe("Say ‘hi’ hello");
        expect(dictated("the user's", null, ["name"]).value).toBe("the user's name");
    });

    it("keeps the text around them, with a space after them before a word", () => {
        // The caret after "Fix ", before "now".
        const placed = dictated("Fix now", [4, 4], ["the redirect"]);
        expect(placed.value).toBe("Fix the redirect now");
        expect(placed.caret).toBe("Fix the redirect".length);
        // No space before punctuation.
        expect(dictated("Fix, now", [3, 3], ["it"]).value).toBe("Fix it, now");
    });

    it("replaces what it placed last with each transcript, which is all that was heard", () => {
        expect(dictated("Note:", null, ["hello", "hello word", "Hello world."]).value).toBe(
            "Note: Hello world.",
        );
    });

    it("takes the place of what was selected, as typing does", () => {
        expect(dictated("Fix the bug now", [8, 11], ["crash"]).value).toBe("Fix the crash now");
    });

    it("keeps what is selected while nothing was heard", () => {
        expect(dictated("Fix the bug", [4, 7], [""]).value).toBe("Fix the bug");
    });

    it("follows the words when text is typed before or after them, away from them", () => {
        let placed = placeWords("Fix", placingAt("Fix", null), "the bug", null);
        expect(placed.value).toBe("Fix the bug");
        // Typed at the very start, away from the words.
        placed = placeWords(`Please f${placed.value.slice(1)}`, placed.placing, "the bug now", 0);
        expect(placed.value).toBe("Please fix the bug now");
        const middle = placeWords("A B", placingAt("A B", [1, 1]), "x", null);
        expect(middle.value).toBe("A x B");
        // Typed at the very end, away from the words.
        const later = placeWords(`${middle.value}!`, middle.placing, "x y", null);
        expect(later.value).toBe("A x y B!");
    });

    it("hands the words over once the user edits them, and goes on at the caret", () => {
        const first = placeWords("Fix", placingAt("Fix", null), "the bug", null);
        expect(first.value).toBe("Fix the bug");
        // The user changed "bug" to "crash", and left the caret at the end.
        const edited = "Fix the crash";
        const next = placeWords(edited, first.placing, "the bug in login", edited.length);
        expect(next.value).toBe("Fix the crash in login");
        // Later transcripts replace only what came after the user's own words.
        const last = placeWords(next.value, next.placing, "the bug in the login page", null);
        expect(last.value).toBe("Fix the crash in the login page");
    });

    it("takes text typed right against the words as more of the user's", () => {
        const first = placeWords("", placingAt("", null), "hello", null);
        // Typed at the caret, right after the words.
        const typed = `${first.value} there`;
        const next = placeWords(typed, first.placing, "hello and more", typed.length);
        expect(next.value).toBe("hello there and more");
    });

    it("goes on at the end where the caret is not known", () => {
        const first = placeWords("Fix it", placingAt("Fix it", [3, 3]), "now", null);
        expect(first.value).toBe("Fix now it");
        const next = placeWords("Fix NOW it", first.placing, "now please", null);
        expect(next.value).toBe("Fix NOW it please");
    });
});

const ask = (target: DictationTarget = box, byHold = false): DictationAsk => ({
    target,
    selection: null,
    byHold,
});

/** Voice input with a run going in `box`, heard `listening`. */
function listening(byHold = false): Dictation {
    const started = asked(NO_DICTATION, ask(box, byHold), "Fix").dictation;
    return heard(started, { kind: "listening" }, "Fix").dictation;
}

describe("a run, from asked for to ended", () => {
    it("starts at once when none is going, and listens", () => {
        const change = asked(NO_DICTATION, ask(), "Fix");
        expect(change.start).toBe(true);
        expect(change.dictation.run?.phase).toBe("starting");
        expect(dictatingIn(change.dictation, box)).toBe(true);
        expect(dictatingIn(change.dictation, other)).toBe(false);
        expect(listening().run?.phase).toBe("listening");
    });

    it("places what is heard in its box, and where the caret goes", () => {
        const said = heard(listening(), { kind: "text", text: "the bug" }, "Fix");
        expect(said.text).toEqual({ target: box, value: "Fix the bug" });
        expect(said.dictation.run?.shown).toEqual({ value: "Fix the bug", caret: 11 });
    });

    it("keeps the last words of a run asked to stop, until it ends", () => {
        const stop = stopped(listening(), box, false);
        expect(stop.stop).toBe(true);
        expect(dictatingIn(stop.dictation, box)).toBe(false);
        const said = heard(stop.dictation, { kind: "text", text: "the bug." }, "Fix");
        expect(said.text?.value).toBe("Fix the bug.");
        const ended = heard(said.dictation, { kind: "ended" }, "Fix the bug.");
        expect(ended.dictation).toEqual(NO_DICTATION);
        expect(ended.start).toBeNull();
    });

    it("places nothing more once dropped, as when its draft was sent", () => {
        const sent = stopped(listening(), box, true).dictation;
        const said = heard(sent, { kind: "text", text: "the bug" }, "");
        expect(said.text).toBeNull();
        expect(heard(sent, { kind: "failed", reason: "gone" }, "").notice).toBeNull();
    });

    it("asks the app to stop once", () => {
        const once = stopped(listening(), null, false).dictation;
        expect(stopped(once, box, true).stop).toBe(false);
        expect(stopped(once, box, true).dictation.run?.dropped).toBe(true);
    });

    it("leaves a run in another box alone, as it was", () => {
        const now = listening();
        const change = stopped(now, other, true);
        expect(change.stop).toBe(false);
        expect(change.dictation).toBe(now);
        expect(letGo(now).dictation).toBe(now);
    });

    it("starts a run asked for while one was going only once that one ended", () => {
        const change = asked(listening(), ask(other), "");
        expect(change).toMatchObject({ start: false, stop: true });
        expect(dictatingIn(change.dictation, other)).toBe(true);
        expect(dictatingIn(change.dictation, box)).toBe(false);
        const ended = heard(change.dictation, { kind: "ended" }, "Fix");
        expect(ended.start).toEqual(ask(other));
    });

    it("goes on after the words placed last, asked again in the same box", () => {
        const again = asked(listening(), { target: box, selection: [0, 0], byHold: false }, "");
        const said = heard(again.dictation, { kind: "text", text: "now" }, "Fix");
        expect(said.dictation.next?.selection).toEqual([7, 7]);
    });

    it("stops only a run held to talk when the key is let go of", () => {
        expect(letGo(listening(false))).toMatchObject({ stop: false });
        const held = letGo(listening(true));
        expect(held.stop).toBe(true);
        expect(held.dictation.run?.phase).toBe("stopping");
        const waiting = asked(listening(false), ask(other, true), "").dictation;
        expect(letGo(waiting).dictation.next).toBeNull();
    });

    it("drops the run of a session that is gone", () => {
        const gone = droppedFor(listening(), [7]);
        expect(gone.run?.dropped).toBe(true);
        expect(droppedFor(listening(), [8]).run?.dropped).toBe(false);
    });

    it("forgets the notice of a session that is gone", () => {
        const notice = { target: box, text: "refused" };
        expect(noticeKept(notice, [7])).toBeNull();
        expect(noticeKept(notice, [8])).toBe(notice);
        expect(noticeKept({ target: other, text: "refused" }, [7])?.text).toBe("refused");
    });

    it("notes the caret of its own box only", () => {
        expect(caretNoted(listening(), box, 2).run?.caret).toBe(2);
        const now = listening();
        expect(caretNoted(now, other, 2)).toBe(now);
    });

    it("passes over what is heard with no run going", () => {
        const said = heard(NO_DICTATION, { kind: "text", text: "stray" }, "");
        expect(said).toEqual({ dictation: NO_DICTATION, text: null, notice: null, start: null });
    });

    it("says a failure as it is, words heard or not", () => {
        const failed = heard(listening(), { kind: "failed", reason: "No speech detected" }, "Fix");
        expect(failed.notice?.text).toBe("Voice input stopped: No speech detected.");
        const said = heard(listening(), { kind: "text", text: "the bug" }, "Fix").dictation;
        const after = heard(said, { kind: "failed", reason: "No speech detected." }, "Fix the bug");
        expect(after.notice?.text).toBe("Voice input stopped: No speech detected.");
    });

    it("says under its box what it could not do", () => {
        const said = heard(listening(), { kind: "refused", what: "microphone" }, "");
        expect(said.notice?.target).toEqual(box);
        expect(said.notice?.text).toContain("Privacy & Security › Microphone");
    });
});

describe("boxes", () => {
    it("tells boxes apart and names them as the shortcuts do", () => {
        expect(sameTarget(box, { session: 7 })).toBe(true);
        expect(sameTarget(box, { session: 8 })).toBe(false);
        expect(sameTarget(box, other)).toBe(false);
        expect(sameTarget(other, { newTask: "storefront" })).toBe(true);
        expect(boxOf(box)).toBe(7);
        expect(boxOf(other)).toBe("new-task");
    });
});

describe("what is said", () => {
    it("says how to allow what was refused, and where a model comes from", () => {
        expect(noticeFor({ kind: "refused", what: "speech_recognition" })).toContain(
            "System Settings › Privacy & Security › Speech Recognition",
        );
        expect(noticeFor({ kind: "no_local_model", language: "de-DE" })).toContain(
            "German (Germany)",
        );
        expect(noticeFor({ kind: "no_local_model", language: "de-DE" })).toContain(
            "System Settings › Keyboard",
        );
        expect(noticeFor({ kind: "unavailable" })).not.toBeNull();
        expect(noticeFor({ kind: "dictation_off" })).toBe(
            "Voice input needs Dictation on: System Settings › Keyboard › Dictation. Siri can stay off, and you don't need the Dictation key.",
        );
        expect(noticeFor({ kind: "silent" })).toBe(
            "Voice input got only silence from the microphone. Check that Swarmed may use it (System Settings › Privacy & Security › Microphone) and which input System Settings › Sound uses.",
        );
        expect(noticeFor({ kind: "failed", reason: "the recogniser quit" })).toBe(
            "Voice input stopped: the recogniser quit.",
        );
        expect(noticeFor({ kind: "listening" })).toBeNull();
        expect(noticeFor({ kind: "text", text: "send" })).toBeNull();
    });

    it("names languages, the system's first, the one chosen kept", () => {
        expect(languageName("en-GB")).toBe("British English");
        expect(languageName("")).toBe("the system's language");
        expect(languageChoices(["fr-FR", "en-GB"], "")).toEqual([
            ["", "The system's"],
            ["en-GB", "British English"],
            ["fr-FR", "French (France)"],
        ]);
        expect(languageChoices([], "de-DE")).toEqual([
            ["", "The system's"],
            ["de-DE", "German (Germany)"],
        ]);
    });
});
