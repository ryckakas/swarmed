import { Fragment, type KeyboardEvent, type RefObject, useEffect, useRef, useState } from "react";
import { api } from "../api";
import { commandJustSent } from "../commandSent";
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
    type KeyHint,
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
import { Pill } from "./Pill";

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
}

/** The choosing itself: where the user is, and how answers leave. */
function useAnswering({ sessionId, requestId, questions, command }: Props) {
    const report = useStore((state) => state.report);
    const [asking, setAsking] = useState<Asking>(() => unanswered(questions));
    const [sent, setSent] = useState(false);
    const settle = (call: Promise<void>) => {
        setSent(true);
        call.catch((error: unknown) => {
            setSent(false);
            report(error);
        });
    };
    const skip = () =>
        settle(
            command === undefined
                ? api.sessionDeny(sessionId, requestId, SKIPPED)
                : api.sessionCommandAnswer(sessionId, requestId, null),
        );
    const send = (now: Asking) => {
        // Every question skipped one by one is the same as skipping them all.
        if (allSkipped(now)) {
            skip();
        } else if (command === undefined) {
            settle(api.sessionAnswer(sessionId, requestId, answersOf(questions, now)));
        } else {
            const answers = commandAnswersOf(questions, now);
            settle(api.sessionCommandAnswer(sessionId, requestId, answers));
        }
    };
    /** Takes a new state, and sends it if that answered all there was to answer. */
    const take = (next: Asking) => {
        setAsking(next);
        if (sendsAtOnce(questions, next)) {
            send(next);
        }
    };
    return { asking, setAsking, sent, send, take, skip };
}

type Answering = ReturnType<typeof useAnswering>;

/**
 * The card, which takes the keyboard as it appears. A question is what the user must act on
 * next, so the keys go to it: but only while nothing else has them. Taken from the message
 * box, a digit typed would answer. One the user has just asked for themselves, by sending a
 * command (`byCommand`), also takes them from the message box it was sent from, as long as
 * nothing new is typed there.
 */
function useKeysOnArrival(byCommand: boolean) {
    const card = useRef<HTMLElement>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: only as the question appears
    useEffect(() => {
        const free = byCommand ? focusIsIdle : focusIsFree;
        if (free(document.activeElement, document.body)) {
            card.current?.focus();
        }
    }, []);
    return card;
}

/**
 * What the agent asks the user, to be answered where it stands: a card in three bands, its
 * head saying who asks with the questions as steps, the question on screen with its options
 * under the ones settled already, and the buttons with the keys. A number chooses an option,
 * the arrows move, Enter confirms, and so does a click.
 */
export function QuestionPrompt(props: Props) {
    const words = useWords();
    const { questions, command, sessionId } = props;
    const answering = useAnswering(props);
    const { asking, sent, send, take } = answering;
    // Whether the user's own answer is being typed in, where Enter sends once all is settled.
    const [typing, setTyping] = useState(false);
    const own = useRef<HTMLInputElement>(null);
    const card = useKeysOnArrival(command !== undefined && commandJustSent(sessionId));
    const onKey = (event: KeyboardEvent<HTMLElement>) => {
        // What is typed into the user's own answer is text, not a choice; Enter on a button
        // presses that button.
        const onButton =
            event.target !== event.currentTarget && event.target instanceof HTMLButtonElement;
        if (
            sent ||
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
                {questions.length > 1 && <Steps questions={questions} answering={answering} />}
            </div>
            <div className="question-body">
                <SettledLines questions={questions} answering={answering} />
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
            <Foot questions={questions} answering={answering} typing={typing} />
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
    const question = questions[asking.at];
    const picked = asking.picked[asking.at];
    if (!(question && picked)) {
        return null;
    }
    const rows = question.options.length;
    const onOwnKey = (event: KeyboardEvent<HTMLInputElement>) => {
        if (event.key === "Enter" && allAnswered(questions, asking)) {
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
                <label className="question-option question-own" data-on={asking.row === rows}>
                    <svg className="question-own-icon" viewBox="0 0 16 16" aria-hidden="true">
                        <path d="M3 13l2.5-.5L13 5l-2-2-7.5 7.5z" />
                    </svg>
                    <input
                        ref={own}
                        value={picked.other}
                        placeholder="Something else…"
                        aria-label="An answer of your own"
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

/** The keys that do what, on one line: "Space chooses, Enter is done · S skips this one". */
function KeyLine({ hints }: { hints: KeyHint[] }) {
    return (
        <span className="question-keys">
            {hints.map((hint, at) => (
                <Fragment key={hint.does}>
                    {at > 0 && " · "}
                    {hint.keys.map((key, place) => (
                        <Fragment key={key}>
                            {place > 0 && " or "}
                            <kbd>{key}</kbd>{" "}
                        </Fragment>
                    ))}
                    {hint.does}
                </Fragment>
            ))}
        </span>
    );
}

/** Sending, skipping, and which keys do what. The send button shows Enter only when it sends. */
function Foot({ questions, answering, typing }: Part & { typing: boolean }) {
    const { asking, sent, send, skip, take } = answering;
    const several = questions.length > 1;
    const keyed = !sent && enterSends(questions, asking, typing);
    return (
        <div className="question-foot">
            <button
                type="button"
                className="button button-primary"
                onClick={() => send(asking)}
                disabled={sent || !allAnswered(questions, asking)}
            >
                {sent ? "Sending…" : several ? "Send answers" : "Send answer"}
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
