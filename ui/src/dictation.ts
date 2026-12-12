import type { DictationEvent } from "./api/types";
import type { PromptBox } from "./promptBox";

// Voice input into a message box (`ComposerBox`): where the words a run hears go in its draft,
// how a run goes from asked for to ended, and what is said under its box when it could not
// listen. Pure, so it can be tested; the store holds what these decide and does what they ask.
//
// Speech is recognised on the Mac, in a process of the app's own (`dictation.rs` in the core):
// the window only hears what a run says and edits drafts. Nothing is ever sent by itself, and
// saying "send" is text. What is sent is what the box showed: once its draft goes, or its box
// leaves the screen, the run is stopped and nothing it says after that is placed.
//
// One run at a time in a window. The events name no run, so a run asked for while the last one
// is still ending waits for that one's `ended`, which is always a run's last word: what the old
// one says is never taken for the new one's.

/** The box a run writes into: a session's, by its id, or New task's, by its repository. */
export type DictationTarget = { session: number } | { newTask: string };

/** Whether `a` and `b` are the same box. */
export function sameTarget(a: DictationTarget, b: DictationTarget): boolean {
    if ("session" in a) {
        return "session" in b && a.session === b.session;
    }
    return "newTask" in b && a.newTask === b.newTask;
}

/** The box as the shortcuts name the one on screen (`promptBox`). */
export function boxOf(target: DictationTarget): PromptBox {
    return "session" in target ? target.session : "new-task";
}

/**
 * Where a run's words stand in its draft: `placed` between `before` and `after`, the words
 * with the spaces put around them. Before any words, `placed` is what was selected where the
 * run started, which the first words take the place of, as typing would.
 */
export interface Placing {
    before: string;
    placed: string;
    after: string;
    /**
     * How many of what the run heard are the user's now, as words: they edited the words
     * placed, so what is heard after those goes in where their caret is.
     */
    given: number;
    /** How many words what the run heard held when `placed` was placed. */
    heard: number;
}

/** Where a run starting in a box holding `draft` places its words: over `selection`, or at the end. */
export function placingAt(draft: string, selection: [number, number] | null): Placing {
    const start = Math.min(selection?.[0] ?? draft.length, draft.length);
    const end = Math.min(Math.max(selection?.[1] ?? draft.length, start), draft.length);
    return {
        before: draft.slice(0, start),
        placed: draft.slice(start, end),
        after: draft.slice(end),
        given: 0,
        heard: 0,
    };
}

/** A box's text with a run's words in it, where the caret goes (after them), and where they stand. */
export interface Placed {
    value: string;
    caret: number;
    placing: Placing;
}

/** How many words `text` holds. */
function wordCount(text: string): number {
    return text.match(/\S+/g)?.length ?? 0;
}

/** What `text` says from its word number `count` on, as it says it; empty past its end. */
function wordsFrom(text: string, count: number): string {
    const first = [...text.matchAll(/\S+/g)][count];
    return first === undefined ? "" : text.slice(first.index).trimEnd();
}

/**
 * Where the words placed last stand in `draft`, which may have been edited beside them: `null`
 * when they or what touches them was edited, which makes them the user's. Text typed right
 * against them, where the caret is left after them, is taken as more of the user's words.
 */
function located(draft: string, placing: Placing): Placing | null {
    const { before, placed, after } = placing;
    if (draft.startsWith(before + placed)) {
        const now = draft.slice(before.length + placed.length);
        const typedAgainst = now.length > after.length && now.endsWith(after);
        return typedAgainst ? null : { ...placing, after: now };
    }
    if (draft.endsWith(placed + after)) {
        const now = draft.slice(0, draft.length - placed.length - after.length);
        const typedAgainst = now.length > before.length && now.startsWith(before);
        return typedAgainst ? null : { ...placing, before: now };
    }
    return null;
}

