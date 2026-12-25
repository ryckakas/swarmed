import { type MouseEvent, memo, type ReactNode, useState } from "react";
import { api } from "../api";
import { shownHtml } from "../htmlview";
import { useStore } from "../store";
import { type ToolIconKind, toolIcon } from "../toolIcons";
import {
    imagesOf,
    mayGoToBackground,
    PLAN_TOOL,
    planOf,
    sameToolCall,
    summarize,
    type ThoughtItem,
    type ToolItem,
    type ToolShown,
    toolRunSummary,
} from "../transcript";
import { useWords } from "../useWords";
import { Copyable } from "./Copyable";
import { HtmlView } from "./HtmlView";
import { GlobeIcon, SearchIcon, TerminalIcon } from "./IconButton";
import { Markdown } from "./Markdown";
import { NeedsHost } from "./NeedsHost";
import { macOnly } from "./OnTheMac";
import { Thought } from "./Thought";
import { ToolImages } from "./ToolImages";

/** What a call's line says once the work it waited on was moved to the background. */
const MOVED = "moved to the background";

/** Each kind of tool's icon (`toolIcon`): a terminal, a page, a pencil, a magnifier and so on. */
const TOOL_ICONS: Record<ToolIconKind, ReactNode> = {
    terminal: <TerminalIcon />,
    read: <path d="M4 1.5h5.5L13 5v9.5H4zM9.5 1.5V5H13" />,
    edit: <path d="M10.5 2.5l3 3-8 8H2.5v-3zM9 4l3 3" />,
    search: <SearchIcon />,
    web: <GlobeIcon />,
    agent: (
        <>
            <circle cx="8" cy="5.5" r="3" />
            <path d="M2.5 14c0-3 2.5-4.5 5.5-4.5s5.5 1.5 5.5 4.5" />
        </>
    ),
    list: <path d="M6 4h7.5M6 8h7.5M6 12h7.5M2.5 4h.5M2.5 8h.5M2.5 12h.5" />,
    server: <path d="M6 1.5v3M10 1.5v3M4.5 4.5h7v3a3.5 3.5 0 0 1-7 0zM8 11v3.5" />,
    tool: (
        <path d="M10.2 2.2a3.2 3.2 0 0 0-3 4.3L2.5 11.2l2.3 2.3 4.7-4.7a3.2 3.2 0 0 0 4.3-3l-2 2-2-.6-.6-2z" />
    ),
};

/** The icon of what a tool does, by its name, before its line's words. */
function ToolIcon({ name }: { name: string }) {
    return (
        <svg className="tool-icon" viewBox="0 0 16 16" aria-hidden="true">
            {TOOL_ICONS[toolIcon(name)]}
        </svg>
    );
}

interface CallProps extends ToolShown {
    /** The session the call was made in, whose images it returned are read from it. */
    sessionId: number;
    /**
     * The session whose agent can send the work this call waits on to the background, while
     * it is at work; `null` where none can.
     */
    sendsFrom: number | null;
}

/** Whether two calls are drawn alike, offers to send their work to the background included. */
function sameCall(a: CallProps, b: CallProps): boolean {
    return sameToolCall(a, b) && a.sessionId === b.sessionId && a.sendsFrom === b.sendsFrom;
}

/**
 * One tool call on one line when folded; opening it shows the full title, arguments and
 * result. Its images stand under the call, open or not. A call that has not changed is not
 * drawn again while a reply is written piece by piece below it.
 */
