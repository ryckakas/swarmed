import { type ReactNode, type SyntheticEvent, useLayoutEffect, useRef } from "react";
import { AnswerLost } from "../api/client";
import { knownOf, useLostMessages } from "../lostMessages";
import { askedRead, isOpenRequest, type RequestItem } from "../pending";
import { questionsOf } from "../questions";
import { type Finger, lifted, pressMeant, pressTold, wentDown } from "../safePress";
import { useStore } from "../store";
import { ConfigProposal } from "./ConfigProposal";
import { HostUnread, NeedsHost, WhyOff } from "./NeedsHost";
import { PermissionPrompt } from "./PermissionPrompt";
import { QuestionPrompt } from "./QuestionPrompt";
import { SiteAsked } from "./SiteAsked";
import { useCovered, useTouch } from "./touch";

/** Said where something was sent and no answer came. */
export const LOST_SAID = String(new AnswerLost());

interface Props {
    item: RequestItem;
    sessionId: number;
    /** Whether it is drawn from what a card reads (`askedRead`), and not from the conversation. */
    onCard?: boolean;
}

/**
 * One request of a conversation, wherever it stands: in the transcript, or docked above the
 * message box on the phone screens. Under a finger it takes no press in its first moment
 * (`SafePresses`), nor while the Mac cannot be reached, and says so; with a pointer it acts at once,
 * as it always did.
 */
export function Request({ item, sessionId, onCard = false }: Props) {
    const guarded = useTouch() && isOpenRequest(item);
    const drawn = <Drawn item={item} sessionId={sessionId} />;
    return guarded ? (
        <Guarded key={item.requestId} item={item} sessionId={sessionId} onCard={onCard}>
            {hasField(item) ? drawn : <NeedsHost>{drawn}</NeedsHost>}
        </Guarded>
    ) : (
        drawn
    );
}

/**
 * Whether `item` can be answered in words of one's own, and so has `NeedsHost` round its buttons
 * itself: its field stays on. Any other kind is off as a whole, one added later too.
 */
function hasField(item: RequestItem): boolean {
    switch (item.kind) {
        case "asked":
            return true;
        case "permission":
            // What an agent asks in words comes as one (`PermissionPrompt`).
            return questionsOf(item.toolName, item.input) !== null;
        case "proposal":
            return item.secret !== null;
        default:
            return false;
    }
}

/**
 * What can be pressed only once what it is drawn from was read over the link there is now: until
 * then it is what was asked before the last one was lost, and may have been answered elsewhere
 * since. A conversation goes by its own events, whatever a card of the same session has read by
 * then. Or it was answered here, where the Mac did not say whether it got that: this it says at
 * once, and whatever the height, as nothing else does.
 */
function Guarded({
    item: { requestId },
    sessionId,
    onCard,
    children,
}: Required<Props> & { children: ReactNode }) {
    const lost = useStore(({ lostAnswers }) => lostAnswers[sessionId]?.includes(requestId));
    const up = useStore((state) => state.link.up);
    const unread = useStore(
        (state) => (onCard ? askedRead(state, sessionId) : state.events[sessionId]) === undefined,
    );
    // The message box under it grows and shrinks with what it says of a message that came back.
    const note = useLostMessages((all) => knownOf(all[sessionId]));
    return (
        <SafePresses off={unread || !up} moved={note}>
            {lost ? (
                <p className="request-off" data-lost={true} role="alert">
                    {LOST_SAID}
                </p>
            ) : (
                <WhyOff className="request-off">You can answer when the Mac can be reached.</WhyOff>
            )}
            <HostUnread value={unread}>{children}</HostUnread>
        </SafePresses>
    );
}

function Drawn({ item, sessionId }: Props) {
    switch (item.kind) {
        case "permission":
            return (
                <PermissionPrompt
                    sessionId={sessionId}
                    requestId={item.requestId}
                    toolName={item.toolName}
                    input={item.input}
                    description={item.description}
                    architect={item.architect}
                />
            );
        case "proposal":
            return (
                <ConfigProposal
                    sessionId={sessionId}
                    requestId={item.requestId}
                    title={item.title}
                    detail={item.detail}
                    secret={item.secret}
                    accepted={item.accepted}
                />
            );
        case "site":
            return <SiteAsked sessionId={sessionId} item={item} />;
        case "asked":
            if (item.said !== null) {
                return (
                    <p className="asked">
                        <span className="mono">/{item.command}</span> {item.said}
                    </p>
                );
            }
            return (
                <QuestionPrompt
                    sessionId={sessionId}
                    requestId={item.requestId}
                    questions={item.questions}
                    command={item.command}
                />
            );
    }
}

/**
 * Stops the presses that were not meant for what it holds (`pressMeant`): a request comes by
 * itself, or takes the place of the one just answered, and may do so under a finger that is
 * already on its way down to something else. Its key is the request's, so each starts anew. So does
 * one that was drawn all along, each time what lay over it is gone (`Covered`): a conversation that
 * closes by itself bares the list under a finger on its way to the conversation's own buttons. And
 * so does one that was `off`, as what was missed meanwhile comes in just then and can move it, and
 * one that something beside it has `moved`, each time that changes.
 * Nothing is disabled meanwhile, which would redraw the buttons a moment later: they only fade
 * in (`touch.css`).
 */
export function SafePresses({
    off = false,
    moved = null,
    children,
}: {
    off?: boolean;
    moved?: string | null;
    children: ReactNode;
}) {
    const since = useRef(Number.POSITIVE_INFINITY);
    const fingers = useRef<Finger[]>([]);
    const covered = useCovered();
    // In the very commit that puts it within reach again, before a press can land on it. Not as it
    // is covered: what lies over it may be a dialog it opened itself, whose presses pass through here.
    // biome-ignore lint/correctness/useExhaustiveDependencies: anew whenever `moved` changes
    useLayoutEffect(() => {
        if (!(covered || off)) {
            since.current = performance.now();
        }
    }, [covered, off, moved]);
    useLayoutEffect(() => {
        // Heard on the whole page: a finger is lifted wherever it has gone since.
        const up = (event: PointerEvent) => {
            fingers.current = lifted(fingers.current, event.pointerId, event.timeStamp);
        };
        document.addEventListener("pointerup", up, true);
        document.addEventListener("pointercancel", up, true);
        return () => {
            document.removeEventListener("pointerup", up, true);
            document.removeEventListener("pointercancel", up, true);
        };
    }, []);
    const stopUnmeant = (event: SyntheticEvent) => {
        if (!pressMeant(since.current, fingers.current, event.timeStamp)) {
            event.preventDefault();
            event.stopPropagation();
        }
    };
    return (
        <div
            className="request-safe"
            onPointerDownCapture={({ pointerId, timeStamp, isPrimary }) => {
                fingers.current = wentDown(fingers.current, pointerId, timeStamp, isPrimary);
            }}
            // Told before the click, and what gives a field the keyboard.
            onMouseDownCapture={stopUnmeant}
            onClickCapture={(event) => {
                stopUnmeant(event);
                fingers.current = pressTold(fingers.current);
            }}
        >
            {children}
        </div>
    );
}
