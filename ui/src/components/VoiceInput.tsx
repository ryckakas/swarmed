import { type KeyboardEvent, type RefObject, useEffect, useLayoutEffect, useRef } from "react";
import { api } from "../api";
import { boxOf, type DictationTarget, dictatingIn, sameTarget } from "../dictation";
import { writtenHotkey } from "../hotkeys";
import { useStore } from "../store";

/** What a message box does with voice input: as `useVoiceInput` gives it. */
export interface VoiceInput {
    /**
     * Whether the box offers it: this Mac can listen, it is turned on, and the box has a target;
     * `null` while that is still being read as the window starts, when the box keeps its room.
     */
    offered: boolean | null;
    /** Whether a run is on in this box: listening, or about to. */
    on: boolean;
    /** Starts a run at the caret, or stops the one on; `byHold` for the key held to talk. */
    toggle(byHold: boolean): void;
    /** Takes Esc while a run is on, which stops it and keeps its words; whether it took the key. */
    onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>): boolean;
    /**
     * `send` as the box's draft goes: a run there stops first, and nothing it hears after is
     * placed, so what goes is what the box showed. An empty box sends nothing, and listens on.
     */
    sending(send: () => void, canSend: boolean): () => void;
    /** Notes where the caret stands, for words heard after an edit. */
    noteCaret(box: HTMLTextAreaElement): void;
}

/**
 * Starts a run in `into`'s box `box`, at its caret if it has the keyboard, else at its end, or
 * stops the one on there.
 */
function toggled(into: DictationTarget, box: HTMLTextAreaElement | null, byHold: boolean) {
    const store = useStore.getState();
    if (dictatingIn(store.dictation, into)) {
        store.stopDictation(api, into, false);
        return;
    }
    const focused = box !== null && document.activeElement === box;
    const selection: [number, number] | null = focused
        ? [box.selectionStart, box.selectionEnd]
        : null;
    store.dictate(api, { target: into, selection, byHold });
}

/** Stops the run in `into`'s box, if there is one; `drop` leaves what it says after unplaced. */
function stopIn(into: DictationTarget | undefined, drop: boolean) {
    if (into !== undefined) {
        useStore.getState().stopDictation(api, into, drop);
    }
}

/**
 * Puts the caret of `box`, which shows `value`, after the words just heard there, if it has the
 * keyboard and shows what the run left in it.
 */
function caretAfterWords(into: DictationTarget, box: HTMLTextAreaElement | null, value: string) {
    const { run } = useStore.getState().dictation;
    const shown = run !== null && sameTarget(run.target, into) ? run.shown : null;
    if (shown?.value === value && box !== null && document.activeElement === box) {
        box.setSelectionRange(shown.caret, shown.caret);
    }
}

/**
 * The run in the box of `target` (by `key`, what it names) stopped when the box leaves the
 * screen, or is drawn for another, with what it says after left unplaced: its words have
 * nowhere to go. Stopped too, keeping its words, once voice input is no longer `offered`, which
 * takes its button away: nothing listens that is not shown. And a run the key held to talk asked
 * for, taken if it is for this box.
 */
function useVoiceLifetime(
    key: string | null,
    current: RefObject<DictationTarget | undefined>,
    offered: boolean | null,
    toggle: (byHold: boolean) => void,
) {
    // biome-ignore lint/correctness/useExhaustiveDependencies: the target as it was, by what it names
    useEffect(() => {
        const into = current.current;
        return () => stopIn(into, true);
    }, [key]);
    // biome-ignore lint/correctness/useExhaustiveDependencies: as it is offered or not, in the box it is for
    useEffect(() => {
        if (offered === false) {
            stopIn(current.current, false);
        }
    }, [offered, key]);
    const asked = useStore((state) => state.dictationAsked);
    // biome-ignore lint/correctness/useExhaustiveDependencies: taken as an ask comes, by the toggle of the moment
    useEffect(() => {
        const into = current.current;
        const taken = asked && into ? useStore.getState().takeDictationAsk(boxOf(into)) : null;
        if (taken !== null) {
            toggle(taken.byHold);
        }
    }, [asked, key]);
}

/**
 * Voice input into the message box `own` of `target` (`dictation.ts`), which holds `value`:
 * whether it is offered and on, what the microphone and Esc do, the caret put after the words
 * heard, a run the key held to talk asked for taken, and the run stopped when the box leaves
 * the screen or its draft is sent. Without a target the box offers none.
 */
