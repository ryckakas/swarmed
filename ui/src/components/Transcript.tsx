import { memo, useMemo, useRef, useState } from "react";
import { editFromMessage, forkFromMessage } from "../actions";
import { api } from "../api";
import type { AgentEvent, PullFix, TokenPhase, Tokens } from "../api/types";
import { decidedSaid } from "../deciding";
import { elementsApart, type ListedElement } from "../elements";
import { type GitHubMentioned, githubApart } from "../githubMentions";
import { groupTaskOfSession, memberPulls, pullNewsOf } from "../groups";
import { styleOf } from "../look";
import { memoriesRepository } from "../memories";
import { type Mentioned, mentionedApart } from "../mentions";
import { TYPED_OUTSIDE, takenInSaid } from "../outside";
import { regroupedSaid } from "../parents";
import { type MessagePart, messageParts } from "../pastes";
import { pullFixSaid } from "../pullFixes";
import { offersSending, pullChangeSaid } from "../pulls";
import { putAwayOfferSaid } from "../putAway";
import { resetWhen } from "../rateLimit";
import { commitsSaid, messageWords, rewoundSaid } from "../rewind";
import { roleChangedSaid } from "../roles";
import { rowNumbers } from "../rowNumbers";
import { scheduledSaid } from "../schedules";
import { screenHtml } from "../screens";
import { useStore } from "../store";
import { sentBySelf, switchedFromSaid, switchedSaid, switchFailedSaid } from "../switching";
import {
    activity,
    compactedSaid,
    continueOffer,
    type Item,
    type LimitItem,
    latestConflicts,
    latestExit,
    latestFailures,
    latestFilesRewind,
    latestLimit,
    latestMerge,
    latestMove,
    movedSaid,
    type RewoundItem,
    shownLines,
    shownTools,
    summarize,
    toItems,
    viewUpdatedSaid,
} from "../transcript";
import { findSession, findSessionHome } from "../tree";
import { formatDuration } from "../turns";
import { runningSaid, tokensApart, tokensSaid } from "../turnTokens";
import { useRedrawAt } from "../useRedrawAt";
import { useRoll } from "../useRoll";
import { useScrollSpot } from "../useScrollSpot";
import { useWords } from "../useWords";
import { watchedSaid } from "../watches";
import type { Words } from "../wording";
import { activityWords, pickWord, uncapitalized, wordsFor } from "../wording";
import { SentContexts } from "./AppContexts";
import { CopyButton } from "./Copyable";
import { FileChips } from "./FileChips";
import { useUnderView } from "./fullView";
import { GoOnButton } from "./GoOnButton";
import { HtmlView } from "./HtmlView";
import { ForkIcon } from "./IconButton";
import { Markdown } from "./Markdown";
import { McpAppView } from "./McpAppView";
import { MentionList, WithMentions } from "./MentionChips";
import { MessageFold } from "./MessageFold";
import { NeedsHost } from "./NeedsHost";
import { macOnly, OnTheMac, shellsShown, useElsewhere } from "./OnTheMac";
import { SendFailure } from "./PullRequest";
import { PutAwayButton } from "./PutAway";
import { QuoteButton } from "./QuoteButton";
import { Request } from "./Request";
import { SaidText } from "./SaidText";
import { Spawning, Swarming } from "./Spawning";
import { TaskNoticeCard } from "./TaskNotice";
import { Thought } from "./Thought";
import { ToolCall, ToolRun } from "./ToolCall";
import { LastImage } from "./ToolImages";
import { useTouch } from "./touch";

interface Props {
    sessionId: number;
    /**
     * What its scroll position and the tokens of its running turn are kept under (`scrollKey`):
     * the session's, or a sub-agent's.
     */
    place: string;
    events: AgentEvent[];
    /** Whether the agent is busy on a turn; the transcript then ends with what it is doing. */
    working: boolean;
    /**
     * Whether the session's agent can send the work a call waits on to the background, which
     * its calls then offer while it works.
     */
    sendsToBackground: boolean;
    /**
     * Whether words of the agent's replies can be quoted into the session's message box: in
     * the session's own transcript, not in a sub-agent's.
     */
    quotable?: boolean;
    /**
     * What `events` read as (`toItems`), from an owner that read them already and shows some of
     * it elsewhere: the phone screens dock what the agent asks above the message box, and leave
     * it out here. Read from `events` where absent.
     */
    items?: Item[];
}

