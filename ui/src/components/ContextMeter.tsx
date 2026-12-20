import { useRef, useState } from "react";
import type { AgentEvent, Session } from "../api/types";
import { CLAUDE } from "../claude";
import { compacting, contextPercent, contextTone, contextUsage, formatTokens } from "../statusline";
import { useDismiss } from "../useDismiss";
import { ContextCard } from "./ContextCard";
import { Skeleton } from "./Skeleton";

/** A conversation still being read, which has no figures yet. */
const NO_EVENTS: AgentEvent[] = [];

/**
 * How full the session's context window is, at the end of its top bar's chips: a small bar and
 * the share, in the status line's nearly-full colour from `CONTEXT_NEARLY_FULL` on, drawn moving
 * while the agent compacts. A click opens its card (`ContextCard`), without the usage sections
 * the status line's adds. Its room is held from the start (`MeterHeld`), so that nothing moves
 * when the first report comes. An interactive helper has no conversation to measure.
 * `events` is `undefined` while the conversation is read.
 */
export function ContextMeter(props: { session: Session; events: AgentEvent[] | undefined }) {
    const { session, events = NO_EVENTS } = props;
    const [open, setOpen] = useState(false);
    const wrap = useRef<HTMLDivElement>(null);
    useDismiss(wrap, open, setOpen);
    const usage = contextUsage(events);
    const moving = compacting(events, session.status);
    if (session.interactive) {
        return null;
    }
    if (usage === null) {
        const reading = props.events === undefined;
        return <MeterHeld claude={session.agent === CLAUDE} reading={reading} moving={moving} />;
    }
    const percent = contextPercent(usage);
    const said = `Context window: ${formatTokens(usage.used)} of ${formatTokens(usage.max)} tokens, ${percent}%`;
    return (
        <div className="context-meter-wrap" ref={wrap}>
            <button
                type="button"
                className="context-meter"
                data-tone={contextTone(percent)}
                data-compacting={moving}
                aria-expanded={open}
                aria-haspopup="dialog"
                aria-label={moving ? `${said}. Compacting.` : said}
                title={moving ? `${said}. Compacting…` : said}
                onClick={() => setOpen(!open)}
            >
                <span className="context-meter-track">
                    <span
                        className="context-meter-fill"
                        style={{ width: `${Math.min(percent, 100)}%` }}
                    />
                </span>
                <span className="context-meter-figure">{percent}%</span>
            </button>
            {open && (
                <ContextCard
                    session={session}
                    events={events}
                    usage={usage}
                    place="below"
                    onDone={() => setOpen(false)}
                />
            )}
        </div>
    );
}

/**
 * The meter's room before the first report, at its size, so that nothing beside it moves and
 * its row keeps its height when the report comes. Claude Code reports as a run's first turn
 * starts, and its figure moves with each request until the turn's end reports again: while
 * its conversation is read, a `Skeleton`; once read, a still, empty bar and a quiet "–%", drawn
 * moving only while it compacts. Another agent may never report, so its room is held unseen.
 */
function MeterHeld({
    claude,
    reading,
    moving,
}: {
    claude: boolean;
    reading: boolean;
    moving: boolean;
}) {
    if (claude && reading) {
        return (
            <span className="context-meter-wrap" aria-busy="true">
                <span className="context-meter">
                    <Skeleton className="context-meter-track" />
                    <span className="context-meter-figure">
                        <Skeleton words="00%" />
                    </span>
                </span>
            </span>
        );
    }
    const said = "Context window: no figures yet";
    return (
        <span className="context-meter-wrap" data-unseen={!claude} aria-hidden={!claude}>
            <span
                className="context-meter"
                data-held
                data-compacting={moving}
                role="img"
                aria-label={moving ? `${said}. Compacting.` : said}
                title={said}
            >
                <span className="context-meter-track" />
                <span className="context-meter-figure">–%</span>
            </span>
        </span>
    );
}
