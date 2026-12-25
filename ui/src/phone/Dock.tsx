import { type RefObject, useLayoutEffect, useRef, useState } from "react";
import { Request } from "../components/Request";
import type { RequestItem } from "../pending";
import { useWords } from "../useWords";
import { type Buttons, buttonsHeld, firstSaid, shownAt } from "./docked";

/** What is asked under the title of each kind of request; the first found is taken. */
const ASKED = [".permission-what, .question-ask, .site-url", ".permission-why", ".permission-ask"];

/** The buttons of each kind of request. */
const BUTTONS = ".permission-actions, .question-foot";

interface Props {
    /** What the agent asks and nobody has answered yet, the oldest first. */
    requests: RequestItem[];
    sessionId: number;
    /** Whether it stands on a card, and not in the conversation (`Request`). */
    onCard?: boolean;
}

/**
 * What the agent asks, docked above the message box: one request at a time, with a way to the
 * others when several are open, which stands over it so that its buttons stay where they are. It
 * takes only a part of the screen, so that what led to it can still be read above, and scrolls
 * inside with its buttons in view, where there is room for them (`buttonsHeld`).
 */
export function Dock({ requests, sessionId, onCard = false }: Props) {
    const words = useWords();
    const [chosen, setChosen] = useState<string | null>(null);
    const body = useRef<HTMLDivElement>(null);
    const at = shownAt(requests, chosen);
    const request = requests[at];
    useRoom(body, request?.requestId);
    if (!request) {
        return null;
    }
    const goTo = (place: number) => setChosen(requests[place]?.requestId ?? null);
    return (
        <section className="phone-dock" aria-label={words.status.waiting[0] ?? "Needs you"}>
            {requests.length > 1 && (
                <div className="phone-dock-among">
                    <span aria-live="polite">
                        {at + 1} of {requests.length}
                        <span className="phone-dock-among-more"> waiting for you</span>
                    </span>
                    <Step by={-1} at={at} of={requests.length} onGo={goTo} />
                    <Step by={1} at={at} of={requests.length} onGo={goTo} />
                </div>
            )}
            <div className="phone-dock-body" ref={body}>
                <Request
                    key={request.requestId}
                    item={request}
                    sessionId={sessionId}
                    onCard={onCard}
                />
            </div>
        </section>
    );
}

/** The way from the request at `at` to the one before it or after it; inert at either end. */
function Step(props: { by: -1 | 1; at: number; of: number; onGo: (place: number) => void }) {
    const { by, at, of, onGo } = props;
    const to = at + by;
    return (
        <button
            type="button"
            className="phone-icon-button"
            aria-label={by === 1 ? "The next one" : "The one before"}
            disabled={to < 0 || to >= of}
            onClick={() => onGo(to)}
        >
            <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d={by === 1 ? "M6 3.5 10.5 8 6 12.5" : "M10 3.5 5.5 8l4.5 4.5"} />
            </svg>
        </button>
    );
}

/**
 * Fits the request in the room there is, as the on-screen keyboard, a turn of the phone or the
 * request itself changes it: says whether the buttons are held in view (`data-held`, for the
 * stylesheet), and keeps the field being typed in in view over them, as the browser scrolls to it
 * before the dock has shrunk. Anew for each `request`.
 */
function useRoom(body: RefObject<HTMLDivElement | null>, request: string | undefined) {
    // biome-ignore lint/correctness/useExhaustiveDependencies: another request is another body
    useLayoutEffect(() => {
        const box = body.current;
        if (!box) {
            return;
        }
        // Of the request before this one.
        box.scrollTop = 0;
        const settle = () => {
            const active = document.activeElement;
            const field =
                active instanceof HTMLInputElement && box.contains(active) ? active : null;
            const buttons = measured(box.querySelector<HTMLElement>(BUTTONS));
            const held = buttonsHeld(buttons, box.clientHeight, readBy(box), field !== null);
            box.dataset.held = String(held);
            box.style.scrollPaddingBottom = held ? `${buttons.height}px` : "";
            field?.scrollIntoView({ block: "nearest" });
        };
        settle();
        const observer = new ResizeObserver(settle);
        observer.observe(box);
        // The next question of several, or larger text, can have other buttons in the same room.
        if (box.firstElementChild) {
            observer.observe(box.firstElementChild);
        }
        // Not as a field loses the focus: it may be to a button, which would move under the finger.
        box.addEventListener("focusin", settle);
        return () => {
            observer.disconnect();
            box.removeEventListener("focusin", settle);
        };
    }, [body, request]);
}

function measured(buttons: HTMLElement | null): Buttons {
    const each = Array.from(buttons?.children ?? [], (one) => one.getBoundingClientRect().height);
    return { height: buttons?.offsetHeight ?? 0, tallest: Math.max(0, ...each) };
}

/**
 * How far below the top of the request in `box` the first full line of what it asks ends, however
 * far it is scrolled.
 */
function readBy(box: HTMLElement): number {
    const asked = ASKED.map((kind) => box.querySelector(kind)).find((one) => one !== null);
    const text = asked && document.createTreeWalker(asked, NodeFilter.SHOW_TEXT).nextNode();
    if (!text) {
        return 0;
    }
    const line = document.createRange();
    const from = firstSaid(text.textContent ?? "");
    line.setStart(text, from);
    line.setEnd(text, from + 1);
    // Why nothing can be pressed (`WhyOff`) comes and goes by itself, and moves no button with it.
    const off = box.querySelector<HTMLElement>(".request-off")?.offsetHeight ?? 0;
    const top = box.getBoundingClientRect().top;
    return line.getBoundingClientRect().bottom - top + box.scrollTop - off;
}
