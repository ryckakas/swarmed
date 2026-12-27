import { Fragment, type KeyboardEvent, type RefObject, useEffect, useRef, useState } from "react";
import type { RequestAnswer } from "../actions";
import { commandJustSent } from "../commandSent";
import type { Architect } from "../deciding";
import { focusIsFree, focusIsIdle } from "../focus";
import { keyCaps } from "../hotkeys";
import {
    type Asking,
    allAnswered,
    allSkipped,
    answersOf,
    askedSaid,
    cardTakesKey,
    choose,
    commandAnswersOf,
    enterSends,
    goTo,
    isSkipped,
    keyed,
    keyHints,
    type Question,
    questionName,
    SKIPPED,
    sendsAtOnce,
    settledOthers,
    skip as skipOne,
    stepState,
    typeOwn,
    unanswered,
} from "../questions";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { ArchitectLine } from "./ArchitectLine";
import { KeyLine } from "./KeyLine";
import { NeedsHost, useHostOff } from "./NeedsHost";
import { Pill } from "./Pill";
import { PressSaid } from "./PressSaid";
import { useTouch } from "./touch";
import { useAnswer } from "./useAnswer";

interface Props {
    sessionId: number;
    requestId: string;
    questions: Question[];
    /**
     * The command that asks, without its slash, when the questions are not an agent's but
     * those of a command the user sent, such as `/model`: the answers then go to Swarmed,
     * which makes the change.
     */
    command?: string;
    /** The architect the questions were put to, which may answer before the user. */
    architect?: Architect | null;
}

/**
 * The choosing itself: where the user is, and how answers leave. What is chosen so far is kept in
 * the store, by the request it answers: the card goes and comes back with its transcript, which
 * each new link to the events of a browser elsewhere reads again.
 */
function useAnswering({ sessionId, requestId, questions, command }: Props) {
    const holdAnswer = useStore((state) => state.holdAnswer);
    const held = useStore((state) => state.halfAnswers[sessionId]?.[requestId]);
    const asking = held ?? unanswered(questions);
    const setAsking = (next: Asking) => holdAnswer(sessionId, requestId, next);
    const { sent, sought, answer } = useAnswer<"send">(sessionId, requestId);
    const settle = (as: RequestAnswer) => answer("send", as);
    const skip = () =>
        settle(
            command === undefined
                ? { kind: "deny", refusal: SKIPPED }
                : { kind: "command", answers: null },
        );
    const send = (now: Asking) => {
        // Every question skipped one by one is the same as skipping them all.
        if (allSkipped(now)) {
            skip();
        } else if (command === undefined) {
            settle({ kind: "answers", answers: answersOf(questions, now) });
        } else {
            settle({ kind: "command", answers: commandAnswersOf(questions, now) });
        }
    };
    /** Takes a new state, and sends it if that answered all there was to answer. */
    const take = (next: Asking) => {
        setAsking(next);
        if (sendsAtOnce(questions, next)) {
            send(next);
        }
    };
    return { asking, setAsking, sent: sent !== null, sought, send, take, skip };
}

type Answering = ReturnType<typeof useAnswering>;

/**
 * The card, which takes the keyboard as it appears. A question is what the user must act on
 * next, so the keys go to it: but only while nothing else has them, and only in the focused
 * pane, where several sessions are on screen. Taken from the message box, a digit typed would
 * answer. One the user has just asked for themselves, by sending a command (`byCommand`), also
 * takes them from the message box it was sent from, as long as nothing new is typed there.
 * Under a finger it takes none: there are no keys to choose with, and the on-screen keyboard
 * would close under what is being typed.
 */
function useKeysOnArrival(sessionId: number, byCommand: boolean) {
    const card = useRef<HTMLElement>(null);
    const touch = useTouch();
    // biome-ignore lint/correctness/useExhaustiveDependencies: only as the question appears
    useEffect(() => {
        const focused = useStore.getState().selectedSessionId === sessionId;
        const free = byCommand ? focusIsIdle : focusIsFree;
        if (!touch && focused && free(document.activeElement, document.body)) {
            card.current?.focus();
        }
    }, []);
    return card;
}

/**
 * What the agent asks the user, to be answered where it stands: a card in three bands, its
 * head saying who asks with the questions as steps, the question on screen with its options
 * under the ones settled already, and the buttons with the keys. A number chooses an option,
 * the arrows move, Enter confirms, and so does a click. While the Mac cannot be reached all of it
 * is off but the user's own answer, which can be written on (`NeedsHost`).
 */
