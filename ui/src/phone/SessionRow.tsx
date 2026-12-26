import type { CSSProperties } from "react";
import { api } from "../api";
import type { Mark, Session } from "../api/types";
import { HighlightWords } from "../components/Highlight";
import { ProviderMark } from "../components/ProviderMark";
import { RoleChip } from "../components/Role";
import { StatusMark, useStatusParts } from "../components/StatusMark";
import { DRAWN_DEPTH, hangsOff } from "../components/TreeParts";
import { standing } from "../deciding";
import { statusPartsSaid } from "../inBackground";
import { agentName, iconForAgent } from "../providerIcons";
import { clockTime } from "../rateLimit";
import { wakeTime } from "../snooze";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { statusKind } from "../wording";
import { useHold } from "./useHold";

interface Props {
    session: Session;
    /** The repository and the task it is in, where the list does not stand under them. */
    place?: string;
    /** How many steps it is set in, under the ones it works for. */
    depth?: number;
    /** The session it works for, where that one is not listed above it. */
    elsewhere?: number | null;
    /** Whether it is listed as snoozed, saying when it wakes. */
    asleep?: boolean;
}

/**
 * A session in a list of the phone's: its mark, its title, and under it in words what the sidebar
 * leaves to a tooltip, which a finger never sees. All of the row is one button that opens it, and
 * pressed long it opens the sheet of what can be done with it (`Tidy`).
 */
export function SessionRow(props: Props) {
    const { session, place, depth = 0, elsewhere = null, asleep = false } = props;
    const words = useWords();
    const open = useStore((state) => state.open);
    const askToTidy = useStore((state) => state.askToTidy);
    const hold = useHold(() => askToTidy({ open: session.id }));
    // Asleep, it does not ask to be read, as the counts and the inbox have it.
    const unread = session.unread && !asleep;
    const said = statusPartsSaid(useStatusParts(standing(session), unread, session.background));
    const parent = depth > 0 ? session.parent : null;
    return (
        <button
            type="button"
            className="phone-row phone-session"
            data-status={statusKind(standing(session), unread)}
            data-nested={depth > 0}
            data-highlight={session.highlight ?? undefined}
            style={{ "--depth": Math.min(depth, DRAWN_DEPTH) } as CSSProperties}
            onClick={() => void open(api, session.id)}
            {...hold}
        >
            {/* The words beside it say the same. */}
            <span className="phone-row-mark" aria-hidden="true">
                <StatusMark
                    status={standing(session)}
                    unread={unread}
                    background={session.background}
                    label={said}
                />
            </span>
            <span className="phone-row-text">
                <span className="phone-row-title">
                    {session.title || words.untitled}
                    <HighlightWords colour={session.highlight} />
                </span>
                <span className="phone-row-note">
                    <span className="phone-status">{said}</span>
                    {place !== undefined && <span className="phone-row-place">{place}</span>}
                    {asleep && (
                        <span>until {wakeTime(session.snoozed_until ?? 0, new Date())}</span>
                    )}
                    {session.continue_at !== null && (
                        <span>goes on at {clockTime(session.continue_at, new Date())}</span>
                    )}
                    {elsewhere !== null && <span>{words.worksFor(elsewhere)}</span>}
                    {session.mark && <MarkSaid mark={session.mark} />}
                    {parent !== null && (
                        <span className="unseen">{hangsOff(words, session, parent)}</span>
                    )}
                </span>
            </span>
            <RoleChip role={session.role} />
            <ProviderMark icon={iconForAgent(session.agent)} label={agentName(session.agent)} />
        </button>
    );
}

/** The mark an agent put on its session: its colour, and its words if it has any. */
function MarkSaid({ mark }: { mark: Mark }) {
    return (
        <span className={`session-mark mark-${mark.colour}`}>
            <span className="session-mark-dot" aria-hidden="true" />
            {mark.label === "" ? (
                <span className="unseen">Marked {mark.colour}</span>
            ) : (
                <span className="session-mark-label">{mark.label}</span>
            )}
        </span>
    );
}
