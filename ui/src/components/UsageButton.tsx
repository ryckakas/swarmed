import { type RefObject, useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { AccountUsage, AgentEvent, Session, UsageShown, UsageSide } from "../api/types";
import { agentName } from "../providerIcons";
import { accountWindows, limitLevel, limitWarning, warningLine } from "../rateLimit";
import {
    type Asked,
    answerHeard,
    answerWait,
    askedDetail,
    askedLine,
    figuresKey,
    underWay,
    usageFailures,
    usageFigures,
    waitedShare,
} from "../usageAsk";
import { coinsAbout } from "../usageShown";
import { useAccountUsage } from "../useAccountUsage";
import { useWords } from "../useWords";
import { CoinsIcon } from "./IconButton";
import { UsageSections } from "./UsageSections";

/**
 * The coins in a supported agent's header: they open the plan's usage overview and ask its
 * reader for fresh figures. Between askings, its sessions share the last figures heard.
 * While a question is under way the coins pulse, with the overview closed too. How the
 * figures are shown is the reader's to say (`shown`), never decided here by the agent's id.
 */
export function UsageButton({
    session,
    events,
    shown,
}: {
    session: Session;
    events: AgentEvent[];
    shown: UsageShown;
}) {
    const words = useWords();
    const [open, setOpen] = useState(false);
    // Past the warning, the coins say so before they are opened, until the window resets.
    const { usage, now } = useAccountUsage(session.agent);
    const { asked, ask, before } = useAsking(session, events, usage, shown.no_answer);
    const wrap = useRef<HTMLDivElement>(null);
    useDismiss(wrap, open, setOpen);

    const toggle = () => {
        if (!(open || underWay(asked))) {
            ask();
        }
        setOpen(!open);
    };
    const warning = limitWarning(accountWindows(usage, now));
    const about = coinsAbout(shown, words, agentName(session.agent));
    const label = warning ? `${about} ${warningLine(warning)}` : about;
    return (
        <div className="usage-wrap" ref={wrap}>
            <button
                type="button"
                className="icon-button usage-coins"
                aria-label={label}
                title={label}
                aria-expanded={open}
                aria-haspopup="dialog"
                data-asking={underWay(asked)}
                onClick={toggle}
            >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <CoinsIcon />
                </svg>
                {warning && (
                    <svg
                        className="usage-mark"
                        data-level={limitLevel(warning)}
                        viewBox="0 0 10 10"
                        aria-hidden="true"
                    >
                        <path d="M5 1.2 9.2 8.8H.8z" />
                    </svg>
                )}
            </button>
            {open && (
                <UsageOverview
                    session={session}
                    events={events}
                    shows={shown.shows}
                    asked={asked ?? { state: "asking" }}
                    same={before !== null && figuresKey(usage) === before}
                    onAsk={ask}
                />
            )}
        </div>
    );
}

/**
 * The overview the coins open: where asking stands, the figures, and a button to ask again.
 * Asking shows at every step: while the question is held back or goes, a pulsing dot, a bar
 * and a line that say it is refreshing, in how many seconds while held back, and that the
 * figures shown until then are the latest heard; once answered, the time to the second,
 * whether the figures are new or the same, and a moment's light on them. The figures are
 * drawn as they are throughout, never dimmed.
 */
function UsageOverview({
    session,
    events,
    shows,
    asked,
    same,
    onAsk,
}: {
    session: Session;
    events: AgentEvent[];
    shows: UsageSide;
    asked: Asked;
    same: boolean;
    onAsk: () => void;
}) {
    const words = useWords();
    const now = useClock(asked.state === "waiting");
    const busy = underWay(asked);
    const answered = asked.state === "asked" ? asked.at.getTime() : null;
    const reader = agentName(session.agent);
    const detail = askedDetail(asked, now, reader);
    return (
        <div className="usage-overview" role="dialog" aria-label={words.usage}>
            <p className="usage-overview-title">{words.usage}</p>
            <div className="usage-asked" data-busy={busy}>
                <p className="usage-asked-line">{askedLine(asked, now, same, reader)}</p>
                {busy && <RefreshBar share={waitedShare(asked, now)} />}
                {detail && <p className="usage-asked-detail">{detail}</p>}
            </div>
            <div
                // A new answer draws the figures anew, which lights them up once.
                key={answered ?? "figures"}
                className="usage-overview-figures"
                data-fresh={answered !== null}
            >
                <UsageSections
                    agent={session.agent}
                    shows={shows}
                    events={events}
                    look="overview"
                />
            </div>
            <div className="usage-overview-foot">
                <button type="button" className="button" disabled={busy} onClick={onAsk}>
                    {busy ? words.asking : words.askAgain}
                </button>
            </div>
        </div>
    );
}

/**
 * A thin bar under the line that says the overview is refreshing: filled as far as the wait
 * for Claude Code's copy to run out has come (`share`), or moving to and fro while the question
 * is asked and there is no telling how long the answer takes (`null`).
 */
function RefreshBar({ share }: { share: number | null }) {
    const measured = share !== null;
    return (
        <div
            className="usage-refresh"
            role="progressbar"
            aria-label="Refreshing"
            aria-valuemin={measured ? 0 : undefined}
            aria-valuemax={measured ? 100 : undefined}
            aria-valuenow={measured ? Math.round(share * 100) : undefined}
            data-measured={measured}
        >
            <span
                className="usage-refresh-fill"
                style={measured ? { width: `${share * 100}%` } : undefined}
            />
        </div>
    );
}

/** The time, drawn again every second while `ticking`, as a countdown needs. */
function useClock(ticking: boolean): Date {
    const [now, setNow] = useState(() => new Date());
    useEffect(() => {
        if (!ticking) {
            return;
        }
        setNow(new Date());
        const timer = setInterval(() => setNow(new Date()), 1000);
        return () => clearInterval(timer);
    }, [ticking]);
    return ticking ? now : new Date();
}

/** How long an answer may take once the question goes: Claude Code may have to start first. */
const ANSWER_WAIT_MS = 30_000;

/**
 * Asking the session's reader for the usage, and where that stands. The call returns once
 * the question is sent, or set to go once Claude Code's own copy of the figures is old enough
 * for it to fetch them again; the answer is the next usage figure among the session's events
 * from then on. With none in time, `noAnswer` is said: the reader's own word for why.
 */
function useAsking(
    session: Session,
    events: AgentEvent[],
    usage: AccountUsage | null,
    noAnswer: string,
) {
    const [asked, setAsked] = useState<Asked | null>(null);
    // The figures as they were when the question was asked, to say whether the answer changed them.
    const [before, setBefore] = useState<string | null>(null);
    // How many figures there were when the question went out, while it waits for an answer.
    const [waitingFrom, setWaitingFrom] = useState<number | null>(null);
    const [failuresFrom, setFailuresFrom] = useState(0);
    const figures = usageFigures(events);
    const failures = usageFailures(events);
    const failure = failures[failuresFrom];
    useEffect(() => {
        if (waitingFrom === null) {
            return;
        }
        if (failure !== undefined) {
            setWaitingFrom(null);
            setAsked({ state: "failed", error: failure });
            return;
        }
        const heard = answerHeard(asked, waitingFrom, figures, Date.now());
        if (heard === "early") {
            // Figures heard before the question went answer something else: its answer is next.
            setWaitingFrom(figures);
        } else if (heard === "answer") {
            setWaitingFrom(null);
            setAsked({ state: "asked", at: new Date() });
        }
    }, [asked, figures, waitingFrom, failure]);
    useEffect(() => {
        if (waitingFrom === null) {
            return;
        }
        const timer = setTimeout(
            () => {
                setWaitingFrom(null);
                setAsked({ state: "failed", error: noAnswer });
            },
            answerWait(asked, Date.now(), ANSWER_WAIT_MS),
        );
        return () => clearTimeout(timer);
    }, [asked, waitingFrom, noAnswer]);
    const ask = () => {
        setAsked({ state: "asking" });
        setBefore(figuresKey(usage));
        setWaitingFrom(figures);
        setFailuresFrom(failures.length);
        api.sessionUsageRefresh(session.id).then(
            ({ waits_until, copy_fetched_at }) => {
                if (waits_until !== null && copy_fetched_at !== null) {
                    const goesAt = new Date(waits_until);
                    setAsked({ state: "waiting", goesAt, copyFrom: new Date(copy_fetched_at) });
                }
            },
            (error: unknown) => {
                setWaitingFrom(null);
                setAsked({ state: "failed", error: String(error) });
            },
        );
    };
    return { asked, ask, before };
}

/** Closes what is open when the user presses Escape or clicks anywhere outside `inside`. */
export function useDismiss(
    inside: RefObject<HTMLElement | null>,
    open: boolean,
    setOpen: (open: boolean) => void,
) {
    useEffect(() => {
        if (!open) {
            return;
        }
        const onPointer = (event: PointerEvent) => {
            if (!inside.current?.contains(event.target as Node)) {
                setOpen(false);
            }
        };
        const onKey = (event: KeyboardEvent) => {
            if (event.key === "Escape") {
                setOpen(false);
            }
        };
        document.addEventListener("pointerdown", onPointer);
        document.addEventListener("keydown", onKey);
        return () => {
            document.removeEventListener("pointerdown", onPointer);
            document.removeEventListener("keydown", onKey);
        };
    }, [inside, open, setOpen]);
}
