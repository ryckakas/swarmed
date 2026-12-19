import { type KeyboardEvent, type RefObject, useLayoutEffect, useRef } from "react";
import { api } from "../api";
import type { ModelList } from "../api/types";
import { writtenHotkey } from "../hotkeys";
import { everyModelOf, modelName } from "../models";
import { agentName } from "../providerIcons";
import { type SideChat as Chat, type SideAnswered, sideKeepable, sideLoses } from "../side";
import { useStore } from "../store";
import { findSession } from "../tree";
import { CloseIcon, IconButton } from "./IconButton";
import { Markdown } from "./Markdown";
import { useAgents } from "./options";
import { QuoteButton } from "./QuoteButton";
import { Spawning } from "./Spawning";

/** What the pane says while closing it would throw something away. */
const LOST_ON_CLOSE = "Closing throws this side chat away; Keep makes it a fork.";

/**
 * Gives session `sessionId`'s side chat box the keyboard, once the pane is on screen: the
 * focused pane's, where several sessions are on screen. Only ever when the user asked for the
 * side chat (`/btw`, ⌘;), never when it comes back with its session.
 */
export function focusSide(sessionId: number) {
    requestAnimationFrame(() => {
        document
            .querySelector<HTMLTextAreaElement>(`[data-session="${sessionId}"] .side-chat textarea`)
            ?.focus();
    });
}

/**
 * The side chat on a session (`side.ts`), beside its conversation in its pane: questions about
 * it answered by its agent from what was said there, which the session never hears of. Each
 * answer can be quoted into the session's message box, in part by selecting it or whole by its
 * Quote. Nothing of it is kept unless Keep makes it a fork; closing it throws it away.
 */
export function SideChat({ sessionId }: { sessionId: number }) {
    const chat = useStore((state) => state.sideChats[sessionId]);
    const agent = useStore((state) => findSession(state.projects, sessionId)?.agent);
    const frame = useRef<HTMLDivElement>(null);
    const scroller = useRef<HTMLDivElement>(null);
    // Read once here for every turn: each names its model as its agent names it.
    const agents = useAgents();
    useNewestInView(scroller, chat);
    if (!(chat && agent)) {
        return null;
    }
    return (
        <aside className="side-chat" aria-label="Side questions">
            <SideHead sessionId={sessionId} chat={chat} />
            <div className="side-chat-frame" ref={frame}>
                <div className="side-chat-body" ref={scroller}>
                    {chat.turns.length === 0 && chat.asking === null && chat.problem === null && (
                        <p className="side-chat-empty">
                            Ask about this session: {agentName(agent)} answers from what was said in
                            it, with no tools, and the session never hears of it.
                        </p>
                    )}
                    <ol className="side-chat-turns">
                        {chat.turns.map((turn, at) => (
                            <AnsweredTurn
                                // biome-ignore lint/suspicious/noArrayIndexKey: turns are only ever added, never moved
                                key={at}
                                sessionId={sessionId}
                                turn={turn}
                                at={at}
                                models={everyModelOf(agents.find((one) => one.id === turn.agent))}
                            />
                        ))}
                        <Pending chat={chat} agent={agent} />
                    </ol>
                </div>
                <QuoteButton frame={frame} scroller={scroller} />
            </div>
            <SideBox sessionId={sessionId} chat={chat} />
        </aside>
    );
}

/**
 * Brings the newest turn into view from its question whenever one is asked, answered or
 * refused, which only the user's asking sets off: so an answer is read from its start.
 */
function useNewestInView(scroller: RefObject<HTMLDivElement | null>, chat: Chat | undefined) {
    const newest = chat && [chat.turns.length, chat.asking !== null, chat.problem !== null].join();
    // biome-ignore lint/correctness/useExhaustiveDependencies: runs as the newest turn changes
    useLayoutEffect(() => {
        const body = scroller.current;
        const last = body?.querySelector(".side-chat-turn:last-child");
        if (!(body && last)) {
            return;
        }
        const room = Number.parseFloat(getComputedStyle(body).paddingTop);
        const below = last.getBoundingClientRect().top - body.getBoundingClientRect().top;
        body.scrollTop += below - room;
    }, [newest]);
}

/**
 * The pane's title, and what it offers: keeping it as a fork, once, shown at work while it
 * keeps, and closing it.
 */
