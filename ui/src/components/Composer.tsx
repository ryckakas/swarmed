import { useEffect, useRef } from "react";
import { api } from "../api";
import type { AgentEvent, Session } from "../api/types";
import { writtenHotkey } from "../hotkeys";
import { chosenModel, effortTaken, modelChoices, modelsFor } from "../models";
import type { ScheduleAsk } from "../schedules";
import { appliedEffort } from "../statusline";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized } from "../wording";
import { AppContextChips } from "./AppContexts";
import { ComposerBox } from "./ComposerBox";
import { EffortPicker } from "./EffortPicker";
import { FastToggle } from "./FastToggle";
import { ClockIcon } from "./IconButton";
import { LazyTerminal } from "./LazyTerminal";
import { MessageQueue } from "./MessageQueue";
import { ModelPicker } from "./ModelPicker";
import { ModePicker, TerminalIcon } from "./ModePicker";
import { macOnly, OnTheMac, onMacOnly } from "./OnTheMac";
import { CLAUDE, takesEffort, takesFast, useAgents, useEffortDefault } from "./options";
import { Picker } from "./Picker";
import { PlanRevisionNotice } from "./PlanRevisionNotice";
import { useMessageBox } from "./useMessageBox";
import { VoiceNotice, voiceDropped } from "./VoiceInput";

const PLACEHOLDER: Record<Session["status"], string> = {
    // The style's own words, in place of this.
    idle: "Reply to the agent",
    working:
        "Write the next message: it waits until the agent is done. Esc stops the agent, ⌘⇧Enter stops it and sends this now.",
    waiting: "Answer the request above. A message written here waits until the agent is done.",
    errored: "Send a message to start the agent again",
};

/**
 * The session's terminal in place of the message box: its shell, whose output goes to the agent,
 * or Claude Code opened on a command's screen, whose output does not.
 */
function TerminalPane({ id, busy }: { id: number; busy: boolean }) {
    const claude = useStore((state) => state.claudeTerminals[id]);
    const toggleTerminal = useStore((state) => state.toggleTerminal);
    const leaveClaudeTerminal = useStore((state) => state.leaveClaudeTerminal);
    const report = useStore((state) => state.report);
    const words = useWords();
    const share = () => api.sessionSend(id, "I ran this in the terminal.").catch(report);
    const backToShell = () => {
        leaveClaudeTerminal(id);
        api.claudeTerminalClose(id).catch(report);
    };
    return (
        <div className="terminal-pane">
            {onMacOnly(claude === undefined ? "terminal_open" : "claude_terminal_open") ? (
                <OnTheMac
                    said={
                        claude === undefined
                            ? "The terminal is in Swarmed on the Mac."
                            : "Claude Code's screen is in Swarmed on the Mac."
                    }
                    className="terminal-box"
                />
            ) : (
                <LazyTerminal key={claude ?? ""} sessionId={id} claude={claude} />
            )}
            <div className="terminal-foot">
                {claude === undefined ? (
                    <>
                        <p>What you run here goes to the agent with your next message.</p>
                        <button
                            type="button"
                            className="button"
                            disabled={busy}
                            onClick={share}
                            {...macOnly("terminal_write")}
                        >
                            Send to the {words.terms.agent} now
                        </button>
                    </>
                ) : (
                    <>
                        <p>
                            Claude Code, opened on <span className="mono">/{claude}</span>: what it
                            shows stays here, and is not sent to the agent.
                        </p>
                        <button
                            type="button"
                            className="button"
                            onClick={backToShell}
                            {...macOnly("claude_terminal_close")}
                        >
                            {words.backToShell}
                        </button>
                    </>
                )}
                <button
                    type="button"
                    className="button"
                    title="Ctrl+`"
                    onClick={() => toggleTerminal(id)}
                >
                    Back to the message
                </button>
            </div>
        </div>
    );
}

/** What Send later opens the schedule editor on: what session `id`'s box holds, into it, once. */
function sendLaterAsk(id: number, text: string): ScheduleAsk {
    return { editing: null, fromBox: { sessionId: id, text }, fromNewTask: null };
}

/**
 * The message box of an existing session. What it holds is the session's draft in the store,
 * so it is still there after another session was opened, and no other session sees it.
 * Feedback on a pending plan replaces that waiting turn only when the user chose Propose changes.
 */
