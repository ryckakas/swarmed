import { type RefObject, useEffect } from "react";
import { api } from "../api";
import type { Session, SlashCommand } from "../api/types";
import { withElementToken } from "../elements";
import { expandTokens, forgetTokens, quoteTokenFor, tokensAgain } from "../pastes";
import { promptPlaced } from "../promptBox";
import { withQuote } from "../quotes";
import { browse, type Direction, sentMessages } from "../recall";
import { type Draft, isMaking, NO_DRAFT, waitsItsTurn } from "../sending";
import { boxOpensChoice, calledCommand, sideQuestionOf } from "../slash";
import { useStore } from "../store";
import { suggestionOf } from "../suggestion";
import { repositoryOf } from "../tree";
import { handOver } from "./handOver";
import { useHearsMidTurn, useSlashCommands } from "./options";
import { focusSide } from "./SideChat";
import { useTouch } from "./touch";

/** What the message box of a session holds, and what can be done with it. */
export interface MessageBox {
    /** What stands in it, which the store keeps for the session (`State.drafts`). */
    draft: Draft;
    edit(change: Partial<Draft>): void;
    /** Whether it holds anything that can be sent, and nothing that is still being made. */
    canSend: boolean;
    /** Whether photos are being made smaller for it, which it is not to go without. */
    making: boolean;
    /** Sends what it holds, or queues it while the agent is busy; with `now` it does not wait. */
    send(now?: boolean): void;
    /** Stops the turn under way; absent while there is none. */
    stop: (() => void) | undefined;
    /** Whether the agent is busy, so that a message waits its turn. */
    busy: boolean;
    /** Whether the agent takes a message into the turn under way. */
    hearsMidTurn: boolean;
    /** Whether what it holds is feedback on a plan that waits. */
    revising: boolean;
    /** The message the agent suggests next; `null` for none, and while it is busy. */
    suggestion: string | null;
    /** The commands and skills a message can start with. */
    commands: SlashCommand[];
    /** The repository whose pull requests and issues `#` offers; a chat has none. */
    repository: string | undefined;
    /** Brings back a message sent earlier, or goes on to a newer one (`useRecall`). */
    recall(direction: Direction): Draft | null;
    /**
     * The command it holds that opens something the phone screens do not have, without its slash
     * (`choiceTyped`): it is not sent, and stays in the box. `null` for none, and always in the
     * desktop's window, which opens it.
     */
    leftToMac: string | null;
}

/**
 * The message box of an existing session, apart from how it is drawn: the desktop's (`Composer`)
 * and the phone screens' both send and queue through it. What it holds is the session's draft in
 * the store, so it is still there after another session was opened, and no other session sees it.
 * `input` is the text box, which takes what is quoted, picked or proposed at its caret.
 *
 * Under a finger (`useTouch`) two things differ. The side chat and the rewind are the desktop's
 * alone, so a command that opens one is left where it stands (`leftToMac`). And a message that
 * could not be sent comes back beside what was written since, where the desktop leaves the box as
 * it is: a phone loses its connection far more often, and nothing typed may go with it. One that
 * the Mac did not say whether it got is looked up besides (`lostMessages.ts`).
 */
