import {
    type ClipboardEvent,
    type KeyboardEvent,
    type RefObject,
    useEffect,
    useRef,
    useState,
} from "react";
import { api } from "../api";
import type { QueuedMessage } from "../api/types";
import { editFor } from "../editing";
import { elementsIn } from "../elements";
import { editTakesKeys } from "../focus";
import { githubOf, typedAgain } from "../githubMentions";
import { splitAppContexts, withAppContexts } from "../mcpApps";
import { mentionedIn } from "../mentions";
import { expandTokens, forgetTokens, nothingWritten, tokensAgain, withToken } from "../pastes";
import { pullFixSaid } from "../pullFixes";
import { type QueueEdit, queueEditUnchanged, queueHeading } from "../queue";
import { scheduledSaid } from "../schedules";
import { type Draft, filesWith, githubRead } from "../sending";
import { reportUnasked, useStore } from "../store";
import { RENEW_MS, takeBack, useLeaving } from "../takeBack";
import { splitFiles } from "../transcript";
import { findSession, repositoryOf } from "../tree";
import { usePastedImages } from "../usePastedImages";
import { useWords } from "../useWords";
import { watchedSaid } from "../watches";
import { FileChips } from "./FileChips";
import { NeedsHost } from "./NeedsHost";
import { SaidText } from "./SaidText";
import { useTouch } from "./touch";

/** Stands in for a queue that has not been read, without a new array on every render. */
const NONE: QueuedMessage[] = [];

/** Stands in for a queue none of whose messages is edited, for the same reason. */
const NO_EDITS: Record<number, QueueEdit> = {};

interface Props {
    sessionId: number;
    /** Whether the agent is busy. While it is not, the queue does not move by itself. */
    busy: boolean;
    /** Whether the agent takes a message into the turn under way, which offers Tell now. */
    hearsMidTurn: boolean;
}

/**
 * The messages written while the agent was busy, in the order they will be sent. Each can be
 * rewritten, taken out, or sent at once for as long as it waits; sent at once while the agent
 * is busy, it stops the turn under way. Under a finger one is rewritten by taking it back into
 * the message box (`TouchRow`).
 */
export function MessageQueue({ sessionId, busy, hearsMidTurn }: Props) {
    const words = useWords();
    const queue = useStore((state) => state.queues[sessionId] ?? NONE);
    // The messages open for editing, which the queue does not send until the edit is over.
    const edits = useStore((state) => state.queueEdits[sessionId] ?? NO_EDITS);
    const queueAnswer = useStore((state) => state.queueAnswer);
    const readQueue = useStore((state) => state.readQueue);
    const report = useStore((state) => state.report);

    // Changes arrive as events; this is what was waiting before the session was opened.
    useEffect(() => readQueue(api, sessionId), [sessionId, readQueue]);

    if (queue.length === 0) {
        return null;
    }
    const save = (message: QueuedMessage, edited: Edited) => {
        const { text, files, sessions, github, elements } = edited;
        const answer = api.sessionQueueEdit(
            sessionId,
            message.id,
            text,
            files,
            sessions,
            github,
            elements,
        );
        queueAnswer(sessionId, answer).catch(report);
    };
    const sendNow = (message: QueuedMessage) => {
        api.sessionSendNow(sessionId, message.id).catch(report);
    };
    const sendNowLabel = busy ? `Stop the ${words.terms.agent} and send this now` : "Send this now";
    const tellNow = (message: QueuedMessage) => {
        api.sessionTellNow(sessionId, message.id).catch(report);
    };
    // Only into a turn under way, and only an agent that takes one there.
    const tells = busy && hearsMidTurn;
    return (
        <section className="queue" aria-label="Messages waiting to be sent">
            <div className="queue-head">
                <span>{queueHeading(queue, busy, edits, words)}</span>
                {!busy && (
                    <NeedsHost>
                        <button
                            type="button"
                            className="changes-refresh"
                            onClick={() => api.sessionSendQueued(sessionId).catch(report)}
                        >
                            Send the next one now
                        </button>
                    </NeedsHost>
                )}
            </div>
            <ol className="queue-list">
                {queue.map((message) => (
                    <li key={message.id}>
                        <QueuedRow
                            sessionId={sessionId}
                            message={message}
                            busy={busy}
                            sendNowLabel={sendNowLabel}
                            onSave={(edited) => save(message, edited)}
                            onSendNow={() => sendNow(message)}
                            onTellNow={tells ? () => tellNow(message) : undefined}
                        />
                    </li>
                ))}
            </ol>
        </section>
    );
}

