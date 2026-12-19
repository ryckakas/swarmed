import { type CSSProperties, useEffect, useState } from "react";
import { sendOrQueue } from "../actions";
import { api } from "../api";
import type { AgentEvent, Session, SlashCommand, UsageSide } from "../api/types";
import { agentName } from "../providerIcons";
import {
    COMPACT_WINDOWS,
    type ContextUsage,
    compacting,
    compactsSaid,
    compactText,
    contextBreakdown,
    contextPercent,
    contextTone,
    formatTokens,
    offersCompact,
} from "../statusline";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { takesCompactWindow } from "./options";
import { Segmented } from "./Segmented";
import { Skeleton } from "./Skeleton";
import { UsageSections } from "./UsageSections";

interface Props {
    session: Session;
    events: AgentEvent[];
    usage: ContextUsage;
    /**
     * Where it stands: over the status line's badge (`above`), or under the meter in the
     * session's top bar (`below`).
     */
    place: "above" | "below";
    /** Where the badge it stands over starts, for `above`. */
    at?: number;
    /**
     * The status line's: the agent's usage windows and what the session spent, under the
     * context, drawn the reader's way (`UsageShown`). The top bar's card has none.
     */
    usageShows?: UsageSide;
    /** Closes it, once Compact now was pressed. */
    onDone(): void;
}

/**
 * What fills a session's context window and what can be done about it, one card for the meter
 * in the top bar and the status line's badge alike: the share in use and a bar, where the agent
 * compacts, the breakdown part by part; then, for Claude Code, the size to compact at (Compact
 * at), and Compact now where the agent's commands have `compact`. A popover, not a dialog:
 * Escape and a click beside it close it (`useDismiss`, in the one that opens it).
 */
export function ContextCard({ session, events, usage, place, at, usageShows, onDone }: Props) {
    const words = useWords();
    const percent = contextPercent(usage);
    const parts = contextBreakdown(usage);
    const compacts = compactsSaid(usage);
    // Over the badge it explains; the stylesheet keeps it inside the line near the right edge.
    const style = at === undefined ? undefined : ({ "--badge-left": `${at}px` } as CSSProperties);
    return (
        <div
            className="context-card"
            data-place={place}
            role="dialog"
            aria-label="Context window"
            style={style}
        >
            <p className="context-title">
                Context window
                <span>
                    {formatTokens(usage.used)} of {formatTokens(usage.max)} tokens, {percent}%
                </span>
            </p>
            <div className="context-bar" data-tone={contextTone(percent)}>
                <div style={{ width: `${Math.min(percent, 100)}%` }} />
            </div>
            {compacts !== null && <p className="context-compacts">{compacts}</p>}
            {parts.length === 0 && (
                <p className="context-none">The {words.terms.agent} gave no breakdown.</p>
            )}
            <dl className="context-parts">
                {parts.map((part) => (
                    <div key={part.name} className={`context-part context-${part.kind}`}>
                        <dt>{part.name}</dt>
                        <dd>{formatTokens(part.tokens)}</dd>
                    </div>
                ))}
            </dl>
            {takesCompactWindow(session.agent) && <CompactAt session={session} />}
            <CompactNow session={session} events={events} onDone={onDone} />
            {usageShows !== undefined && (
                <UsageSections
                    agent={session.agent}
                    account={session.account}
                    shows={usageShows}
                    events={events}
                    look="card"
                />
            )}
        </div>
    );
}

/**
 * How full the context gets before Claude Code compacts it by itself, for this session alone:
 * passed as it starts, so a change restarts it between turns, as the effort does, and saves
 * nothing to Claude Code's own settings.
 */