export function Transcript(props: Props) {
    const { sessionId, place, events, working, sendsToBackground, quotable = false } = props;
    const { items: given } = props;
    const words = useWords();
    const toolCalls = useStore((state) => state.settings?.tool_calls ?? "folded");
    const turnEnds = useStore((state) => state.settings?.turn_end_lines ?? true);
    const items = useMemo(
        () => shownTools(shownLines(given ?? toItems(events, words), turnEnds), toolCalls),
        [given, events, words, turnEnds, toolCalls],
    );
    const numbers = useMemo(() => rowNumbers(events), [events]);
    const lastMove = useMemo(() => latestMove(items), [items]);
    // Of each pull request: a group task's session has news of each member's.
    const lastFailures = useMemo(() => latestFailures(items), [items]);
    const lastConflicts = useMemo(() => latestConflicts(items), [items]);
    const lastLimit = useMemo(() => latestLimit(items), [items]);
    const lastExit = useMemo(() => latestExit(items), [items]);
    const lastMerge = useMemo(() => latestMerge(items), [items]);
    const lastFilesRewind = useMemo(() => latestFilesRewind(items), [items]);
    const sendsFrom = working && sendsToBackground ? sessionId : null;
    const scroller = useRef<HTMLDivElement>(null);
    const frame = useRef<HTMLDivElement>(null);
    const held = useUnderView();
    // The latest message stays in view, unless the user scrolled up to read something; and a
    // transcript opened again comes back to where it was left. Under one of its views that fills
    // the screen it stays where it is.
    const { atEnd, toLatest, onScroll } = useScrollSpot(scroller, { sessionId, place, held });

    return (
        <div className="transcript-frame" ref={frame}>
            <div className="transcript" ref={scroller} onScroll={onScroll}>
                <ol className="items">
                    {items.map((item) => (
                        <li
                            key={numbers[item.key]}
                            data-key={item.key}
                            data-row={numbers[item.key]}
                            className={`item item-${item.kind}`}
                            // Only the agent's own replies are quoted from (`QUOTE_INTO`).
                            data-quote-into={
                                quotable && item.kind === "text" ? sessionId : undefined
                            }
                        >
                            <ItemView
                                item={item}
                                sessionId={sessionId}
                                place={place}
                                latest={[
                                    lastMove,
                                    lastLimit,
                                    lastExit,
                                    ...lastFailures,
                                    ...lastConflicts,
                                    lastMerge,
                                    lastFilesRewind,
                                ].includes(item.key)}
                                putBackKey={lastFilesRewind}
                                sendsFrom={sendsFrom}
                                numbers={numbers}
                            />
                        </li>
                    ))}
                    {working && (
                        <li className="activity">
                            <Spawning />
                            {/* Only the word is read out as it changes: the count changes
                                many times a second, and is there to be read when wanted. */}
                            <span className="activity-message" aria-live="polite">
                                <Activity events={events} />
                            </span>
                            <TokensSoFar place={place} />
                        </li>
                    )}
                    {working && toolCalls === "hidden" && (
                        <li className="activity-large">
                            <Swarming />
                        </li>
                    )}
                </ol>
            </div>
            {!atEnd && <ToLatest onPress={toLatest} />}
            {quotable && <QuoteButton frame={frame} scroller={scroller} />}
        </div>
    );
}

/**
 * The way back to the latest message: a round button over the transcript's bottom edge, which
 * clears the message box and the queue above it however tall they are. It is there while the
 * view is scrolled up, and shows while the pointer is over the transcript or it has the
 * keyboard (`app.css`).
 */
function ToLatest({ onPress }: { onPress: () => void }) {
    return (
        <button
            type="button"
            className="round-button to-latest"
            aria-label="Scroll to the latest message"
            title="Scroll to the latest message"
            onClick={onPress}
        >
            <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="M8 3.5v9M4 8.5l4 4 4-4" />
            </svg>
        </button>
    );
}

/**
 * What the user wrote: words they quoted from a reply as a quote, with what they wrote about
 * them around it, anything they pasted large folded away under a line that says how much there
 * is of it, a task notification typed or pasted into it as a card (`TaskNoticeCard`), and the
 * sessions, pull requests and issues it mentions where their tokens stand.
 */
function Said({ text, mentioned }: { text: string; mentioned: Mentions }) {
    return messageParts(text).map((part, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: the parts of a sent message never change
        <SaidPart key={index} part={part} mentioned={mentioned} />
    ));
}

/** What a message mentions, listed under it. */
interface Mentions {
    sessions: Mentioned[];
    github: GitHubMentioned[];
    elements: ListedElement[];
    /** The session the message went to, whose folder holds the elements' pictures. */
    sessionId: number;
}

function SaidPart({ part, mentioned }: { part: MessagePart; mentioned: Mentions }) {
    switch (part.kind) {
        case "text":
            return (
                <WithMentions
                    text={part.text}
                    sessions={mentioned.sessions}
                    github={mentioned.github}
                    elements={mentioned.elements}
                    sessionId={mentioned.sessionId}
                />
            );
        case "quote":
            return (
                <blockquote className="said-quote">
                    <SaidText text={part.text} sessionId={mentioned.sessionId} />
                </blockquote>
            );
        case "paste":
            return (
                <details className="pasted">
                    <summary>
                        Pasted text, {part.lines} {part.lines === 1 ? "line" : "lines"}
                    </summary>
                    <pre>{part.text}</pre>
                </details>
            );
        case "notice":
            return <TaskNoticeCard notice={part.notice} pasted={part.pasted} />;
    }
}

