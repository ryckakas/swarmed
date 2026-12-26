import {
    type KeyboardEvent,
    type RefObject,
    useEffect,
    useLayoutEffect,
    useRef,
    useState,
} from "react";
import { api } from "../api";
import { dialogStart } from "../dialogs";
import { ASKED, type Pairing, Pairings, type Shown, shownOf } from "../phonePairing";
import { countdown, PHONE_LABELS, secondsLeft } from "../remoteAccess";
import { pressMeant } from "../safePress";
import { useStore } from "../store";
import { useNow } from "../useNow";
import { Copyable } from "./Copyable";
import { Dialog } from "./Dialog";
import { QrCode } from "./QrCode";
import { SafePresses } from "./SafePresses";
import { Skeleton } from "./Skeleton";

/**
 * Pairs the phone app: the code to scan, then the number to compare and the user's answer. What it
 * shows at each stage is `shownOf`'s, and the words are the app's.
 *
 * - **Nothing in it moves,** whatever the stage: the square, the text and the row for Refuse and Pair
 *   keep their places (`app.css`), so that neither comes up where something else could be pressed.
 * - **Only a clear yes pairs.** Refuse and Pair are there only while a phone asks. Neither takes the
 *   keyboard by itself, which stays on Close, nor a press in its first moment (`SafePresses`).
 * - **One press of a key does one thing.** Pressed twice or held on Pair, Enter neither answers
 *   again nor closes the dialog before the user saw what came of the answer (`useKeyboardOnWayOut`).
 * - **Closing it in any way voids the code,** and the page keeps nothing of it.
 */
export function PhonePairingDialog({ onClose }: { onClose(): void }) {
    const { pairing, answer, again } = usePairing();
    const body = useRef<HTMLDivElement>(null);
    const onKeyDown = useKeyboardOnWayOut(body);
    const shown = shownOf(pairing);
    return (
        <Dialog title={PHONE_LABELS.pair} size="medium" onClose={onClose} onKeyDown={onKeyDown}>
            <div ref={body} className="phone-pairing">
                <div className="phone-pairing-square" data-holds={shown.square}>
                    <Square shown={shown} onAgain={again} />
                </div>
                <div className="phone-pairing-column">
                    <div className="phone-pairing-said">
                        <div
                            className="phone-pairing-stands"
                            role="status"
                            aria-busy={shown.said === null}
                        >
                            <h3 className="phone-pairing-heading">{shown.heading}</h3>
                            {shown.name !== null && <CallsItself name={shown.name} />}
                            {shown.said === null ? (
                                <Skeleton width="80%" />
                            ) : (
                                <p className="phone-pairing-words">{shown.said}</p>
                            )}
                        </div>
                        {shown.until !== null && <TimeLeft until={shown.until} />}
                        {shown.code !== null && (
                            <Copyable text={shown.code.code} className="phone-pairing-code">
                                <p className="mono phone-pairing-text">{shown.code.code}</p>
                            </Copyable>
                        )}
                    </div>
                    <p className="phone-pairing-refused" role="alert">
                        {pairing.refused}
                    </p>
                </div>
                <div className="phone-pairing-answers">
                    {shown.number !== null && (
                        <Answers number={shown.number} on={shown.answers} onAnswer={answer} />
                    )}
                </div>
            </div>
        </Dialog>
    );
}

/** The pairing this dialog is for, started as it opens and ended as it goes, however it does. */
function usePairing() {
    const [pairing, setPairing] = useState<Pairing>(ASKED);
    const open = useRef<Pairings | null>(null);
    useEffect(() => {
        const { report } = useStore.getState();
        const pairings = new Pairings(api, { show: setPairing, report });
        open.current = pairings;
        return () => pairings.close();
    }, []);
    return {
        pairing,
        answer: (yes: boolean) => open.current?.answer(yes),
        again: () => open.current?.again(),
    };
}

/**
 * Puts the keyboard back on Close whenever what had it is gone, as Pair is once a phone was paired:
 * from nowhere in the dialog, Enter would else press what comes next. Returns what stops a key that
 * was not meant for what it would press: one that repeats as it is held, and one on Close in the
 * first moment after the keyboard was put there, such as the second Enter of two on Pair. Esc is
 * neither, and closes the dialog at any time.
 */
function useKeyboardOnWayOut(body: RefObject<HTMLDivElement | null>) {
    const put = useRef<{ on: HTMLElement | null; since: number }>({ on: null, since: 0 });
    useLayoutEffect(() => {
        const dialog = body.current?.closest("dialog");
        // Not open yet: `Dialog` puts the keyboard on Close as it opens.
        if (!dialog?.open) {
            return;
        }
        const held = document.activeElement;
        if (held === null || held === dialog || !dialog.contains(held)) {
            const on = dialogStart((selector) => dialog.querySelector<HTMLElement>(selector));
            on?.focus();
            put.current = { on, since: performance.now() };
        }
    });
    return (event: KeyboardEvent) => {
        const presses = event.key === "Enter" || event.key === " ";
        const { on, since } = put.current;
        const early = event.target === on && !pressMeant(since, [], event.timeStamp);
        if (presses && (event.repeat || early)) {
            event.preventDefault();
        }
    };
}

/** What the square holds: always as large, whichever it is. */
function Square({ shown, onAgain }: { shown: Shown; onAgain(): void }) {
    switch (shown.square) {
        case "coming":
            return <Skeleton className="phone-pairing-coming" />;
        case "code":
            return <QrCode rows={shown.code?.qr ?? []} label="QR code for the phone app to scan" />;
        case "number_coming":
            return <Skeleton className="phone-pairing-number-coming" />;
        case "number":
            return (
                <span
                    className="mono phone-pairing-number"
                    role="img"
                    aria-label={[...(shown.number ?? "")].join(" ")}
                >
                    {shown.number}
                </span>
            );
        case "paired":
            return (
                <svg className="phone-pairing-done" viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M3 8.5 6.5 12 13 4.5" />
                </svg>
            );
        case "again":
            return (
                <button type="button" className="button" onClick={onAgain}>
                    New code
                </button>
            );
    }
}

/** What the phone calls itself, on one line: anyone can choose it, so it is said to be that. */
function CallsItself({ name }: { name: string }) {
    return (
        <p className="phone-pairing-name">
            It calls itself: <bdi>{name}</bdi>
        </p>
    );
}

/** How long the code, or the question, is still good for. By itself, as it draws every second. */
function TimeLeft({ until }: { until: NonNullable<Shown["until"]> }) {
    const now = useNow(true);
    return (
        <p className="phone-pairing-left" role="timer">
            {until.before}
            {countdown(secondsLeft(until.at, now))}
            {until.after}
        </p>
    );
}

/**
 * Refuse and Pair, as large as each other and side by side. They come up by themselves, so they take
 * no press in their first moment, by pointer or by key, and again as the question is asked again or
 * of another `number`. The pointer leaves the keyboard where it is, on Close. While an answer is on
 * its way they only look and say that they are off, and `Pairings` takes no other: disabled, the one
 * pressed would lose the keyboard to Close, and a second Enter would end the pairing.
 */
function Answers(props: { number: string; on: boolean; onAnswer(yes: boolean): void }) {
    const { number, on, onAnswer } = props;
    const button = (label: string, yes: boolean) => (
        <button
            type="button"
            className="button"
            aria-disabled={!on}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => onAnswer(yes)}
        >
            {label}
        </button>
    );
    return (
        <SafePresses off={!on} moved={number}>
            {button("Refuse", false)}
            {button("Pair", true)}
        </SafePresses>
    );
}