function SideHead({ sessionId, chat }: { sessionId: number; chat: Chat }) {
    const keepSide = useStore((state) => state.keepSide);
    const closeSide = useStore((state) => state.closeSide);
    const keepable = sideKeepable(chat);
    return (
        <header className="side-chat-head">
            <h2>On the side</h2>
            <button
                type="button"
                className="button side-chat-keep"
                disabled={!keepable}
                aria-busy={chat.keeping}
                title="Keep as a fork: a new session that starts with this conversation and then these questions and answers"
                onClick={() => void keepSide(api, sessionId)}
            >
                {chat.keeping && <Spawning />}
                Keep as a fork
            </button>
            <IconButton
                label={
                    sideLoses(chat)
                        ? `Close: ${LOST_ON_CLOSE}`
                        : `Close the side chat (${writtenHotkey("side-chat")} opens it again)`
                }
                onClick={() => closeSide(api, sessionId)}
            >
                <CloseIcon />
            </IconButton>
        </header>
    );
}

/**
 * A question asked on the side and its answer, which can be quoted from, in part or whole, and
 * under it, quietly, who answered: the agent, and the model it answered on.
 */
function AnsweredTurn(props: {
    sessionId: number;
    turn: SideAnswered;
    at: number;
    /** What its agent offers, to name its model by, else shown as it is. */
    models: ModelList;
}) {
    const { sessionId, turn, at, models } = props;
    const quoteReply = useStore((state) => state.quoteReply);
    const model = turn.model === null ? "its default model" : modelName(models, turn.model);
    return (
        <li className="side-chat-turn">
            <p className="side-chat-question">{turn.question}</p>
            {/* Quoted from as one of the agent's replies is (`QuoteButton`), into the session. */}
            <div className="side-chat-answer" data-quote-into={sessionId} data-key={`side-${at}`}>
                <Markdown text={turn.answer} />
            </div>
            <div className="side-chat-after">
                <button
                    type="button"
                    className="button side-chat-quote"
                    title="Quote the whole answer into the session's message, to send it there"
                    onClick={() => quoteReply(sessionId, turn.answer)}
                >
                    Quote
                </button>
                <span className="side-chat-by">
                    {agentName(turn.agent)}, {model}
                </span>
            </div>
        </li>
    );
}

/**
 * The question being answered, its answer's room held and the agent shown at work, moving; or
 * why the last question had no answer, in its answer's place.
 */
function Pending({ chat, agent }: { chat: Chat; agent: string }) {
    if (chat.asking !== null) {
        return (
            <li className="side-chat-turn" aria-busy="true">
                <p className="side-chat-question">{chat.asking}</p>
                <p className="side-chat-asking" aria-live="polite">
                    <Spawning />
                    Asking {agentName(agent)} …
                </p>
            </li>
        );
    }
    if (chat.problem !== null) {
        return (
            <li className="side-chat-turn">
                <p className="side-chat-problem" role="alert">
                    Not answered: {chat.problem}
                </p>
            </li>
        );
    }
    return null;
}

/**
 * The box for the next question, its words in the store so they outlast the pane, and what
 * closing would throw away. Enter asks, Shift+Enter starts a new line; one question at a time,
 * and none while Keep makes the fork, which closes the chat: what is asked then would be lost.
 */
function SideBox({ sessionId, chat }: { sessionId: number; chat: Chat }) {
    const editSideDraft = useStore((state) => state.editSideDraft);
    const askSide = useStore((state) => state.askSide);
    const canAsk = chat.asking === null && !chat.keeping && chat.draft.trim() !== "";
    const ask = () => {
        if (canAsk) {
            void askSide(api, sessionId, chat.draft);
        }
    };
    const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
        if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
            event.preventDefault();
            ask();
        }
    };
    return (
        <div className="side-chat-foot">
            <div className="side-chat-box">
                <textarea
                    aria-label="A question on the side"
                    placeholder={
                        chat.turns.length === 0 ? "Ask on the side" : "Ask a follow-up on the side"
                    }
                    rows={1}
                    disabled={chat.keeping}
                    value={chat.draft}
                    onChange={(event) => editSideDraft(sessionId, event.target.value)}
                    onKeyDown={onKeyDown}
                />
                <button
                    type="button"
                    className="button button-primary"
                    disabled={!canAsk}
                    onClick={ask}
                >
                    Ask
                </button>
            </div>
            {/* Its room is kept while there is nothing to lose, so the box does not move. */}
            <p className="side-chat-lost" data-shown={sideLoses(chat)}>
                {LOST_ON_CLOSE}
            </p>
        </div>
    );
}
