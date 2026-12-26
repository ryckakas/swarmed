import { useContext, useEffect, useState } from "react";
import { api } from "../api";
import type { Session } from "../api/types";
import { age } from "../cleanup";
import { HostAway, NeedsHost } from "../components/NeedsHost";
import { ProviderMark } from "../components/ProviderMark";
import { RoleChip } from "../components/Role";
import { Skeleton } from "../components/Skeleton";
import { TryAgain } from "../components/TryAgain";
import { agentName, iconForAgent } from "../providerIcons";
import { skeletonWidth } from "../skeleton";
import { useStore } from "../store";
import { findSession } from "../tree";
import { useWords } from "../useWords";
import { QuietFold } from "./Folds";
import { useHold } from "./useHold";

interface Props {
    project: string;
    task: string;
    /** How many the task has, as the tree says. */
    count: number;
}

/** A task's closed sessions, folded away under its open ones: looked up, and reopened, from here. */
export function ClosedSessions(props: Props) {
    const words = useWords();
    const [shown, setShown] = useState(false);
    return (
        <>
            <QuietFold shown={shown} onToggle={() => setShown(!shown)}>
                {words.closed(props.count)}
            </QuietFold>
            {shown && <ClosedList {...props} />}
        </>
    );
}

/**
 * The closed ones, which the tree only counts: read as they are unfolded, and again as the number of
 * them changes and once the link is up. What was read, or that it could not be, stays until then.
 */
function useClosed({ project, task, count }: Props) {
    const [read, setRead] = useState<Session[] | null>(null);
    const [failed, setFailed] = useState(false);
    const [trying, setTrying] = useState(false);
    const [tries, setTries] = useState(0);
    const up = useStore((state) => state.link.up);
    // biome-ignore lint/correctness/useExhaustiveDependencies: count and tries have it read anew
    useEffect(() => {
        if (!up) {
            return;
        }
        let current = true;
        const settled = (sessions: Session[] | null) => {
            if (current) {
                setRead((before) => sessions ?? before);
                setFailed(sessions === null);
                setTrying(false);
            }
        };
        setTrying(true);
        api.sessionsClosed(project, task).then(settled, () => settled(null));
        return () => {
            current = false;
            setTrying(false);
        };
    }, [project, task, count, up, tries]);
    return { read, failed, trying, tryAgain: () => setTries((before) => before + 1) };
}

function ClosedList(props: Props) {
    const { read, failed, trying, tryAgain } = useClosed(props);
    const away = useContext(HostAway);
    const projects = useStore((state) => state.projects);
    // One reopened a moment ago is in the tree before they are read again.
    const sessions = read?.filter(({ id }) => !findSession(projects, id)) ?? null;
    const unread = sessions === null && away;
    return (
        <div className="phone-closed" aria-busy={sessions === null && !failed && !away}>
            <ul className="phone-sessions" data-said={sessions === null && (failed || away)}>
                {sessions === null ? (
                    <UnreadRows count={props.count} />
                ) : (
                    sessions.map((session) => (
                        <li key={session.id}>
                            <ClosedRow session={session} />
                        </li>
                    ))
                )}
            </ul>
            {(unread || failed) && (
                <div className="phone-closed-said">
                    <p>
                        {unread
                            ? "Not loaded yet. They are once the Mac can be reached again."
                            : "These could not be loaded."}
                    </p>
                    <NeedsHost>
                        <TryAgain trying={trying} onTry={tryAgain} />
                    </NeedsHost>
                </div>
            )}
        </div>
    );
}

/** The room of `count` rows that are still being read. */
function UnreadRows({ count }: { count: number }) {
    return Array.from({ length: count }, (_, at) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: the rows are alike and never move.
        <li key={at} className="phone-row phone-session" aria-hidden="true">
            <span className="phone-row-mark" />
            <span className="phone-row-text">
                <span className="phone-row-title">
                    <Skeleton width={skeletonWidth(at, 45, 12)} />
                </span>
                <span className="phone-row-note">
                    <Skeleton width={skeletonWidth(at, 25, 6)} />
                </span>
            </span>
        </li>
    ));
}

/** A closed session: it has nothing to open but its sheet, so a tap opens that as a long press does. */
function ClosedRow({ session }: { session: Session }) {
    const words = useWords();
    const askToTidy = useStore((state) => state.askToTidy);
    const ask = () => askToTidy({ closed: session });
    const hold = useHold(ask);
    return (
        <button
            type="button"
            className="phone-row phone-session"
            aria-haspopup="dialog"
            onClick={ask}
            {...hold}
        >
            <span className="phone-row-mark" />
            <span className="phone-row-text">
                <span className="phone-row-title">{session.title || words.untitled}</span>
                <span className="phone-row-note">
                    <span>Last active {age(session.active_at, Date.now() / 1000)}</span>
                </span>
            </span>
            <RoleChip role={session.role} />
            <ProviderMark icon={iconForAgent(session.agent)} label={agentName(session.agent)} />
        </button>
    );
}