interface ItemProps {
    item: Item;
    sessionId: number;
    /** The transcript it is in, by `scrollKey`, which keeps the messages opened in it. */
    place: string;
    /**
     * Whether this is the conversation's latest move of the worktree, or the line of its latest
     * turn a usage limit refused or of its agent's latest exit with an error, with nothing
     * written since: only those offer something.
     */
    latest: boolean;
    /** The session whose calls' work can be sent to the background now; `null` for none. */
    sendsFrom: number | null;
    /** The rewind whose files can be put back, by its key; `null` for none. */
    putBackKey: number | null;
    /** The numbers of the transcript's rows (`rowNumbers`), by the keys of their items. */
    numbers: number[];
    /** Whether it is in a part a rewind took back, which offers nothing. */
    folded?: boolean;
}

function ItemView(props: ItemProps) {
    const { item, sessionId, place, latest, sendsFrom, putBackKey, numbers } = props;
    const { folded = false } = props;
    const words = useWords();
    switch (item.kind) {
        case "user":
            return <UserSaid item={item} sessionId={sessionId} place={place} folded={folded} />;
        case "rewound":
            return (
                <RewoundLine
                    sessionId={sessionId}
                    place={place}
                    item={item}
                    putBackKey={putBackKey}
                    numbers={numbers}
                />
            );
        case "text":
            return (
                <>
                    {item.thinking !== undefined && (
                        <Thought
                            text={item.thinking}
                            thinking={item.streaming && item.text === ""}
                        />
                    )}
                    {item.text !== "" && <Markdown text={item.text} streaming={item.streaming} />}
                </>
            );
        case "thinking":
            return <Thought text={item.text} />;
        case "tool":
            return (
                <ToolCall
                    id={item.id}
                    name={item.name}
                    input={item.input}
                    result={item.result}
                    moved={item.moved}
                    sessionId={sessionId}
                    sendsFrom={sendsFrom}
                />
            );
        case "tools":
            return (
                <ToolRun
                    calls={item.calls}
                    steps={item.steps}
                    sessionId={sessionId}
                    sendsFrom={sendsFrom}
                />
            );
        case "last-image":
            return <LastImage sessionId={sessionId} path={item.path} />;
        case "permission":
        case "proposal":
        case "site":
        case "asked":
            return <Request item={item} sessionId={sessionId} />;
        case "decided":
            return <Decided item={item} />;
        case "peer":
            return <PeerSaid item={item} place={place} />;
        case "view":
            return (
                <HtmlView
                    html={item.html}
                    title={item.title}
                    data={item.data}
                    dataKey={item.dataKey === null ? null : (numbers[item.dataKey] ?? null)}
                />
            );
        case "view_updated":
            return <ViewUpdated item={item} folded={folded} />;
        case "app":
            return <McpAppView item={item} sessionId={sessionId} />;
        case "screen":
            return (
                <>
                    <ScreenView item={item} />
                    {item.command === "usage" && <UsageCredits sessionId={sessionId} />}
                    {item.command === "memory" && <MemoriesButton sessionId={sessionId} />}
                </>
            );
        case "terminal-only":
            return <TerminalOnly sessionId={sessionId} command={item.command} />;
        case "moved":
            return <Moved sessionId={sessionId} item={item} latest={latest} />;
        case "pull":
            return <PullLine sessionId={sessionId} item={item} latest={latest} />;
        case "remote":
            return <RemoteLine item={item} />;
        case "terminal":
            return (
                <details className="shared-terminal">
                    <summary>
                        Terminal output sent to the {words.terms.agent} with this message
                    </summary>
                    <pre className="tool-body">{item.text}</pre>
                </details>
            );
        case "session":
            return (
                <p className="aside">
                    {item.model}, {item.login} login, {item.mcp}, {item.skills} {words.terms.skills}
                </p>
            );
        case "turn":
            return (
                <p className="aside turn-end">
                    <TurnEnd isError={item.isError} durationMs={item.durationMs} />
                    {item.tokens !== null && <TurnTokens tokens={item.tokens} />}
                    {item.costUsd !== null && `, $${item.costUsd.toFixed(2)} so far`}
                </p>
            );
        case "forked":
            return <p className="forked-line">{words.forkedFrom(item.from)}</p>;
        case "switched":
            return <p className="aside switched-line">{switchedSaid(item, words)}</p>;
        case "switched-from":
            return <p className="forked-line">{switchedFromSaid(item, words)}</p>;
        case "switch-failed":
            return (
                <p className="notice-line notice-warning" role="alert">
                    {switchFailedSaid(item, words)}
                </p>
            );
        case "taken-in":
            return <p className="forked-line">{takenInSaid(item.agent, item.from)}</p>;
        case "compacted":
            // A rule above it: what came before was summed up for the agent, and stays readable.
            return <p className="forked-line compacted-line">{compactedSaid(item, words)}</p>;
        case "regrouped":
            return <p className="aside regrouped-line">{regroupedSaid(item, sessionId, words)}</p>;
        case "role":
            return <p className="aside regrouped-line">{roleChangedSaid(item, words)}</p>;
        case "notice":
            return item.exited ? (
                <ExitLine sessionId={sessionId} item={item} latest={latest} />
            ) : (
                <p className={`notice-line notice-${item.tone}`} role="alert">
                    {item.text}
                </p>
            );
        case "limit":
            return <LimitLine sessionId={sessionId} item={item} latest={latest} />;
    }
}