/**
 * A waiting message as it is to be sent now: its words, its files, and the sessions, pull
 * requests, issues and picked elements it mentions.
 */
interface Edited {
    text: string;
    files: string[];
    sessions: number[];
    github: number[];
    elements: number[];
}

/** No words and nothing attached: what takes a message out of the queue. */
const TAKEN_OUT: Edited = { text: "", files: [], sessions: [], github: [], elements: [] };

interface RowProps {
    sessionId: number;
    message: QueuedMessage;
    busy: boolean;
    /** What sending the message at once does, which depends on whether the agent is busy. */
    sendNowLabel: string;
    onSave(edited: Edited): void;
    onSendNow(): void;
    /** Tells the message to the agent without stopping its turn; absent where it cannot. */
    onTellNow: (() => void) | undefined;
}

/**
 * Holds the message in the core for as long as `open`, renewing the hold, so that the queue
 * does not send it in the middle of an edit. Closing lets go: a send held back for the edit
 * goes then, with whatever text the edit saved before. So does one whose hold could not be
 * renewed for a while, or let go of.
 */
function useHold(sessionId: number, message: number, open: boolean) {
    useEffect(() => {
        if (!open) {
            return;
        }
        const hold = () => {
            api.sessionQueueHold(sessionId, message).catch(reportUnasked);
        };
        hold();
        const renewing = setInterval(hold, RENEW_MS);
        return () => {
            clearInterval(renewing);
            api.sessionQueueLetGo(sessionId, message).catch(reportUnasked);
        };
    }, [sessionId, message, open]);
}

function QueuedRow(props: RowProps) {
    const { sessionId, message, sendNowLabel, onSave, onSendNow, onTellNow } = props;
    // None while the message is only shown; what is being written while it is edited, its files
    // and images apart from its text, as in the message box. In the store, as the box's draft is.
    const edit = useStore((state) => state.queueEdits[sessionId]?.[message.id]);
    const openQueueEdit = useStore((state) => state.openQueueEdit);
    const editQueued = useStore((state) => state.editQueued);
    // Whether the edit was opened here by its button, rather than found open as this was drawn.
    const opened = useRef(false);
    const touch = useTouch();
    useHold(sessionId, message.id, edit !== undefined);
    const split = splitFiles(message.text);
    // The sessions, pull requests and issues it mentions stand as their tokens again, as typed.
    const said = { ...split, text: typedAgain(split.text) };
    // What apps left for the agent with it is not the user's to edit, and goes with it still.
    const { contexts } = splitAppContexts(said.text);
    if (edit === undefined) {
        // Shown as it was typed: its pastes and quotes as tokens, not in full.
        const shown = tokensAgain(said.text, nothingWritten());
        if (touch) {
            return <TouchRow {...props} text={shown} files={said.files} />;
        }
        return (
            <div className="queue-row">
                <div className="queue-said">
                    <QueuedFrom message={message} />
                    {/* Swarmed's own line, which its mark says already: nothing typed to edit. */}
                    {!message.pull_fix && (
                        <QueuedText
                            text={shown}
                            sessionId={sessionId}
                            onEdit={() => {
                                opened.current = true;
                                // Its pastes and quotes behind tokens again, sent in full once saved.
                                const editing = {
                                    ...said,
                                    text: tokensAgain(said.text),
                                    images: [],
                                };
                                openQueueEdit(sessionId, message.id, editing);
                            }}
                        />
                    )}
                    <FileChips files={said.files} sessionId={sessionId} />
                </div>
                {onTellNow && <TellNow onClick={onTellNow} />}
                <button
                    type="button"
                    className="queue-send"
                    aria-label={sendNowLabel}
                    title={sendNowLabel}
                    onClick={onSendNow}
                >
                    <svg viewBox="0 0 16 16" aria-hidden="true">
                        <path d="M8 12.5v-9M4 7.5l4-4 4 4" />
                    </svg>
                </button>
                <button
                    type="button"
                    className="queue-remove"
                    aria-label="Remove this message from the queue"
                    title="Remove from the queue"
                    onClick={() => onSave(TAKEN_OUT)}
                >
                    ×
                </button>
            </div>
        );
    }
    const close = () => editQueued(sessionId, message.id, null);
    return (
        <QueueEditBox
            sessionId={sessionId}
            draft={edit.draft}
            opened={opened}
            onChange={(next) => editQueued(sessionId, message.id, next)}
            onDone={(edited) => {
                close();
                if (!queueEditUnchanged(edit)) {
                    onSave({ ...edited, text: withAppContexts(edited.text, contexts) });
                }
            }}
            onCancel={close}
        />
    );
}