export function QuestionPrompt(props: Props) {
    const words = useWords();
    const { questions, command, sessionId } = props;
    const answering = useAnswering(props);
    const { asking, sent, send, take } = answering;
    const off = useHostOff();
    // Whether the user's own answer is being typed in, where Enter sends once all is settled.
    const [typing, setTyping] = useState(false);
    const own = useRef<HTMLInputElement>(null);
    const card = useKeysOnArrival(sessionId, command !== undefined && commandJustSent(sessionId));
    const onKey = (event: KeyboardEvent<HTMLElement>) => {
        // What is typed into the user's own answer is text, not a choice; Enter on a button
        // presses that button.
        const onButton =
            event.target !== event.currentTarget && event.target instanceof HTMLButtonElement;
        if (
            sent ||
            off ||
            event.target === own.current ||
            event.metaKey ||
            event.ctrlKey ||
            !cardTakesKey(event.key, onButton)
        ) {
            return;
        }
        const done = keyed(questions, asking, event.key);
        if (done.kind === "none") {
            return;
        }
        event.preventDefault();
        if (done.kind === "state") {
            take(done.asking);
        } else if (done.kind === "type") {
            own.current?.focus();
        } else {
            send(asking);
        }
    };
    const question = questions[asking.at];
    if (!question) {
        return null;
    }
    const from =
        command === undefined
            ? askedSaid(questions.length, words.session)
            : `Choices of /${command}`;
    return (
        <section
            ref={card}
            className="question"
            aria-label={from}
            aria-busy={sent}
            // biome-ignore lint/a11y/noNoninteractiveTabindex: the card takes the keys that choose an answer
            tabIndex={0}
            onKeyDown={onKey}
        >
            <div className="question-head">
                <Pill tone="pollen" dot={true}>
                    {words.status.waiting[0]}
                </Pill>
                <span className="question-from">{from}</span>
                {questions.length > 1 && (
                    <NeedsHost>
                        <Steps questions={questions} answering={answering} />
                    </NeedsHost>
                )}
            </div>
            <div className="question-body">
                <ArchitectLine architect={props.architect ?? null} />
                <NeedsHost>
                    <SettledLines questions={questions} answering={answering} />
                </NeedsHost>
                <div className="question-title">
                    <p className="question-ask">{question.question}</p>
                    <span className="question-pick">
                        {question.multi ? "Pick any" : "Pick one"}
                    </span>
                </div>
                <Options
                    questions={questions}
                    answering={answering}
                    own={own}
                    card={card}
                    onTyping={setTyping}
                />
            </div>
            <NeedsHost>
                <Foot questions={questions} answering={answering} typing={typing} />
            </NeedsHost>
        </section>
    );
}

interface Part {
    questions: Question[];
    answering: Answering;
}

/** A tick: on a step whose question is answered, and in a chosen option's box. */
function Tick({ className = "question-step-tick" }: { className?: string }) {
    return (
        <svg className={className} viewBox="0 0 10 10" aria-hidden="true">
            <path d="M2 5.2l2 2 4-4.4" />
        </svg>
    );
}

/**
 * The questions as steps, joined by a line, to move among them: an answered one ticked, a
 * skipped one struck through, the one on screen raised.
 */
function Steps({ questions, answering }: Part) {
    const { asking, setAsking, sent } = answering;
    return (
        <ol className="question-steps" aria-label="Questions">
            {questions.map((one, at) => {
                const state = stepState(questions, asking, at);
                return (
                    <Fragment key={one.question}>
                        {at > 0 && <li className="question-step-line" aria-hidden="true" />}
                        <li>
                            <button
                                type="button"
                                className="question-step"
                                aria-current={at === asking.at ? "step" : undefined}
                                data-state={state}
                                onClick={() => setAsking(goTo(questions, asking, at))}
                                disabled={sent}
                            >
                                {state === "answered" ? (
                                    <Tick />
                                ) : (
                                    <span className="question-step-number">{at + 1}</span>
                                )}
                                {questionName(questions, at)}
                            </button>
                        </li>
                    </Fragment>
                );
            })}
        </ol>
    );
}

/** The questions settled already, each with its answer and a way back to it. */
function SettledLines({ questions, answering }: Part) {
    const { asking, setAsking, sent } = answering;
    return settledOthers(questions, asking).map((line) => (
        <div key={line.at} className="question-settled">
            <span className="question-settled-name">{line.name}</span>
            <span aria-hidden="true">›</span>
            <span className="question-settled-answer" data-skipped={line.answer === null}>
                {line.answer ?? "Skipped"}
            </span>
            <button
                type="button"
                className="question-change"
                aria-label={`Change the answer to ${line.name}`}
                onClick={() => setAsking(goTo(questions, asking, line.at))}
                disabled={sent}
            >
                Change
            </button>
        </div>
    ));
}