export const ToolCall = memo(function ToolCall(call: CallProps) {
    const { id, name, input, result, moved, sessionId, sendsFrom } = call;
    // The arguments and the result are only laid out once somebody opens the call to read them.
    const [opened, setOpened] = useState(false);
    const views = useStore((state) => state.settings?.html_views ?? false);
    if (name === PLAN_TOOL) {
        return <Plan text={planOf(input)} />;
    }
    const html = views ? shownHtml(name, input) : "";
    if (html !== "") {
        return <HtmlView html={html} />;
    }
    const state = result === null ? "running" : result.isError ? "failed" : "done";
    const offered = sendsFrom !== null && mayGoToBackground(call);
    return (
        <>
            <details
                className={`tool tool-${state}`}
                onToggle={(event) => event.currentTarget.open && setOpened(true)}
            >
                <summary>
                    <ToolIcon name={name} />
                    <ToolLabel name={name} input={input} />
                    {offered && <SendToBackground sessionId={sendsFrom} callId={id} />}
                    {state !== "done" && <span className="tool-state">{state}</span>}
                    {state === "done" && moved && <span className="tool-state">{MOVED}</span>}
                </summary>
                {opened && (
                    <ToolBody text={JSON.stringify(input, null, 2)} label={`${name}, input`} />
                )}
                {opened && result && <ToolBody text={result.content} label={`${name}, output`} />}
            </details>
            <ToolImages sessionId={sessionId} paths={result?.images ?? []} />
        </>
    );
}, sameCall);

/** The tool's title and argument preview share the space left by the count and status. */
function ToolLabel({ name, input }: Pick<ToolShown, "name" | "input">) {
    return (
        <span className="tool-label">
            <span className="tool-name">{name}</span>
            <span className="tool-summary">{summarize(input)}</span>
        </span>
    );
}

/**
 * A call's input or result, opened, with a button that copies it as shown. A result with no
 * output says so, and has nothing to copy. A long one scrolls, so it is a stop for the
 * keyboard, which scrolls it, just before its button; `label` names it there.
 */
function ToolBody({ text, label }: { text: string; label: string }) {
    if (text === "") {
        return <pre className="tool-body">(no output)</pre>;
    }
    return (
        <Copyable text={text} className="tool-copyable">
            {/* biome-ignore lint/a11y/useSemanticElements: the box that scrolls is the pre, which keeps the output's spaces */}
            <pre
                className="tool-body"
                role="region"
                aria-label={label}
                // biome-ignore lint/a11y/noNoninteractiveTabindex: WebKit gives a box that scrolls no stop of its own
                tabIndex={0}
            >
                {text}
            </pre>
        </Copyable>
    );
}

/** What is said where the work of a call did not go to the background, as asked. */
const NOT_MOVED = "not sent: it ended, or is there already";

/**
 * The button that sends the work a running call waits on to the background, as Ctrl+B does
 * in Claude Code's terminal. Once it went, the call's result and its line say so; where it did
 * not, a quiet note says why in the button's place.
 */
function SendToBackground({ sessionId, callId }: { sessionId: number; callId: string }) {
    const [asked, setAsked] = useState(false);
    const [said, setSaid] = useState<string | null>(null);
    if (said !== null) {
        return (
            <span className="tool-note" title={said}>
                {said}
            </span>
        );
    }
    const send = (event: MouseEvent) => {
        // It sits in the line that opens the call, which pressing it must not open.
        event.preventDefault();
        setAsked(true);
        api.sessionSendToBackground(sessionId, callId).then(
            (moved) => setSaid(moved ? null : NOT_MOVED),
            (error: unknown) => setSaid(String(error)),
        );
    };
    return (
        <NeedsHost>
            <button
                type="button"
                className="tool-send-background"
                title="The call returns now and the turn goes on; the work runs on in the background"
                disabled={asked}
                onClick={send}
                {...macOnly("session_send_to_background")}
            >
                {asked ? "Sending…" : "Send to background"}
            </button>
        </NeedsHost>
    );
}

type Run = [ToolItem, ...ToolItem[]];

interface RunProps {
    calls: Run;
    /** The calls and what the agent thought between them, in order. */
    steps: (ToolItem | ThoughtItem)[];
    sessionId: number;
    /** As for [`ToolCall`]: offered for the last call, which the line names. */
    sendsFrom: number | null;
}