/**
 * What the user wrote, folded to its first lines under where it came from (`MessageFold`), with
 * the ways to go on from it: a fork from here, and taking the session back to before it to edit
 * it. A message a rewind took back offers neither, whether it is folded or open.
 */
function UserSaid(props: {
    item: Extract<Item, { kind: "user" }>;
    sessionId: number;
    place: string;
    folded: boolean;
}) {
    const { item, sessionId, place, folded } = props;
    const words = useWords();
    if (item.pullFix) {
        return (
            <SwarmedSaid
                fix={item.pullFix}
                itemKey={item.key}
                sessionId={sessionId}
                folded={folded}
            />
        );
    }
    return (
        <div className="said">
            {item.remote && <p className="said-from">Typed on claude.ai</p>}
            {item.outside && <p className="said-from">{TYPED_OUTSIDE}</p>}
            {item.atReset && <p className="said-from">{sentBySelf(item.switched === true)}</p>}
            {item.afterError && <p className="said-from">Sent when you chose {words.goOn}</p>}
            {item.scheduled && (
                <p className="said-from">{scheduledSaid(item.scheduled, new Date())}</p>
            )}
            {/* Its title is anyone's on GitHub: text alone, never Markdown, links or mentions. */}
            {item.watched && <p className="said-from">{watchedSaid(item.watched)}</p>}
            <MessageFold place={place} itemKey={item.key} text={item.text}>
                <Said text={item.text} mentioned={{ ...item, sessionId }} />
            </MessageFold>
            <MentionList
                sessions={mentionedApart(item.text, item.sessions)}
                github={githubApart(item.text, item.github)}
                elements={elementsApart(item.text, item.elements)}
                sessionId={sessionId}
            />
            <FileChips files={item.files} sessionId={sessionId} />
            <SentContexts contexts={item.contexts} />
            {!folded && (
                <div className="said-actions">
                    <EditHere sessionId={sessionId} itemKey={item.key} />
                    <button
                        type="button"
                        className="said-action"
                        aria-label={words.forkHere}
                        title={`${words.forkHere}: ${uncapitalized(words.forkHereHint)}`}
                        onClick={() => void forkFromMessage(sessionId, item.key)}
                        {...macOnly("session_fork")}
                    >
                        <svg viewBox="0 0 16 16" aria-hidden="true">
                            <ForkIcon />
                        </svg>
                    </button>
                    <CopyButton text={item.text} label="Copy the message" inline={true} />
                </div>
            )}
        </div>
    );
}

/**
 * Takes the session back to before a message to write it anew. Not on the phone screens, which
 * do not have the rewind it asks about.
 */
function EditHere({ sessionId, itemKey }: { sessionId: number; itemKey: number }) {
    const words = useWords();
    if (useTouch()) {
        return null;
    }
    return (
        <button
            type="button"
            className="said-action"
            aria-label={words.editHere}
            title={`${words.editHere}: ${uncapitalized(words.editHereHint)}`}
            onClick={() => editFromMessage(sessionId, itemKey)}
            {...macOnly("session_rewind")}
        >
            <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="M2.5 3v3.5H6" />
                <path d="M2.8 6.5A5.5 5.5 0 1 1 3 10" />
            </svg>
        </button>
    );
}

/**
 * A pull request's news Swarmed sent by itself (`pullFixes.ts`): set apart as Swarmed's, one
 * line of what it held, in counts. Its recorded text is that same line, so it is not repeated,
 * and GitHub's text went to the agent alone. A fork from here is offered as under the user's
 * own; editing is not, as nothing of it was typed.
 */