export function Composer({ session }: { session: Session }) {
    const words = useWords();
    const { id, status } = session;
    const terminal = useStore((state) => state.terminalsOpen.includes(id));
    const toggleTerminal = useStore((state) => state.toggleTerminal);
    const askToSchedule = useStore((state) => state.askToSchedule);
    const input = useRef<HTMLTextAreaElement>(null);
    const box = useMessageBox(session, input);
    const { draft, edit, busy, send } = box;
    const { text, files, images } = draft;

    // Answering a permission request removes the button that had focus. Bring it back here, so
    // the keyboard is never left pointing at nothing: in the focused pane only, as a session
    // beside it that changes status by itself must not take the keyboard, or the focus.
    // biome-ignore lint/correctness/useExhaustiveDependencies: runs when the status changes
    useEffect(() => {
        const focused = useStore.getState().selectedSessionId === id;
        if (focused && document.activeElement === document.body) {
            input.current?.focus();
        }
    }, [status]);

    // A one-off of what is typed, into this session, at a time to choose.
    const later =
        text.trim() === "" || onMacOnly("schedule_add")
            ? undefined
            : () => askToSchedule(sendLaterAsk(id, text));

    return (
        <div className="composer">
            {terminal ? (
                <TerminalPane id={id} busy={busy} />
            ) : (
                <>
                    <PlanRevisionNotice sessionId={id} input={input} />
                    <MessageQueue sessionId={id} busy={busy} hearsMidTurn={box.hearsMidTurn} />
                    <AppContextChips sessionId={id} />
                    <ComposerBox
                        value={text}
                        onChange={(value) => edit({ text: value })}
                        files={files}
                        onFiles={(value) => edit({ files: value })}
                        images={images}
                        onImages={(value) => edit({ images: value })}
                        drawing={draft.drawing}
                        onDrawing={(value) => edit({ drawing: value })}
                        sessionId={id}
                        onSend={() => send()}
                        onSendNow={() => send(true)}
                        onSendLater={later}
                        onStop={box.stop}
                        canSend={box.canSend}
                        placeholder={messagePlaceholder(status, words.reply, box.revising)}
                        suggestion={box.suggestion}
                        inputRef={input}
                        commands={box.commands}
                        onRecall={box.recall}
                        mentionFrom={{ session: id }}
                        githubFrom={box.repository}
                        dictateInto={{ session: id }}
                    >
                        <SessionPickers session={session} />
                        <button
                            type="button"
                            className="icon-picker"
                            aria-label="Terminal"
                            title={`Terminal: a shell in the ${words.terms.task}'s ${words.terms.worktree} (Ctrl+\`)`}
                            onClick={() => toggleTerminal(id)}
                        >
                            <TerminalIcon />
                        </button>
                        <button
                            type="button"
                            className="icon-picker"
                            aria-label="Send later…"
                            title={`Send later…: what is typed, at a time you choose (${writtenHotkey("send-later")})`}
                            disabled={later === undefined}
                            onClick={voiceDropped({ session: id }, later)}
                            {...macOnly("schedule_add")}
                        >
                            <svg viewBox="0 0 16 16" aria-hidden="true">
                                <ClockIcon />
                            </svg>
                        </button>
                    </ComposerBox>
                    <VoiceNotice target={{ session: id }} />
                </>
            )}
        </div>
    );
}

function messagePlaceholder(status: Session["status"], reply: string, revising: boolean): string {
    if (revising) {
        return "What should change in this plan?";
    }
    return status === "idle" ? reply : PLACEHOLDER[status];
}

/**
 * Whether a session has talked to its agent, or is about to: the agent then holds the
 * conversation, and the session stays on it. A fork has not, though it shows a conversation.
 */
function hasBegun(session: Session, events: AgentEvent[] | undefined): boolean {
    const started = session.agent_session_id !== null || session.status !== "idle";
    const forked = events?.findLastIndex((event) => event.type === "forked") ?? -1;
    const said = events?.slice(forked + 1).some((event) => event.type === "user_message");
    return started || Boolean(said);
}

/**
 * The session's supervision, model and effort, changeable at any time, also while the agent
 * works. Its models are those its account offers; its efforts those its model takes, and a
 * change of model to one that does not take the effort chosen leaves it to the agent.
 */
function SessionPickers({ session }: { session: Session }) {
    const words = useWords();
    const configure = useStore((state) => state.configure);
    const setAgent = useStore((state) => state.setAgent);
    const agents = useAgents();
    const agent = agents.find((candidate) => candidate.id === session.agent);
    // Until the first message reaches an agent, which agent that is can still be chosen.
    const begun = useStore((state) => hasBegun(session, state.events[session.id]));
    const choosable = !begun && agents.length > 1;
    const { id, model, supervision, effort, fast, compact_window } = session;
    // What the agent last said its effort comes to, for when none was chosen.
    const said = useStore((state) => appliedEffort(state.events[id]));
    // Before it has said, what it said the last time a session left the effort to it.
    const usual = useEffortDefault(session.agent, model);
    const applied = said ?? usual;
    const current = { model, supervision, effort, fast, compact_window };
    const models = modelsFor(agent, session.account);
    const chooseModel = (value: string) => {
        const chosen = value || null;
        const kept = effortTaken(chosenModel(models, chosen), effort);
        void configure(api, id, { ...current, model: chosen, effort: kept });
    };
    return (
        <>
            <ModePicker
                value={supervision}
                agentId={session.agent}
                onChange={(value) => void configure(api, id, { ...current, supervision: value })}
            />
            {choosable && (
                <Picker
                    label={capitalized(words.terms.agent)}
                    value={session.agent}
                    onChange={(value) => void setAgent(api, id, value)}
                    options={agents.map((candidate) => [candidate.id, candidate.name])}
                />
            )}
            {!choosable && session.agent !== CLAUDE && (
                <span className="option-label">{agent?.name ?? session.agent}</span>
            )}
            <ModelPicker
                label={capitalized(words.terms.model)}
                value={model ?? ""}
                onChange={chooseModel}
                choices={modelChoices(agent, session.account, model, words)}
                className="model-picker"
            />
            {/* Changing it restarts the agent between turns. */}
            {takesEffort(session.agent) && (
                <EffortPicker
                    value={effort}
                    applied={applied}
                    model={chosenModel(models, model)}
                    onChange={(value) => void configure(api, id, { ...current, effort: value })}
                />
            )}
            {takesFast(session.agent) && (
                <FastToggle
                    on={fast}
                    onChange={(value) => void configure(api, id, { ...current, fast: value })}
                />
            )}
        </>
    );
}