/**
 * A waiting message under a finger: its words, and under them what can be done with it, each
 * button named, as nothing says what an icon does before it is pressed. Take back moves it into
 * the message box, to be written on and sent from there. Swarmed's own line has no words to take
 * back, and is removed.
 */
function TouchRow(props: RowProps & { text: string; files: string[] }) {
    const { sessionId, message, busy, sendNowLabel, onSave, onSendNow, onTellNow } = props;
    const { text, files } = props;
    const report = useStore((state) => state.report);
    const [taking, setTaking] = useState(false);
    // In the box already, though the queue would not let it go yet.
    const leaving = useLeaving((state) => state[sessionId]?.some(({ id }) => id === message.id));
    const takeItBack = () => {
        setTaking(true);
        takeBack(api, sessionId, message)
            .catch(report)
            .finally(() => setTaking(false));
    };
    return (
        <div className="queue-row queue-row-touch">
            <div className="queue-said">
                <QueuedFrom message={message} />
                {!message.pull_fix && (
                    <p className="queue-words">
                        {text ? <SaidText text={text} sessionId={sessionId} /> : "Files only"}
                    </p>
                )}
                <FileChips files={files} sessionId={sessionId} />
            </div>
            <div className="queue-acts">
                <NeedsHost>
                    {message.pull_fix ? (
                        <button type="button" className="button" onClick={() => onSave(TAKEN_OUT)}>
                            Remove
                        </button>
                    ) : (
                        <button
                            type="button"
                            className="button"
                            disabled={taking || leaving}
                            onClick={takeItBack}
                        >
                            Take back
                        </button>
                    )}
                    {onTellNow && (
                        <button type="button" className="button" onClick={onTellNow}>
                            Tell now
                        </button>
                    )}
                    <button
                        type="button"
                        className="button"
                        aria-label={sendNowLabel}
                        onClick={onSendNow}
                    >
                        {busy ? "Stop and send" : "Send now"}
                    </button>
                </NeedsHost>
            </div>
        </div>
    );
}

/**
 * Where a waiting message came from, over its words, when it was not typed: a schedule, a
 * watch, or Swarmed by itself with a pull request's news, whose line is all that is shown of it.
 */
function QueuedFrom({ message }: { message: QueuedMessage }) {
    const words = useWords();
    if (message.pull_fix) {
        return (
            <p className="queue-from queue-from-swarmed">
                {pullFixSaid(message.pull_fix, "From Swarmed", words)}
            </p>
        );
    }
    if (message.scheduled) {
        return (
            <p className="queue-from">
                {scheduledSaid(message.scheduled, new Date(), "From a schedule")}
            </p>
        );
    }
    // Its title is anyone's on GitHub: text alone. Edited, it is the user's.
    return message.watched ? (
        <p className="queue-from">{watchedSaid(message.watched, "From a watch")}</p>
    ) : null;
}

/**
 * A waiting message's words, which open it for editing when pressed. The button lies under the
 * words rather than around them, since a button cannot hold links: only the addresses and the
 * paths in the worktree in them stand above it, and open in the user's browser or editor
 * instead.
 */
function QueuedText(props: { text: string; sessionId: number; onEdit(): void }) {
    const { text, sessionId, onEdit } = props;
    return (
        <div className="queue-text">
            <button
                type="button"
                className="queue-open"
                aria-label="Edit this message"
                title="Edit this message"
                onClick={onEdit}
            />
            <span className="queue-words">
                {text ? <SaidText text={text} sessionId={sessionId} /> : "Files only"}
            </span>
        </div>
    );
}

interface EditProps {
    sessionId: number;
    draft: Draft;
    /** Whether the user opened the edit here, and so expects to type into it. */
    opened: RefObject<boolean>;
    onChange(draft: Draft): void;
    /** The edit is over, with the message as it is to be sent now. */
    onDone(edited: Edited): void;
    onCancel(): void;
}

/**
 * The box a waiting message is edited in: its files and images above its text, each with a
 * way to take it off, and images can be pasted in. Images pasted are kept as the session's
 * files before the edit is over, so that the message never waits without them.
 */