function SwarmedSaid(props: { fix: PullFix; itemKey: number; sessionId: number; folded: boolean }) {
    const { fix, itemKey, sessionId, folded } = props;
    const words = useWords();
    return (
        <div className="said said-swarmed">
            <p className="said-from">{pullFixSaid(fix, "Sent by Swarmed", words)}</p>
            {!folded && (
                <div className="said-actions">
                    <button
                        type="button"
                        className="said-action"
                        aria-label={words.forkHere}
                        title={`${words.forkHere}: ${uncapitalized(words.forkHereHint)}`}
                        onClick={() => void forkFromMessage(sessionId, itemKey)}
                        {...macOnly("session_fork")}
                    >
                        <svg viewBox="0 0 16 16" aria-hidden="true">
                            <ForkIcon />
                        </svg>
                    </button>
                </div>
            )}
        </div>
    );
}

/** A request the user refused or an architect decided, where that happened. */
function Decided({ item }: { item: Extract<Item, { kind: "decided" }> }) {
    const { said, withInput } = decidedSaid(item, useWords());
    return (
        <p className="asked">
            {said}
            {withInput && <span className="mono"> {summarize(item.input)}</span>}
        </p>
    );
}

/**
 * What another session left here, folded to its first lines as the user's own messages are,
 * under who sent it.
 */
function PeerSaid({ item, place }: { item: Extract<Item, { kind: "peer" }>; place: string }) {
    const words = useWords();
    return (
        <div className="said said-peer">
            <p className="said-from">
                {words.fromSession(item.from)}
                {item.title && `, ${item.title}`}
            </p>
            <MessageFold place={place} itemKey={item.key} text={item.text}>
                <Markdown text={item.text} />
            </MessageFold>
        </div>
    );
}

/**
 * Where the agent updated a view it showed earlier, which changed where it is: the line says so,
 * with the way to the view. One in a part a rewind took back offers nothing.
 */
function ViewUpdated(props: { item: Extract<Item, { kind: "view_updated" }>; folded: boolean }) {
    const { item, folded } = props;
    const words = useWords();
    const { of } = item;
    const show = (button: HTMLElement) => {
        const view = button
            .closest(".transcript")
            ?.querySelector(`:scope > ol > li[data-key="${of}"]`);
        view?.scrollIntoView({ block: "start" });
    };
    return (
        <p className="asked view-updated">
            {viewUpdatedSaid(item, words)}
            {of !== null && !folded && (
                <>
                    {" "}
                    <button
                        type="button"
                        className="link-button"
                        onClick={(event) => show(event.currentTarget)}
                    >
                        Show
                    </button>
                </>
            )}
        </p>
    );
}

/**
 * Where the session was taken back to before one of its messages, with what that dropped
 * folded under it, as the transcript showed it. The latest rewind whose files went back
 * offers to put them back.
 */
function RewoundLine(props: {
    sessionId: number;
    place: string;
    item: RewoundItem;
    putBackKey: number | null;
    numbers: number[];
}) {
    const { sessionId, place, item, putBackKey, numbers } = props;
    const words = useWords();
    const toolCalls = useStore((state) => state.settings?.tool_calls ?? "folded");
    const turnEnds = useStore((state) => state.settings?.turn_end_lines ?? true);
    const report = useStore((state) => state.report);
    const [putting, setPutting] = useState(false);
    const dropped = useMemo(
        () => shownTools(shownLines(item.dropped, turnEnds), toolCalls),
        [item.dropped, turnEnds, toolCalls],
    );
    const messages = item.dropped.filter((one) => one.kind === "user" || one.kind === "peer");
    // A group task's session took back every member's files, whose commits stay on their own.
    const group = useStore((state) => groupTaskOfSession(state.projects, sessionId) !== null);
    const commits = item.putBack ? null : commitsSaid(item.commitsSince, words.terms, group);
    const putBack = () => {
        setPutting(true);
        api.sessionFilesPutBack(sessionId)
            .catch(report)
            .finally(() => setPutting(false));
    };
    return (
        <div className="rewound">
            <p className="asked">
                {rewoundSaid(messageWords(item.message), item.files, item.putBack)}
                {commits && ` ${commits}`}
            </p>
            {item.key === putBackKey && (
                <NeedsHost>
                    <button
                        type="button"
                        className="button"
                        disabled={putting}
                        title="Puts the files back as they were just before they were taken back, if nothing changed them since."
                        onClick={putBack}
                        {...macOnly("session_files_put_back")}
                    >
                        Put the files back
                    </button>
                </NeedsHost>
            )}
            {dropped.length > 0 && (
                <details className="rewound-part">
                    <summary>
                        What was taken back: {messages.length}{" "}
                        {messages.length === 1 ? "message" : "messages"} and what followed
                    </summary>
                    <ol className="items">
                        {dropped.map((inner) => (
                            <li key={numbers[inner.key]} className={`item item-${inner.kind}`}>
                                <ItemView
                                    item={inner}
                                    sessionId={sessionId}
                                    place={place}
                                    latest={inner.kind === "rewound" && inner.key === putBackKey}
                                    sendsFrom={null}
                                    putBackKey={putBackKey}
                                    numbers={numbers}
                                    folded={true}
                                />
                            </li>
                        ))}
                    </ol>
                </details>
            )}
        </div>
    );
}