interface OptionsProps extends Part {
    own: RefObject<HTMLInputElement | null>;
    card: RefObject<HTMLElement | null>;
    onTyping(typing: boolean): void;
}

/**
 * The options of the question on screen, each with a tick box or a round mark drawn inside its
 * button (a real input would take the space bar a second time), then a line for an answer of
 * the user's own.
 */
function Options({ questions, answering, own, card, onTyping }: OptionsProps) {
    const { asking, setAsking, sent, send, take } = answering;
    const touch = useTouch();
    const question = questions[asking.at];
    const picked = asking.picked[asking.at];
    if (!(question && picked)) {
        return null;
    }
    const rows = question.options.length;
    const onOwnKey = (event: KeyboardEvent<HTMLInputElement>) => {
        // On an on-screen keyboard Enter is what closes it: the button sends, in full view then.
        if (!touch && event.key === "Enter" && allAnswered(questions, asking)) {
            send(asking);
        } else if (event.key === "Enter" || event.key === "Escape") {
            card.current?.focus();
        }
    };
    return (
        <>
            {picked.skipped && (
                <p className="question-skipped">
                    Skipped. Choosing an answer takes the place of the skip.
                </p>
            )}
            <div className="question-options">
                <NeedsHost>
                    {question.options.map((option, place) => (
                        <button
                            key={option.label}
                            type="button"
                            className="question-option"
                            aria-pressed={picked.chosen.includes(place)}
                            data-on={asking.row === place}
                            onClick={() => take(choose(questions, asking, place))}
                            disabled={sent}
                            tabIndex={-1}
                        >
                            <span
                                className="question-mark"
                                data-multi={question.multi}
                                aria-hidden="true"
                            >
                                {question.multi && <Tick className="question-mark-tick" />}
                            </span>
                            <span className="question-text">
                                <span className="question-label">{option.label}</span>
                                {option.description && (
                                    <span className="question-about">{option.description}</span>
                                )}
                            </span>
                            <kbd>{place + 1}</kbd>
                        </button>
                    ))}
                </NeedsHost>
                <label className="question-option question-own" data-on={asking.row === rows}>
                    <svg className="question-own-icon" viewBox="0 0 16 16" aria-hidden="true">
                        <path d="M3 13l2.5-.5L13 5l-2-2-7.5 7.5z" />
                    </svg>
                    <input
                        ref={own}
                        value={picked.other}
                        placeholder="Something else…"
                        aria-label="An answer of your own"
                        enterKeyHint={touch ? "done" : undefined}
                        onChange={(event) =>
                            setAsking(typeOwn(questions, asking, event.target.value))
                        }
                        onFocus={() => {
                            onTyping(true);
                            setAsking({ ...asking, row: rows });
                        }}
                        onBlur={() => onTyping(false)}
                        onKeyDown={onOwnKey}
                        disabled={sent}
                    />
                </label>
            </div>
        </>
    );
}

/** Sending, skipping, and which keys do what. The send button shows Enter only when it sends. */
function Foot({ questions, answering, typing }: Part & { typing: boolean }) {
    const { asking, sent, sought, send, skip, take } = answering;
    const several = questions.length > 1;
    const sends = several ? "Send answers" : "Send answer";
    const keyed = !sent && enterSends(questions, asking, typing);
    return (
        <div className="question-foot">
            <button
                type="button"
                className="button button-primary"
                onClick={() => send(asking)}
                disabled={sent || !allAnswered(questions, asking)}
            >
                <PressSaid label={sends} going="Sending…" pressed={sent} sought={sought} />
                {keyed && <kbd className="question-key">{keyCaps("enter")}</kbd>}
            </button>
            {several && (
                <button
                    type="button"
                    className="button"
                    onClick={() => take(skipOne(questions, asking))}
                    disabled={sent || isSkipped(asking, asking.at)}
                >
                    Skip this question
                </button>
            )}
            <button
                type="button"
                className="button question-skip-all"
                onClick={skip}
                disabled={sent}
            >
                {several ? "Skip all" : "Skip"}
            </button>
            <KeyLine hints={keyHints(questions, asking)} />
        </div>
    );
}