function QueueEditBox(props: EditProps) {
    const { sessionId, draft, opened, onChange, onDone, onCancel } = props;
    const report = useStore((state) => state.report);
    // The repository whose pull requests and issues the message may name.
    const project = useStore((state) => {
        const session = findSession(state.projects, sessionId);
        return session && repositoryOf(state.projects, session);
    });
    // Keeping images takes a moment: Enter and leaving the box then must not save twice.
    const finishing = useRef(false);
    const touch = useTouch();
    const box = useRef<HTMLDivElement>(null);
    const input = useRef<HTMLTextAreaElement>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: only as the box appears
    useEffect(() => {
        const chosen = useStore.getState().selectedSessionId === sessionId;
        if (
            editTakesKeys({ opened: opened.current, chosen }, document.activeElement, document.body)
        ) {
            input.current?.focus();
        }
        // The queue scrolls under its head: the message opened, its files included, is shown whole.
        box.current?.scrollIntoView({ block: "nearest" });
    }, []);
    const takeImages = usePastedImages(draft.images, (images) => onChange({ ...draft, images }));
    const finish = () => {
        if (finishing.current) {
            return;
        }
        finishing.current = true;
        const github = githubOf(draft.text, project);
        // What it names on GitHub is read first, as when it was queued.
        Promise.all([filesWith(api, sessionId, draft), githubRead(api, project, github)])
            .then(([files]) => {
                // The core lists the files, the sessions, the pull requests and the issues under
                // the words, as it did before.
                const text = expandTokens(draft.text.trim());
                const elements = elementsIn(draft.text);
                onDone({ text, files, sessions: mentionedIn(draft.text), github, elements });
                forgetTokens(draft.text);
            })
            .catch((error: unknown) => {
                // Left open, to try again or give up.
                finishing.current = false;
                report(error);
            });
    };
    const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
        if (removedToken(event, draft.text, (text) => onChange({ ...draft, text }))) {
            return;
        }
        // An on-screen keyboard has no Shift+Enter: there Enter is a new line, as in the message
        // box, and leaving the box is what ends the edit.
        const ends = event.key === "Enter" && !event.shiftKey && !touch;
        if (ends && !event.nativeEvent.isComposing) {
            event.preventDefault();
            finish();
        } else if (event.key === "Escape") {
            // Only the edit is given up: the agent is not stopped from in here.
            event.stopPropagation();
            finishing.current = true;
            forgetTokens(draft.text);
            onCancel();
        }
    };
    const onPaste = (event: ClipboardEvent<HTMLTextAreaElement>) => {
        const images = takeImages(event.clipboardData);
        if (images && event.clipboardData.getData("text/plain") === "") {
            event.preventDefault();
        }
    };
    return (
        <div className="queue-editing" ref={box}>
            <FileChips
                files={draft.files}
                onRemove={(file) =>
                    onChange({ ...draft, files: draft.files.filter((other) => other !== file) })
                }
                sessionId={sessionId}
                images={draft.images}
                onRemoveImage={(image) =>
                    onChange({ ...draft, images: draft.images.filter((other) => other !== image) })
                }
            />
            <textarea
                ref={input}
                className="queue-edit"
                aria-label="Waiting message"
                rows={Math.min(8, draft.text.split("\n").length)}
                value={draft.text}
                onChange={(event) => onChange({ ...draft, text: event.target.value })}
                onKeyDown={onKeyDown}
                onPaste={onPaste}
                onBlur={finish}
            />
        </div>
    );
}

/**
 * Takes a paste's or a quote's token out whole, for Backspace right after it or Delete right
 * before it, as the message box does. Says whether the key did that.
 */
function removedToken(
    event: KeyboardEvent<HTMLTextAreaElement>,
    text: string,
    onText: (text: string) => void,
): boolean {
    const box = event.currentTarget;
    const edit = editFor(event, text, box.selectionStart, box.selectionEnd);
    if (edit?.kind !== "remove") {
        return false;
    }
    event.preventDefault();
    const changed = withToken(text, edit.start, edit.end, "");
    onText(changed.value);
    requestAnimationFrame(() => box.setSelectionRange(changed.caret, changed.caret));
    return true;
}

/**
 * Hands the message to the agent in the middle of its turn, which it takes in at its next
 * step and goes on: a hint, without throwing away what the turn was doing.
 */
function TellNow({ onClick }: { onClick(): void }) {
    const words = useWords();
    const label = `Tell the ${words.terms.agent} now, without stopping it: it takes this in at its next step`;
    return (
        <button
            type="button"
            className="queue-tell"
            aria-label={label}
            title={label}
            onClick={onClick}
        >
            Tell now
        </button>
    );
}