/**
 * The line where a usage limit stopped a turn, which says why. The latest one offers to go on
 * by itself when the limit resets, or says that it will, with the way to cancel that.
 */
function LimitLine(props: { sessionId: number; item: LimitItem; latest: boolean }) {
    const { sessionId, item, latest } = props;
    const continueAt = useStore(
        (state) => findSession(state.projects, sessionId)?.continue_at ?? null,
    );
    const report = useStore((state) => state.report);
    const [asking, setAsking] = useState(false);
    const now = new Date();
    const offer = continueOffer(item, latest, continueAt, Math.floor(now.getTime() / 1000));
    // An offer is for a reset still to come: at the reset it goes, and the core would refuse it.
    useRedrawAt(offer?.state === "offered" ? offer.at : null);
    const ask = (call: () => Promise<unknown>) => {
        setAsking(true);
        call()
            .catch(report)
            .finally(() => setAsking(false));
    };
    return (
        <div className="limit-line">
            <p className="notice-line notice-warning" role="alert">
                {item.text}
            </p>
            {offer?.state === "offered" && (
                <NeedsHost>
                    <button
                        type="button"
                        className="button"
                        disabled={asking}
                        title="Sends “Continue where you stopped.” to the session when the limit resets. Writing to it, or Stop, cancels that."
                        onClick={() => ask(() => api.sessionContinueAtReset(sessionId))}
                        {...macOnly("session_continue_at_reset")}
                    >
                        Continue {resetWhen(offer.at, now)}
                    </button>
                </NeedsHost>
            )}
            {offer?.state === "set" && (
                <div className="aside limit-continues">
                    Goes on by itself {resetWhen(offer.at, now)}.{" "}
                    <NeedsHost>
                        <button
                            type="button"
                            className="link-button"
                            disabled={asking}
                            onClick={() => ask(() => api.sessionContinueCancel(sessionId))}
                            {...macOnly("session_continue_cancel")}
                        >
                            Cancel
                        </button>
                    </NeedsHost>
                </div>
            )}
        </div>
    );
}

/**
 * Where the agent stopped with an error, and how. The latest such line, with nothing written
 * since, offers Go on while the session still stands errored: started again elsewhere, or
 * stopped again since, it has nothing to go on from here.
 */
function ExitLine(props: {
    sessionId: number;
    item: Extract<Item, { kind: "notice" }>;
    latest: boolean;
}) {
    const { sessionId, item, latest } = props;
    const errored = useStore(
        (state) => findSession(state.projects, sessionId)?.status === "errored",
    );
    const report = useStore((state) => state.report);
    return (
        <div className="exit-line">
            <p className={`notice-line notice-${item.tone}`} role="alert">
                {item.text}
            </p>
            {latest && errored && (
                <GoOnButton sessionId={sessionId} className="button" onError={report} />
            )}
        </div>
    );
}

/**
 * Remote Control turned on, with where the session is on claude.ai, or off, or failed: never
 * turned on, or ended after it was, which Claude Code reports alike.
 */
function RemoteLine({ item }: { item: Extract<Item, { kind: "remote" }> }) {
    const { url } = item;
    if (item.state === "failed") {
        const because = item.detail ? `: ${item.detail}` : ".";
        return (
            <p className="notice-line notice-warning" role="alert">
                Remote Control is not on{because}
            </p>
        );
    }
    if (item.state === "off" || url === null) {
        return <p className="aside">Remote Control is off.</p>;
    }
    return (
        <p className="aside remote-line">
            Remote Control is on: carry on from the Claude app, or at{" "}
            <button type="button" className="link-button" onClick={() => void api.openLink(url)}>
                {url}
            </button>
        </p>
    );
}

/**
 * A command whose screen Claude Code has only in its own terminal, with the button that opens
 * Claude Code there, in the session's terminal and apart from its shell; on the phone screens,
 * where to find that terminal instead.
 */
function TerminalOnly({ sessionId, command }: { sessionId: number; command: string }) {
    const words = useWords();
    const openClaudeTerminal = useStore((state) => state.openClaudeTerminal);
    const elsewhere = useElsewhere("claude_terminal_open");
    return (
        <div className="terminal-only">
            <p className="asked">
                <span className="mono">/{command}</span> only works in Claude Code's own terminal,
                where it opens a screen.
                {elsewhere !== null && ` That terminal is in ${elsewhere}.`}
            </p>
            {elsewhere === null && (
                <button
                    type="button"
                    className="button"
                    onClick={() => openClaudeTerminal(sessionId, command)}
                >
                    {words.openInClaude}
                </button>
            )}
        </div>
    );
}