function CompactAt({ session }: { session: Session }) {
    const words = useWords();
    const configure = useStore((state) => state.configure);
    const { id, model, supervision, effort, fast, compact_window } = session;
    // Labels that never change, so no choice changes width as figures come.
    const options = COMPACT_WINDOWS.map(({ tokens, label }): [string, string] => [
        windowValue(tokens),
        label,
    ]);
    const choose = (value: string) => {
        const chosen = COMPACT_WINDOWS.find(({ tokens }) => windowValue(tokens) === value);
        if (chosen !== undefined && chosen.tokens !== compact_window) {
            const settings = { model, supervision, effort, fast, compact_window: chosen.tokens };
            void configure(api, id, settings);
        }
    };
    return (
        <section className="context-section context-compact-at">
            <p className="context-section-title">Compact at</p>
            <Segmented
                label="Compact at"
                value={windowValue(compact_window)}
                onChange={choose}
                options={options}
            />
            <p className="context-note">
                Applies from the {words.terms.agent}'s next start, between turns.{" "}
                {agentName(session.agent)} holds it to the model's window.
            </p>
        </section>
    );
}

/** A compact window as a choice's value: `auto`, or its tokens. */
function windowValue(tokens: number | null): string {
    return tokens === null ? "auto" : String(tokens);
}

/**
 * Compacts the conversation now, keeping what the line under it says, where the agent's
 * commands have `compact`: sent as the message `/compact`, as typing it does, so it waits for
 * the turn under way to end (`sendOrQueue`), which a note under it then says. Its room is held
 * whatever shows: one row's while the commands are read, the row itself, or a line saying the
 * agent has no way to compact; and the note's whether or not it shows. Over the status line,
 * the card stands on its bottom edge, and any change of height would move all above it.
 */
function CompactNow(props: { session: Session; events: AgentEvent[]; onDone(): void }) {
    const { session, events } = props;
    const words = useWords();
    const commands = useCommands(session.id);
    const offered = commands !== null && offersCompact(commands);
    const busy = session.status === "working" || session.status === "waiting";
    const waits = offered && busy && !compacting(events, session.status);
    return (
        <section className="context-section context-compact-now" aria-busy={commands === null}>
            {commands === null && <Skeleton className="context-compact-held" />}
            {commands !== null && !offered && (
                <p className="context-note context-compact-held">
                    {agentName(session.agent)} has no command to compact with.
                </p>
            )}
            {offered && <CompactRow {...props} />}
            <p className="context-note" data-unseen={!waits} aria-hidden={!waits}>
                Waits for the {words.terms.agent}'s turn under way to end.
            </p>
        </section>
    );
}

/** What to keep, and the button that compacts: closes the card once pressed. */
function CompactRow(props: { session: Session; events: AgentEvent[]; onDone(): void }) {
    const { session, events, onDone } = props;
    // Unsent text lives in the store, as the message box's does, and goes with the session.
    const keep = useStore((state) => state.compactKeeps[session.id] ?? "");
    const editKeep = useStore((state) => state.editCompactKeep);
    const running = compacting(events, session.status);
    const compact = () => {
        sendOrQueue(session.id, compactText(keep)).catch(useStore.getState().report);
        editKeep(session.id, "");
        onDone();
    };
    return (
        <div className="context-compact-row context-compact-held">
            <input
                className="key-input"
                aria-label="What to keep when compacting"
                placeholder="What to keep, if anything"
                autoComplete="off"
                value={keep}
                onChange={(event) => editKeep(session.id, event.target.value)}
                onKeyDown={(event) => {
                    if (event.key === "Enter" && !running) {
                        compact();
                    }
                }}
            />
            <button
                type="button"
                className="button context-compact-button"
                disabled={running}
                onClick={compact}
            >
                {running ? "Compacting…" : "Compact now"}
            </button>
        </div>
    );
}

/** The commands the session's agent offers; `null` while they are read. */
function useCommands(sessionId: number): SlashCommand[] | null {
    const [commands, setCommands] = useState<SlashCommand[] | null>(null);
    useEffect(() => {
        let current = true;
        api.slashCommands(sessionId)
            .then((read) => current && setCommands(read))
            // Without them there is nothing to offer, as for an agent that lists no `compact`.
            .catch(() => current && setCommands([]));
        return () => {
            current = false;
        };
    }, [sessionId]);
    return commands;
}