export function useVoiceInput(
    target: DictationTarget | undefined,
    own: RefObject<HTMLTextAreaElement | null>,
    value: string,
): VoiceInput {
    // A new target object comes with every draw; what it names is what counts.
    const key = target === undefined ? null : JSON.stringify(target);
    const current = useRef(target);
    current.current = target;
    const available = useStore((state) => state.dictationAvailable);
    const turnedOn = useStore((state) => state.settings?.voice_input ?? null);
    const on = useStore((state) => target !== undefined && dictatingIn(state.dictation, target));
    const toggle = (byHold: boolean) => {
        if (current.current !== undefined) {
            toggled(current.current, own.current, byHold);
        }
    };
    const known = available !== null && turnedOn !== null;
    const offered = target !== undefined && (known ? available && turnedOn : null);
    useVoiceLifetime(key, current, offered, toggle);
    useLayoutEffect(() => {
        if (current.current !== undefined) {
            caretAfterWords(current.current, own.current, value);
        }
    }, [value, own]);
    return {
        offered,
        on,
        toggle,
        ...keysAndSends(current, on),
    };
}

/** What Esc, sending and moving the caret do in the box of `current`, a run `on` there or not. */
function keysAndSends(
    current: RefObject<DictationTarget | undefined>,
    on: boolean,
): Pick<VoiceInput, "onKeyDown" | "sending" | "noteCaret"> {
    return {
        onKeyDown: (event) => {
            const takes = on && event.key === "Escape" && !event.nativeEvent.isComposing;
            if (takes) {
                event.preventDefault();
                stopIn(current.current, false);
            }
            return takes;
        },
        sending: (send, canSend) => () => {
            stopIn(canSend ? current.current : undefined, true);
            send();
        },
        noteCaret: (box) => {
            if (on && current.current !== undefined) {
                useStore.getState().noteDictationCaret(current.current, box.selectionEnd);
            }
        },
    };
}

/**
 * `send` for a button beside `target`'s box that takes its draft, as Send later's clock does:
 * the run there stops first, and nothing it hears after is placed, as for the box's own sends
 * (`VoiceInput.sending`). Nothing where there is nothing to send.
 */
export function voiceDropped(
    target: DictationTarget,
    send: (() => void) | undefined,
): (() => void) | undefined {
    return (
        send &&
        (() => {
            stopIn(target, true);
            send();
        })
    );
}

/**
 * The microphone beside Attach files: pressed, the box listens, pulsing while it does, and
 * still again once it stops. Keeps the keyboard where it is, so the words go in at the caret.
 */
export function VoiceButton({ voice }: { voice: VoiceInput }) {
    // Its room is kept while whether it is offered is read, so nothing moves when it comes.
    if (voice.offered === null) {
        return <span className="icon-picker voice-held" aria-hidden="true" />;
    }
    if (!voice.offered) {
        return null;
    }
    const held = writtenHotkey("dictate");
    const title = voice.on
        ? "Stop voice input: what was heard stays in the box (Esc)"
        : `Voice input: say what to write, recognised on this Mac, and send it when you are ready. Again or Esc to stop; or hold ${held} while you speak.`;
    return (
        <button
            type="button"
            className="icon-picker voice-button"
            aria-label="Voice input"
            aria-pressed={voice.on}
            title={title}
            // Keeps the text box focused, so the words go in at its caret.
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => voice.toggle(false)}
        >
            <svg viewBox="0 0 16 16" aria-hidden="true">
                <MicrophoneIcon />
            </svg>
        </button>
    );
}

/** A microphone, in the 16 by 16 drawing the box's icons share. */
export function MicrophoneIcon() {
    return (
        <>
            <rect x="6" y="2" width="4" height="7.5" rx="2" />
            <path d="M3.5 7.5a4.5 4.5 0 0 0 9 0M8 12v2.5" />
        </>
    );
}

/** What the last run of voice input in `target`'s box could not do, said under the box. */
export function VoiceNotice({ target }: { target: DictationTarget }) {
    const notice = useStore((state) => state.dictationNotice);
    const dismiss = useStore((state) => state.dismissDictationNotice);
    if (notice === null || !sameTarget(notice.target, target)) {
        return null;
    }
    return (
        <p className="voice-notice" role="status">
            <span>{notice.text}</span>
            <button type="button" className="button" onClick={dismiss}>
                Dismiss
            </button>
        </p>
    );
}