/**
 * Says that the task's worktree moved to another branch. When the agent moved it, the way back
 * is offered: the same switch as the Publish panel's Branch menu. Only by the latest move: an
 * earlier one's way back would switch away from wherever the worktree has been put since.
 */
function Moved(props: {
    sessionId: number;
    item: Extract<Item, { kind: "moved" }>;
    latest: boolean;
}) {
    const { sessionId, item, latest } = props;
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const report = useStore((state) => state.report);
    const worktreeMoved = useStore((state) => state.worktreeMoved);
    const [state, setState] = useState<"ready" | "switching" | "done">("ready");
    const session = findSession(projects, sessionId);
    const home = session && findSessionHome(projects, session);
    const back = item.from;
    const offered = latest && !item.betweenTurns && back !== null && home !== undefined;
    const switchBack = () => {
        if (back === null || home === undefined) {
            return;
        }
        setState("switching");
        api.taskSwitch(home.project.name, home.task.name, back)
            .then(() => {
                worktreeMoved(home.task.id);
                setState("done");
            })
            .catch((error: unknown) => {
                report(error);
                setState("ready");
            });
    };
    return (
        <div className="worktree-moved">
            <p className="asked">{movedSaid(item.from, item.to, item.betweenTurns, words)}</p>
            {offered && state !== "done" && (
                <NeedsHost>
                    <button
                        type="button"
                        className="button"
                        disabled={state === "switching"}
                        title={`Runs git switch ${back}. Changes that are not ${words.terms.committed} come along unless they conflict.`}
                        onClick={switchBack}
                        {...macOnly("task_switch")}
                    >
                        Switch back to {back}
                    </button>
                </NeedsHost>
            )}
            {state === "done" && <p className="asked">Back on {back}.</p>}
        </div>
    );
}

/**
 * Says what changed on the task's pull request, in one line. The latest line about a pull
 * request that says checks failed offers to put what holds it back into the message box, while
 * checks of it still fail, and the latest that says it conflicts with its base, while it still
 * does.
 */
function PullLine(props: {
    sessionId: number;
    item: Extract<Item, { kind: "pull" }>;
    latest: boolean;
}) {
    const { sessionId, item, latest } = props;
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const pulls = useStore((state) => state.pulls);
    const session = findSession(projects, sessionId);
    const home = session && findSessionHome(projects, session);
    // In a group task's session, the news is of a member's pull request, named by its repository.
    const of = home ? pullNewsOf(projects, pulls, home, item.url) : null;
    const pull = of?.pull ?? null;
    const offered = latest && of && pull && offersSending(item.change, item.number, pull);
    // Merged, the task can be put away, while it is not and that pull request is still its; a
    // group task once every member's merged.
    const finished =
        latest &&
        item.change.kind === "merged" &&
        pull?.number === item.number &&
        home &&
        putAwayOfferSaid(
            home.task,
            pulls[home.task.id] ?? null,
            memberPulls(projects, pulls, home.task.id),
            words,
        ) !== null;
    return (
        <div className="pull-changed">
            <p className="asked" data-change={item.change.kind}>
                {pullChangeSaid(item.number, item.change, words, of?.repository ?? null)}
            </p>
            {offered && (
                <SendFailure
                    project={of.project}
                    task={of.task.name}
                    sessionId={sessionId}
                    pull={pull}
                />
            )}
            {finished && (
                <PutAwayButton
                    project={home.project.name}
                    task={home.task}
                    label={`Put this ${words.terms.task} away`}
                />
            )}
        </div>
    );
}

/**
 * Under the usage screen, the way to what it leaves to Claude Code's own: buying usage credits
 * and setting their monthly cap, with `/usage-credits` opened in the session's terminal.
 */
function UsageCredits({ sessionId }: { sessionId: number }) {
    const words = useWords();
    const openClaudeTerminal = useStore((state) => state.openClaudeTerminal);
    const elsewhere = useElsewhere("claude_terminal_open");
    return (
        <div className="terminal-only">
            <p className="asked">
                <span className="mono">/usage-credits</span> buys usage credits and sets their cap
                in Claude Code's own terminal{elsewhere !== null && `, which is in ${elsewhere}`}.
            </p>
            {elsewhere === null && (
                <button
                    type="button"
                    className="button"
                    onClick={() => openClaudeTerminal(sessionId, "usage-credits")}
                    {...macOnly("claude_terminal_open")}
                >
                    {words.openInClaude}
                </button>
            )}
        </div>
    );
}

/**
 * Under the memory screen, the way to what Claude Code remembers of the repository: its
 * memories, read in the window and opened in the editor to change. A chat has no repository,
 * and so none. The phone screens do not show them, and say where they are.
 */