export function useMessageBox(
    session: Session,
    input: RefObject<HTMLTextAreaElement | null>,
): MessageBox {
    const touch = useTouch();
    const { id, status } = session;
    const draft = useStore((state) => state.drafts[id] ?? NO_DRAFT);
    const { text, files, images } = draft;
    const editDraft = useStore((state) => state.editDraft);
    const report = useStore((state) => state.report);
    const revision = usePlanRevision(id, input);
    const recalling = useRecall(id, session.spawned, draft);
    const busy = waitsItsTurn(status);
    const commands = useSlashCommands(id, status);
    const suggestion = useStore((state) => suggestionOf(state.events[id]));
    const making = isMaking(draft);
    const holds = text.trim() !== "" || files.length > 0 || images.length > 0;
    const canSend = holds && !making;
    const hearsMidTurn = useHearsMidTurn(session.agent);
    const repository = useStore((state) => repositoryOf(state.projects, session));
    useQuoteInto(id, input);
    usePickInto(id, input);
    usePromptInto(id, input);
    const leftToMac = touch ? choiceTyped(draft, commands) : null;

    const sendMessage = (now = false) => {
        if (!canSend || leftToMac !== null) {
            return;
        }
        recalling.forget();
        void handOver(id, draft, { touch, commands, repository, now, revision });
    };
    const send = useSendOrChoose(session, draft, commands, sendMessage);
    const stop = () => void api.sessionInterrupt(id).catch(report);
    return {
        draft,
        edit: (change) => editDraft(id, change),
        canSend,
        making,
        send: touch ? sendMessage : send,
        stop: status === "working" ? stop : undefined,
        busy,
        hearsMidTurn,
        revising: revision !== undefined,
        suggestion: busy ? null : suggestion,
        commands,
        repository,
        recall: recalling.recall,
        leftToMac,
    };
}

/**
 * The command `draft` holds that is never sent but opens something in the desktop's window, as
 * its name without the slash: `/btw` with what follows it, which the side chat asks, or one that
 * opens a choice, such as `/rewind` alone. `null` for any other message.
 */
export function choiceTyped(draft: Draft, commands: SlashCommand[]): string | null {
    if (sideQuestionOf(draft.text) !== null) {
        return "btw";
    }
    return boxOpensChoice(draft, commands)
        ? (calledCommand(draft.text, commands)?.name ?? null)
        : null;
}

/** Gives an explicitly requested composer the keyboard, keeping the draft exactly as typed. */
function usePlanRevision(id: number, input: RefObject<HTMLTextAreaElement | null>) {
    const revision = useStore((state) => state.planRevisions[id]);
    // A fresh intent object lets another click focus the same unchanged draft again.
    useEffect(() => {
        if (revision !== undefined) {
            input.current?.focus();
        }
    }, [revision, input]);
    return revision;
}

/**
 * Puts words quoted from one of the agent's replies into session `id`'s box, as a token at its
 * caret on a line of its own, and gives the box the keyboard with the caret under the quote,
 * where the comment on it goes. The words are taken from the store, not read from this render:
 * an effect may run more than once for one render, and each run would quote them again.
 */
function useQuoteInto(id: number, input: RefObject<HTMLTextAreaElement | null>) {
    const waiting = useStore((state) => state.quoteWaiting);
    useEffect(() => {
        if (waiting === null) {
            return;
        }
        const { takeQuote, drafts, editDraft } = useStore.getState();
        const words = takeQuote(id);
        if (words === null) {
            return;
        }
        const text = drafts[id]?.text ?? "";
        const box = input.current;
        const at = Math.min(box?.selectionEnd ?? text.length, text.length);
        const placed = withQuote(text, at, quoteTokenFor(words));
        editDraft(id, { text: placed.value });
        // Once the box holds its new text.
        requestAnimationFrame(() => {
            box?.focus();
            box?.setSelectionRange(placed.caret, placed.caret);
        });
    }, [waiting, id, input]);
}

/**
 * Puts the token of an element picked in the task's browser into session `id`'s box, at its
 * caret, and gives the box the keyboard after it. Taken from the store, as a quote is.
 */
function usePickInto(id: number, input: RefObject<HTMLTextAreaElement | null>) {
    const waiting = useStore((state) => state.pickWaiting);
    useEffect(() => {
        if (waiting === null) {
            return;
        }
        const { takePick, drafts, editDraft } = useStore.getState();
        const token = takePick(id);
        if (token === null) {
            return;
        }
        const text = drafts[id]?.text ?? "";
        const box = input.current;
        const at = Math.min(box?.selectionEnd ?? text.length, text.length);
        const placed = withElementToken(text, at, token);
        editDraft(id, { text: placed.value });
        requestAnimationFrame(() => {
            box?.focus();
            box?.setSelectionRange(placed.caret, placed.caret);
        });
    }, [waiting, id, input]);
}