/** Where words go once the user made those placed last their own: at `caret`, or the end. */
function handedOver(draft: string, placing: Placing, caret: number | null): Placing {
    const at = Math.min(caret ?? draft.length, draft.length);
    const { heard } = placing;
    return { before: draft.slice(0, at), placed: "", after: draft.slice(at), given: heard, heard };
}

/**
 * Whether words placed after `before` need a space first: after a word or a closing mark, never
 * after a space, an opening bracket or an opening quote. A straight quote opens where it starts
 * the text or follows a space or an opening bracket, and closes after anything else.
 */
function spaceBefore(before: string): boolean {
    if (!/\S$/.test(before) || /[([{“‘«„‚]$/.test(before)) {
        return false;
    }
    return !/(^|[\s([{])["']$/.test(before);
}

/**
 * `draft` with `transcript`, all a run heard so far, in place of what it placed last, a space
 * before it where the text before ends in a word (`spaceBefore`), and one after it where a word
 * follows. Where the user edited the words placed last meanwhile, they are the user's from then
 * on, and what is heard after them goes in at `caret`, where the box's caret stands (the end
 * where it is not known). The caret goes after the words.
 */
export function placeWords(
    draft: string,
    placing: Placing,
    transcript: string,
    caret: number | null,
): Placed {
    const here = located(draft, placing) ?? handedOver(draft, placing, caret);
    const words = wordsFrom(transcript, here.given);
    if (words === "") {
        return { value: draft, caret: here.before.length + here.placed.length, placing: here };
    }
    const lead = spaceBefore(here.before) ? " " : "";
    const trail = /^[\p{L}\p{N}([{]/u.test(here.after) ? " " : "";
    const placed = `${lead}${words}${trail}`;
    return {
        value: here.before + placed + here.after,
        caret: here.before.length + lead.length + words.length,
        placing: { ...here, placed, heard: wordCount(transcript) },
    };
}

/** How a run stands: starting until it listens, and stopping once asked to, until it ends. */
export type RunPhase = "starting" | "listening" | "stopping";

/** A run of voice input, in one box. */
export interface DictationRun {
    target: DictationTarget;
    phase: RunPhase;
    /** Whether it was started by holding the key to talk, which letting go of stops. */
    byHold: boolean;
    /** Whether what it says is left unplaced: its draft was sent, or its box left the screen. */
    dropped: boolean;
    placing: Placing;
    /** Where the box's caret stands, for words heard after an edit; `null` where not known. */
    caret: number | null;
    /** The box's text as the run last left it, and where the caret goes in it then. */
    shown: { value: string; caret: number } | null;
}

/** A run asked for: its box, what was selected in it, and whether it is held to talk. */
export interface DictationAsk {
    target: DictationTarget;
    /** What was selected where the words go; `null` for the end, as in a box without focus. */
    selection: [number, number] | null;
    byHold: boolean;
}

/** Voice input in a window: the run going, and a run asked for while it was ending. */
export interface Dictation {
    run: DictationRun | null;
    next: DictationAsk | null;
}

/** No voice input: none going, none asked for. */
export const NO_DICTATION: Dictation = { run: null, next: null };

/** What a change of voice input asks the app to do. */
export interface DictationChange {
    dictation: Dictation;
    /** Whether to start listening now (`dictationStart`). */
    start: boolean;
    /** Whether to stop listening now (`dictationStop`). */
    stop: boolean;
}

/** Whether a run in `target`'s box is on: going, or asked for, and not being stopped. */
export function dictatingIn(now: Dictation, target: DictationTarget): boolean {
    const { run, next } = now;
    const going = run !== null && run.phase !== "stopping" && sameTarget(run.target, target);
    return going || (next !== null && sameTarget(next.target, target));
}

/** A run starting as `ask` says, in a box holding `draft`. */
function runFor(ask: DictationAsk, draft: string): DictationRun {
    return {
        target: ask.target,
        phase: "starting",
        byHold: ask.byHold,
        dropped: false,
        placing: placingAt(draft, ask.selection),
        caret: ask.selection?.[1] ?? null,
        shown: null,
    };
}

/**
 * Voice input once run `ask` is asked for, in a box holding `draft`: started at once, or, while
 * a run is going, after that one, which is asked to stop and keeps its words.
 */
export function asked(now: Dictation, ask: DictationAsk, draft: string): DictationChange {
    const { run } = now;
    if (run === null) {
        return { dictation: { run: runFor(ask, draft), next: null }, start: true, stop: false };
    }
    const stop = run.phase !== "stopping";
    return { dictation: { run: { ...run, phase: "stopping" }, next: ask }, start: false, stop };
}

/**
 * Voice input once stopped in `target`'s box, or in any with `null`: the run there asked to
 * stop, and a run asked for there not started. `drop` leaves unplaced what the run says from
 * then on, for a draft sent or a box gone.
 */
export function stopped(
    now: Dictation,
    target: DictationTarget | null,
    drop: boolean,
): DictationChange {
    const here = (other: DictationTarget) => target === null || sameTarget(other, target);
    const next = now.next !== null && here(now.next.target) ? null : now.next;
    const { run } = now;
    if (run === null || !here(run.target)) {
        const dictation = next === now.next ? now : { run, next };
        return { dictation, start: false, stop: false };
    }
    const stop = run.phase !== "stopping";
    const stopping: DictationRun = { ...run, phase: "stopping", dropped: run.dropped || drop };
    return { dictation: { run: stopping, next }, start: false, stop };
}

/**
 * Voice input once the key held to talk is let go of: a run started by holding it stopped, and
 * one asked for by holding it not started.
 */
export function letGo(now: Dictation): DictationChange {
    const next = now.next?.byHold === true ? null : now.next;
    const { run } = now;
    if (run?.byHold !== true || run.phase === "stopping") {
        const dictation = next === now.next ? now : { run, next };
        return { dictation, start: false, stop: false };
    }
    return { dictation: { run: { ...run, phase: "stopping" }, next }, start: false, stop: true };
}

/** Voice input with the runs in the boxes of sessions `ids`, which are gone, left unplaced. */
export function droppedFor(now: Dictation, ids: number[]): Dictation {
    const gone = (target: DictationTarget) => "session" in target && ids.includes(target.session);
    const { run, next } = now;
    return {
        run: run !== null && gone(run.target) ? { ...run, dropped: true } : run,
        next: next !== null && gone(next.target) ? null : next,
    };
}

/** Voice input with where the caret of `target`'s box stands noted, for words after an edit. */
export function caretNoted(now: Dictation, target: DictationTarget, at: number): Dictation {
    const { run } = now;
    if (run === null || run.caret === at || !sameTarget(run.target, target)) {
        return now;
    }
    return { ...now, run: { ...run, caret: at } };
}

/** What a run could not do, said under its box. */
export interface DictationNotice {
    target: DictationTarget;
    text: string;
}

/** The notice under a box, unless it is the box of one of sessions `ids`, which are gone. */
export function noticeKept(notice: DictationNotice | null, ids: number[]): DictationNotice | null {
    const target = notice?.target;
    return target !== undefined && "session" in target && ids.includes(target.session)
        ? null
        : notice;
}

/** What hearing an event of the run going asks for. */
export interface Heard {
    dictation: Dictation;
    /** The new text of the run's box, if it changes. */
    text: { target: DictationTarget; value: string } | null;
    /** What to say under the run's box, if anything. */
    notice: DictationNotice | null;
    /** A run to start now, asked for while the one that ended was ending. */
    start: DictationAsk | null;
}

/**
 * What `event` makes of voice input, the run's box holding `draft`: words placed, unless the
 * run's words are dropped; what it could not do said; its end, and the run asked for after it
 * started. An event with no run going, as after the window started again, is passed over.
 */
export function heard(now: Dictation, event: DictationEvent, draft: string): Heard {
    const nothing: Heard = { dictation: now, text: null, notice: null, start: null };
    const { run } = now;
    if (run === null) {
        return nothing;
    }
    switch (event.kind) {
        case "listening": {
            const phase = run.phase === "starting" ? "listening" : run.phase;
            return { ...nothing, dictation: { ...now, run: { ...run, phase } } };
        }
        case "text":
            return run.dropped ? nothing : wordsHeard(now, run, event.text, draft);
        case "ended":
            return { ...nothing, dictation: NO_DICTATION, start: now.next };
        default: {
            // No words placed: no `text` brought any, nor did the user take any over.
            const text = noticeFor(event, run.placing.heard === 0);
            const notice = run.dropped || text === null ? null : { target: run.target, text };
            return { ...nothing, notice };
        }
    }
}

/** The words of `transcript` placed in `run`'s box, which holds `draft`. */
function wordsHeard(now: Dictation, run: DictationRun, transcript: string, draft: string): Heard {
    const placed = placeWords(draft, run.placing, transcript, run.caret);
    const shown = { value: placed.value, caret: placed.caret };
    const going: DictationRun = { ...run, placing: placed.placing, caret: placed.caret, shown };
    // A run asked for in the same box goes on after these words.
    const { next } = now;
    const after: [number, number] = [placed.caret, placed.caret];
    const nextAfter = next !== null && sameTarget(next.target, run.target);
    return {
        dictation: { run: going, next: nextAfter ? { ...next, selection: after } : next },
        text: placed.value === draft ? null : { target: run.target, value: placed.value },
        notice: null,
        start: null,
    };
}

/** The language `id` (BCP-47) by its English name, such as "British English"; itself if unknown. */
export function languageName(id: string): string {
    if (id === "") {
        return "the system's language";
    }
    try {
        return new Intl.DisplayNames(["en"], { type: "language" }).of(id) ?? id;
    } catch {
        return id;
    }
}

/**
 * The languages voice input is offered in, as the settings' menu lists them: the system's
 * first, then `ids` by their names, with `current` among them where it is not.
 */
export function languageChoices(ids: string[], current: string): [string, string][] {
    const listed = current === "" || ids.includes(current) ? ids : [...ids, current];
    const named = listed.map((id): [string, string] => [id, languageName(id)]);
    named.sort(([, a], [, b]) => a.localeCompare(b));
    return [["", "The system's"], ...named];
}

/** `text` as a sentence: with a full stop at its end where it has none. */
function sentence(text: string): string {
    const said = text.trim();
    return /[.!?…]$/.test(said) ? said : `${said}.`;
}

/**
 * What is said under the box when a run could not listen, and how to allow what was refused;
 * `null` for an event that says nothing of the kind. A run whose microphone macOS refused hears
 * silence rather than being told so, and ends as failed, such as with no speech detected: a run
 * that failed `heardNothing` points at the microphone's permission too.
 */
export function noticeFor(event: DictationEvent, heardNothing = false): string | null {
    switch (event.kind) {
        case "refused":
            return event.what === "microphone"
                ? "Swarmed may not use the microphone. Allow it in System Settings › Privacy & Security › Microphone, then try again."
                : "Swarmed may not use speech recognition. Allow it in System Settings › Privacy & Security › Speech Recognition, then try again.";
        case "no_local_model":
            return `This Mac has no model to recognise ${languageName(event.language)} on the device, and voice input sends nothing away. Turning on Dictation for that language in System Settings › Keyboard downloads one; or choose another language for voice input in Settings.`;
        case "unavailable":
            return "Speech recognition is not available on this Mac right now, so voice input cannot listen.";
        case "failed":
            return heardNothing
                ? `Voice input stopped: ${sentence(event.reason)} It heard nothing, which is what macOS gives an app that may not use the microphone: check System Settings › Privacy & Security › Microphone, then try again.`
                : `Voice input stopped: ${sentence(event.reason)}`;
        default:
            return null;
    }
}