function MemoriesButton({ sessionId }: { sessionId: number }) {
    const project = useStore((state) => memoriesRepository(state.projects, sessionId));
    const showMemories = useStore((state) => state.showMemories);
    const elsewhere = useElsewhere("memories");
    if (project === null) {
        return null;
    }
    if (elsewhere !== null) {
        return (
            <p className="asked">
                What Claude Code remembers of {project} is in {elsewhere}, to read or change.
            </p>
        );
    }
    return (
        <div className="terminal-only">
            <p className="asked">What Claude Code remembers of {project}, to read or change.</p>
            <button
                type="button"
                className="button"
                onClick={() => showMemories(project)}
                {...macOnly("memories")}
            >
                Memories
            </button>
        </div>
    );
}

/**
 * One of the agent's own screens, drawn from what the agent said is on it. The transcript's
 * items are built again for every piece of a reply; the screen's parts are the event's own and
 * stay the same object, so its HTML, and with it the frame, is only built once.
 */
const ScreenView = memo(
    function ScreenView({ item }: { item: Extract<Item, { kind: "screen" }> }) {
        return shellsShown() ? <ScreenHere item={item} /> : <ScreenOnTheMac item={item} />;
    },
    (before, after) =>
        before.item.sections === after.item.sections && before.item.note === after.item.note,
);

/**
 * Claude Code's screen, drawn as a view: in the Mac's own window, and in one elsewhere while the
 * Mac serves terminals, which sends it whole.
 */
function ScreenHere({ item }: { item: Extract<Item, { kind: "screen" }> }) {
    const html = useMemo(
        () => screenHtml({ note: item.note, sections: item.sections }),
        [item.note, item.sections],
    );
    return <HtmlView html={html} label={`/${item.command}: ${item.title}`} />;
}

/**
 * Claude Code's screen in a window elsewhere whose Mac serves no terminals: its command and
 * title, and that it shows on the Mac, in the room a view takes. A screen is then the user's
 * eyes on the Mac alone; the server sends a window elsewhere none of what it holds.
 */
function ScreenOnTheMac({ item }: { item: Extract<Item, { kind: "screen" }> }) {
    return (
        <div className="html-view">
            <div className="html-view-head">
                <span className="html-view-name">
                    /{item.command}: {item.title}
                </span>
            </div>
            <OnTheMac
                said={`Claude Code's /${item.command} screen shows in Swarmed on the Mac.`}
                className="view-on-the-mac"
            />
        </div>
    );
}

/** What the agent is doing right now, in the words of the style in use. */
function Activity({ events }: { events: AgentEvent[] }) {
    const plain = activity(events);
    const words = useStore((state) => wordsFor(styleOf(state)));
    const options = activityWords(words, plain);
    return <>{pickWord(options, useRoll(options.length > 1))}…</>;
}

/**
 * The tokens the running turn has used so far, beside what the agent is doing, with an arrow for
 * which way they go. Nothing for an agent that says none. Read from the store's latest count, so
 * the transcript is not built again for each one.
 */
function TokensSoFar({ place }: { place: string }) {
    const running = useStore((state) => state.turnTokens[place]);
    if (running === undefined) {
        return null;
    }
    const { tokens, phase } = running;
    const total = tokens.input + tokens.output;
    return (
        <span className="turn-tokens" data-phase={phase} title={runningSaid(running)}>
            <TokenArrow phase={phase} />
            {/* The turn's first request has gone out and counted nothing yet. */}
            {total > 0 && tokensSaid(tokens)}
        </span>
    );
}

/**
 * Which way the tokens go: up while a request goes out and is read, down while its answer comes
 * in, and both, quiet, between requests.
 */
function TokenArrow({ phase }: { phase: TokenPhase }) {
    return (
        <svg className="token-arrow" viewBox="0 0 12 12" aria-hidden="true">
            {phase !== "response" && <path className="token-arrow-up" d={ARROW_UP} />}
            {phase !== "prompt" && <path className="token-arrow-down" d={ARROW_DOWN} />}
        </svg>
    );
}

const ARROW_UP = "M6 10.5v-9M2.5 5 6 1.5 9.5 5";
const ARROW_DOWN = "M6 1.5v9M2.5 7 6 10.5 9.5 7";

/** What a finished turn used, after how long it took; apart when pointed at. */
function TurnTokens({ tokens }: { tokens: Tokens }) {
    return <span title={tokensApart(tokens)}>, {tokensSaid(tokens)}</span>;
}

/** How a turn's end reads: whether it finished, and how long it took if that was measured. */
export function turnEnd(words: Words, isError: boolean, durationMs: number | null): string {
    const how = isError ? words.turnStopped : words.turnDone;
    if (durationMs === null) {
        return how;
    }
    return `${how} ${isError ? "after" : "in"} ${formatDuration(durationMs)}`;
}

function TurnEnd({ isError, durationMs }: { isError: boolean; durationMs: number | null }) {
    return turnEnd(useWords(), isError, durationMs);
}