/**
 * Puts a saved prompt meant for session `id`'s box (`putPrompt`) after what is typed there, and
 * gives the box the keyboard with the prompt's first place to fill in selected, or the caret at
 * the end. Never sent: the user reads it first. Taken from the store, as a quote is.
 */
function usePromptInto(id: number, input: RefObject<HTMLTextAreaElement | null>) {
    const waiting = useStore((state) => state.promptWaiting);
    useEffect(() => {
        if (waiting === null) {
            return;
        }
        const { takePrompt, drafts, editDraft } = useStore.getState();
        const prompt = takePrompt(id);
        if (prompt === null) {
            return;
        }
        const placed = promptPlaced(drafts[id]?.text ?? "", prompt);
        editDraft(id, { text: placed.value });
        const box = input.current;
        requestAnimationFrame(() => {
            box?.focus();
            box?.setSelectionRange(...placed.select);
        });
    }, [waiting, id, input]);
}

/**
 * What ↑ and ↓ do in session `id`'s message box, which holds `now`: go back through what was
 * sent to the session, and forward again to what was typed. Where that stands is kept in the
 * store beside the draft, so what was typed before ↑ is still there to come back to after
 * another session was opened. `spawned` says another session started this one.
 */
function useRecall(id: number, spawned: boolean, now: Draft) {
    const editDraft = useStore((state) => state.editDraft);
    const noteRecall = useStore((state) => state.noteRecall);
    return {
        recall: (direction: Direction): Draft | null => {
            const { events, recalls } = useStore.getState();
            // The events are read already, for the transcript; the list is made from them only
            // when ↑ starts going back.
            const sent = () => sentMessages(events[id] ?? [], spawned);
            // A message brought back has its pastes and quotes behind tokens again, as typed.
            const typedAgain = (draft: Draft) => ({ ...draft, text: tokensAgain(draft.text) });
            const next = browse(recalls[id] ?? null, direction, now, sent, typedAgain);
            if (next !== null) {
                noteRecall(id, next);
                editDraft(id, next.shown);
            }
            return next?.shown ?? null;
        },
        /** A message was sent: ↑ starts again from the newest. */
        forget: () => noteRecall(id, null),
    };
}

/**
 * `send`, unless the box holds a command the window opens a choice for. `/btw` opens the side
 * chat, asking at once what follows it, and the box keeps its files and images, which a side
 * question does not take. `/rewind` alone asks how far to take the session back, and the box
 * is emptied. Nothing of either is sent, but for `/btw` in an interactive helper's.
 */
function useSendOrChoose(
    session: Session,
    draft: Draft,
    commands: SlashCommand[],
    send: (now?: boolean) => void,
): (now?: boolean) => void {
    const { id, interactive } = session;
    const editDraft = useStore((state) => state.editDraft);
    const askToRewind = useStore((state) => state.askToRewind);
    const askOnTheSide = useAskOnTheSide(id);
    return (now = false) => {
        // What was pasted large or quoted is asked in full, as a message would send it.
        const side = sideQuestionOf(expandTokens(draft.text));
        if (side !== null && !interactive) {
            askOnTheSide(draft.text, side);
            return;
        }
        // An interactive helper's terminal has no conversation to ask about: `/btw` goes to
        // the core as typed, which refuses it and says why, and opens no other choice.
        if (side !== null || !boxOpensChoice(draft, commands)) {
            send(now);
            return;
        }
        editDraft(id, NO_DRAFT);
        askToRewind({ sessionId: id, message: null });
    };
}

/**
 * Opens session `id`'s side chat from its message box, which held `typed`: the box's words go,
 * its files and images stay, `question` is asked at once if it has words, and the side chat's
 * box takes the keyboard.
 */
function useAskOnTheSide(id: number) {
    const editDraft = useStore((state) => state.editDraft);
    const openSide = useStore((state) => state.openSide);
    const askSide = useStore((state) => state.askSide);
    return (typed: string, question: string) => {
        forgetTokens(typed);
        editDraft(id, { text: "" });
        openSide(id);
        if (question !== "") {
            void askSide(api, id, question);
        }
        focusSide(id);
    };
}
