import { type MouseEvent, type RefObject, useLayoutEffect, useRef } from "react";
import type { Session } from "../api/types";
import { AppContextChips } from "../components/AppContexts";
import { FileChips } from "../components/FileChips";
import { fitHeight, useFitOnResize } from "../components/fitHeight";
import { MessageQueue } from "../components/MessageQueue";
import { NeedsHost, WhyOff } from "../components/NeedsHost";
import { PlanRevisionNotice } from "../components/PlanRevisionNotice";
import { LOST_SAID } from "../components/Request";
import { type MessageBox as Box, useMessageBox } from "../components/useMessageBox";
import { knownOf, useLostMessages } from "../lostMessages";
import { useStore } from "../store";
import { useWords } from "../useWords";

interface Props {
    session: Session;
    /** Whether something the agent asks is docked over it (`Dock`), which says itself why it is off. */
    asked: boolean;
}

/**
 * The message box under a conversation: what waits in the queue, then a box as high as what is
 * typed in it, with Send at its end. Enter is a new line, as on every on-screen keyboard, so only
 * Send sends. While the agent works Send queues, and Stop stands beside it.
 *
 * The keyboard comes only when the box is touched: nothing here focuses it as the agent's state
 * changes, unlike the desktop's (`Composer`), and no button takes the focus from it, so the
 * keyboard stays until the user puts it away.
 *
 * Why nothing can be sent for now stands over the first thing it turns off, the queue or the box,
 * and under none: its words come and go by themselves, and would move what is over them just as it
 * can be pressed again.
 */
export function MessageBox({ session, asked }: Props) {
    const input = useRef<HTMLTextAreaElement>(null);
    const box = useMessageBox(session, input);
    const { draft, edit, leftToMac } = box;
    const { files, images } = draft;
    const queued = useStore((state) => (state.queues[session.id]?.length ?? 0) > 0);
    const lost = useLostMessages((all) => knownOf(all[session.id]));
    const whyOff =
        asked || lost === "asked" ? null : (
            <WhyOff className="phone-box-note">
                You can send when the Mac can be reached.
                <span className="phone-box-note-more"> What you write stays here.</span>
            </WhyOff>
        );
    return (
        <>
            {/* Beside the box, not in one part with it: this gives way, the box never does. */}
            <div className="phone-above">
                {queued && whyOff}
                <PlanRevisionNotice sessionId={session.id} input={input} />
                <MessageQueue
                    sessionId={session.id}
                    busy={box.busy}
                    hearsMidTurn={box.hearsMidTurn}
                />
                <AppContextChips sessionId={session.id} />
            </div>
            <div className="composer phone-composer">
                <div className="composer-box phone-box">
                    {!queued && whyOff}
                    {(lost === "asked" || lost === "unsure") && (
                        <p className="phone-box-note" role="alert">
                            {LOST_SAID}
                        </p>
                    )}
                    {lost === "there" && (
                        <p className="phone-box-note" role="status">
                            The Mac got the message that came back here.
                            <span className="phone-box-note-more"> What you wrote stays.</span>
                        </p>
                    )}
                    {leftToMac !== null && (
                        <p className="phone-box-note" role="status">
                            <span className="mono">/{leftToMac}</span> is in Swarmed on the Mac.
                            <span className="phone-box-note-more"> What you wrote stays here.</span>
                        </p>
                    )}
                    <FileChips
                        files={files}
                        onRemove={(file) =>
                            edit({ files: files.filter((other) => other !== file) })
                        }
                        sessionId={session.id}
                        images={images}
                        onRemoveImage={(image) =>
                            edit({ images: images.filter((other) => other !== image) })
                        }
                    />
                    <div className="phone-box-row">
                        <Words session={session} box={box} input={input} />
                        <Acts box={box} looking={lost === "asked"} />
                    </div>
                </div>
            </div>
        </>
    );
}

/** The text box, which grows with its words up to a limit of the stylesheet's, then scrolls. */
function Words(props: {
    session: Session;
    box: Box;
    input: RefObject<HTMLTextAreaElement | null>;
}) {
    const { session, box, input } = props;
    const words = useWords();
    const { text } = box.draft;
    useFitOnResize(input);
    // biome-ignore lint/correctness/useExhaustiveDependencies: runs when the text changes
    useLayoutEffect(() => {
        if (input.current) {
            fitHeight(input.current);
        }
    }, [text]);
    return (
        <textarea
            ref={input}
            aria-label="Message"
            rows={1}
            value={text}
            placeholder={
                box.suggestion ?? placeholderSaid(session.status, words.reply, box.revising)
            }
            onChange={(event) => box.edit({ text: event.target.value })}
        />
    );
}

/** What the empty box says: short, to stand on one line of a narrow screen. */
function placeholderSaid(status: Session["status"], reply: string, revising: boolean): string {
    if (revising) {
        return "What should change in this plan?";
    }
    switch (status) {
        case "idle":
            return reply;
        case "working":
        case "waiting":
            return "Queue a message";
        case "errored":
            return "Send to start it again";
    }
}

/** Leaves the focus where it is as a button is pressed: the box typed in keeps the keyboard. */
function keepFocus(event: MouseEvent) {
    event.preventDefault();
}

/**
 * Stop and Send, each always in a place of its own: Send at the end, its room kept while there is
 * nothing to send to an agent at work, and Stop before it. So a second tap on Send, which has the
 * agent start to work, never lands on Stop. In an empty box with the agent's own suggestion for
 * the next message, Use puts that into it, to be read and changed before it is sent. Nothing is
 * sent while it is `looking` whether the Mac has what came back.
 */
function Acts({ box, looking }: { box: Box; looking: boolean }) {
    const { draft, suggestion, canSend, leftToMac, stop } = box;
    const suggested = draft.text === "" ? suggestion : null;
    const queues = box.busy && !box.revising;
    return (
        <div className="phone-box-acts">
            {suggested !== null && (
                <button
                    type="button"
                    className="button phone-box-use"
                    aria-label={`Use the suggestion: ${suggested}`}
                    onMouseDown={keepFocus}
                    onClick={() => box.edit({ text: suggested })}
                >
                    Use
                </button>
            )}
            <NeedsHost>
                {stop && (
                    <button
                        type="button"
                        className="round-button"
                        aria-label="Stop"
                        onMouseDown={keepFocus}
                        onClick={stop}
                    >
                        <svg viewBox="0 0 16 16" aria-hidden="true">
                            <rect x="4.5" y="4.5" width="7" height="7" rx="1" />
                        </svg>
                    </button>
                )}
                <button
                    type="button"
                    className="round-button round-button-send"
                    aria-label={queues ? "Queue this message" : "Send"}
                    disabled={!canSend || leftToMac !== null || looking}
                    onMouseDown={keepFocus}
                    data-alone={stop !== undefined && !canSend}
                    onClick={() => box.send()}
                >
                    <svg viewBox="0 0 16 16" aria-hidden="true">
                        <path d="M8 12.5v-9M4 7.5l4-4 4 4" />
                    </svg>
                </button>
            </NeedsHost>
        </div>
    );
}
