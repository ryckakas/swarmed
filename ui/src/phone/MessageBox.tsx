import { type RefObject, useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { NOT_DONE_SAID } from "../api/presses";
import type { Session } from "../api/types";
import { AppContextChips } from "../components/AppContexts";
import { FileChips } from "../components/FileChips";
import { fitHeight, useFitOnResize } from "../components/fitHeight";
import { MessageQueue } from "../components/MessageQueue";
import { NeedsHost, WhyOff } from "../components/NeedsHost";
import { PlanRevisionNotice } from "../components/PlanRevisionNotice";
import { LOST_SAID } from "../components/Request";
import { type MessageBox as Box, useMessageBox } from "../components/useMessageBox";
import { withImages } from "../images";
import { useKeptNotes } from "../keptNotes";
import { isGot, type Known, knownOf, useLostMessages } from "../lostMessages";
import { useOffered } from "../phoneApp";
import { useStore } from "../store";
import { usePastedImages } from "../usePastedImages";
import { useWords } from "../useWords";
import { AddPhotos, PhotosSaid } from "./AddPhotos";
import { keepFocus } from "./keepFocus";
import { type DraftPlace, photoMaker, sessionPlace } from "./makePhotos";
import { takenOff } from "./photos";

/** What the box says of a message that came back, in one line each: they follow each other. */
const LOST_NOTES: Partial<Record<Known, string>> = {
    sought: "Finding out whether the Mac got this…",
    asked: LOST_SAID,
    unsure: LOST_SAID,
    not_done: NOT_DONE_SAID,
};

/**
 * The same of one the Mac got, without knowing any more what came of it (`AnswerGone`): in fewer
 * words than that has, which take a second line on a narrow phone.
 */
export const GOT_SAID = "The Mac got this, and knows no more of it.";
const GOT_NOTES: typeof LOST_NOTES = { ...LOST_NOTES, asked: GOT_SAID, unsure: GOT_SAID };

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
    const place = useMemo(() => sessionPlace(session.id), [session.id]);
    // Whatever came to stand beside the photos: an image pasted, or a message that came back.
    // biome-ignore lint/correctness/useExhaustiveDependencies: looked at again as the images change
    useEffect(() => photoMaker.refit(place), [place, images]);
    const queued = useStore((state) => (state.queues[session.id]?.length ?? 0) > 0);
    const lost = useLostMessages((all) => knownOf(all[session.id]));
    const notes = useLostMessages((all) => (isGot(all[session.id]) ? GOT_NOTES : LOST_NOTES));
    const looking = lost === "sought" || lost === "asked";
    const kept = useKeptNotes({ kind: "message", sessionId: session.id }, draft);
    const photos = useOffered("photos");
    const whyOff =
        asked || looking ? null : (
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
                    {lost !== null && notes[lost] !== undefined && (
                        <p className="phone-box-note" role="alert">
                            {notes[lost]}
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
                    {kept.map((note) => (
                        <p key={note} className="phone-box-note" role="status">
                            {note}
                        </p>
                    ))}
                    <FileChips
                        files={files}
                        onRemove={(file) =>
                            edit({ files: files.filter((other) => other !== file) })
                        }
                        sessionId={session.id}
                        images={images}
                        onRemoveImage={(image) => edit(takenOff(draft, image))}
                        making={draft.making}
                        onRemoveMaking={(photo) => edit(takenOff(draft, photo))}
                    />
                    <PhotosSaid draft={draft} />
                    <div className="phone-box-row">
                        {photos && <AddPhotos place={place} />}
                        <Words session={session} box={box} input={input} place={place} />
                        <Acts box={box} looking={looking} />
                    </div>
                </div>
            </div>
        </>
    );
}

/**
 * The text box, which grows with its words up to a limit of the stylesheet's, then scrolls. It takes
 * a pasted image as the window's does, which is where a keyboard's own pictures come in too.
 */
function Words(props: {
    session: Session;
    box: Box;
    input: RefObject<HTMLTextAreaElement | null>;
    place: DraftPlace;
}) {
    const { session, box, input, place } = props;
    const words = useWords();
    const { text, images } = box.draft;
    // Put to those there by then: another session may be shown before it is read, and photos go on
    // being added to this one. Its session may be gone too, and a draft would be left without one.
    const takeImages = usePastedImages(images, (all) => {
        const now = place.read();
        if (now !== null) {
            const pasted = all.filter((image) => !images.includes(image));
            place.change({ images: withImages(now.images, pasted) });
        }
    });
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
            onPaste={(event) => {
                const { clipboardData } = event;
                if (takeImages(clipboardData) && clipboardData.getData("text/plain") === "") {
                    event.preventDefault();
                }
            }}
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

/**
 * Stop and Send, each always in a place of its own: Send at the end, its room kept while there is
 * nothing to send to an agent at work, and Stop before it. So a second tap on Send, which has the
 * agent start to work, never lands on Stop. In an empty box with the agent's own suggestion for
 * the next message, Use puts that into it, to be read and changed before it is sent. Nothing is
 * sent while it is `looking` whether the Mac has what came back, nor while photos are being made:
 * Send is off then, and stays in sight.
 */
function Acts({ box, looking }: { box: Box; looking: boolean }) {
    const { draft, suggestion, canSend, making, leftToMac, stop } = box;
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
                    data-alone={stop !== undefined && !canSend && !making}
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