/** Whether two runs of folded calls are drawn alike: the same calls, each drawn alike. */
function sameRun(a: RunProps, b: RunProps): boolean {
    return (
        a.sessionId === b.sessionId &&
        a.sendsFrom === b.sendsFrom &&
        a.steps.length === b.steps.length &&
        a.calls.length === b.calls.length &&
        a.calls.every((call, at) => {
            const other = b.calls[at];
            return other !== undefined && sameToolCall(call, other);
        })
    );
}

/**
 * Tool calls that followed each other, folded into one line that counts them and names the
 * last one used. Opening it shows the last call's full title and lists the calls individually,
 * with what the agent thought between them, each thought folded in turn.
 * The images they returned stay in view, under the group when folded and under their calls
 * when open. While the agent works, the line counts up as calls join it.
 */
export const ToolRun = memo(function ToolRun({ calls, steps, sessionId, sendsFrom }: RunProps) {
    // The calls are only laid out once somebody opens the run to read them.
    const [opened, setOpened] = useState(false);
    const [open, setOpen] = useState(false);
    const { count, last, failed, running } = toolRunSummary(calls);
    const state = running ? "running" : failed > 0 ? "failed" : "done";
    const offered = sendsFrom !== null && mayGoToBackground(last);
    const toggled = (now: boolean) => {
        setOpen(now);
        setOpened((before) => before || now);
    };
    return (
        <>
            <details
                className={`tool tool-run tool-${state}`}
                onToggle={(event) => toggled(event.currentTarget.open)}
            >
                <summary>
                    <ToolIcon name={last.name} />
                    <span className="tool-run-count">
                        {count === 1 ? "1 tool call" : `${count} tool calls`}
                    </span>
                    <ToolLabel name={last.name} input={last.input} />
                    {offered && <SendToBackground sessionId={sendsFrom} callId={last.id} />}
                    {failed > 0 && (
                        <span className="tool-state tool-run-failed">{failed} failed</span>
                    )}
                    {running && <span className="tool-state">running</span>}
                    {!running && last.moved && <span className="tool-state">{MOVED}</span>}
                    {state === "done" && !last.moved && (
                        <span className="tool-state tool-done-chip">
                            <svg viewBox="0 0 10 10" aria-hidden="true">
                                <path d="M2 5.2l2 2 4-4.4" />
                            </svg>
                            Done
                        </span>
                    )}
                </summary>
                {opened && (
                    <RunSteps
                        steps={steps}
                        sessionId={sessionId}
                        // The line above already offers it for the last call.
                        offeredFor={offered ? last : null}
                        sendsFrom={sendsFrom}
                    />
                )}
            </details>
            {/* Opened, each call shows its own. */}
            {!open && <ToolImages sessionId={sessionId} paths={imagesOf(calls)} />}
        </>
    );
}, sameRun);

interface StepsProps {
    steps: (ToolItem | ThoughtItem)[];
    sessionId: number;
    /** The call whose work the run's own line offers to send to the background, if any. */
    offeredFor: ToolItem | null;
    sendsFrom: number | null;
}

/**
 * The calls of an opened run, each on its own, with what the agent thought between them.
 * Calls made at once each wait on work of their own, so each offers to send it to the
 * background, but for the one the run's line offers it for.
 */
function RunSteps({ steps, sessionId, offeredFor, sendsFrom }: StepsProps) {
    return (
        <ol className="tool-run-calls">
            {steps.map((step) => (
                <li key={step.key}>
                    {step.kind === "thinking" ? (
                        <Thought text={step.text} />
                    ) : (
                        <ToolCall
                            id={step.id}
                            name={step.name}
                            input={step.input}
                            result={step.result}
                            moved={step.moved}
                            sessionId={sessionId}
                            sendsFrom={step === offeredFor ? null : sendsFrom}
                        />
                    )}
                </li>
            ))}
        </ol>
    );
}

/** A plan the agent presents for approval, read as prose instead of as a tool call's arguments. */
function Plan({ text }: { text: string }) {
    const words = useWords();
    return (
        <section className="plan" aria-label="Plan">
            <p className="plan-title">Plan</p>
            <Markdown text={text || `The ${words.terms.agent} gave no plan.`} />
        </section>
    );
}
