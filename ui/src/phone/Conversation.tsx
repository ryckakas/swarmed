import { useContext, useMemo, useState } from "react";
import type { AgentEvent, Session, Task } from "../api/types";
import { placeName } from "../chats";
import { HelperView } from "../components/HelperView";
import { MoreIcon } from "../components/IconButton";
import { HostAway } from "../components/NeedsHost";
import { useSendsToBackground } from "../components/options";
import { Facts } from "../components/SessionPane";
import { SetupPanel } from "../components/SetupPanel";
import { StatusMark } from "../components/StatusMark";
import { Transcript } from "../components/Transcript";
import { standing } from "../deciding";
import { isOpenRequest, openRequests } from "../pending";
import { scrollKey } from "../scrollSpot";
import { useStore } from "../store";
import { toItems } from "../transcript";
import { findSessionHome } from "../tree";
import { useWords } from "../useWords";
import { Dock } from "./Dock";
import { MessageBox } from "./MessageBox";
import { NextStrip } from "./NextStrip";
import "./conversation.css";

/** Stands in for a transcript that has not been read, without a new array on every render. */
const NO_EVENTS: AgentEvent[] = [];

interface Props {
    session: Session;
    /** Leads back to the list it was opened from; Back does the same by itself. */
    onBack: () => void;
}

/**
 * A session's conversation, filling the phone's screen: whose it is, what was said, what the
 * agent asks, and the message box, which stay in this order at every height the on-screen
 * keyboard leaves. A helper that runs in a terminal has only a note of where that is.
 */
export function Conversation({ session, onBack }: Props) {
    const projects = useStore((state) => state.projects);
    const events = useLastRead(useStore((state) => state.events[session.id]));
    const words = useWords();
    const home = findSessionHome(projects, session);
    if (!home) {
        return null;
    }
    const { project, task } = home;
    return (
        <article className="phone-conversation">
            <Head
                session={session}
                where={`${placeName(project.name, words)} / ${task.name}`}
                onBack={onBack}
            />
            <SetupPanel project={project.name} task={task} />
            {session.interactive ? (
                <>
                    <HelperView session={session} events={events ?? NO_EVENTS} />
                    <NextStrip sessionId={session.id} />
                </>
            ) : (
                <Talk session={session} task={task} events={events} />
            )}
        </article>
    );
}

/**
 * `events`, or the last there were while there are none: every link made to the Mac has them read
 * again (`reloaded`), and what one is reading does not go meanwhile. For the conversation of one
 * session, as each has a `Conversation` of its own.
 */
export function useLastRead(events: AgentEvent[] | undefined): AgentEvent[] | undefined {
    const [last, setLast] = useState(events);
    if (events !== undefined && events !== last) {
        setLast(events);
    }
    return events ?? last;
}

/** Whose conversation it is, the way back, and three dots for what can be done with it (`Tidy`). */
function Head({
    session,
    where,
    onBack,
}: {
    session: Session;
    /** The repository and the task it is in. */
    where: string;
    onBack: () => void;
}) {
    const words = useWords();
    const askToTidy = useStore((state) => state.askToTidy);
    return (
        <header className="phone-conversation-head">
            <button
                type="button"
                className="phone-icon-button"
                aria-label="Back to the list"
                onClick={onBack}
            >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M13 8H3.5M7.5 3.5 3 8l4.5 4.5" />
                </svg>
            </button>
            <StatusMark
                status={standing(session)}
                unread={session.unread}
                background={session.background}
            />
            <div className="phone-conversation-name">
                <h1>{session.title || words.untitled}</h1>
                <p>{where}</p>
            </div>
            <button
                type="button"
                className="phone-icon-button"
                aria-label={`Tidy this ${words.session}`}
                aria-haspopup="dialog"
                onClick={() => askToTidy({ open: session.id })}
            >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <MoreIcon />
                </svg>
            </button>
        </header>
    );
}

/**
 * What was said, and under it what the agent asks and the message box. What it asks is docked
 * there, where a thumb reaches it and the keyboard never covers it, and so is left out of the
 * transcript until it is answered.
 */
function Talk({
    session,
    task,
    events,
}: {
    session: Session;
    task: Task;
    events: AgentEvent[] | undefined;
}) {
    const words = useWords();
    const sendsToBackground = useSendsToBackground(session.agent);
    const items = useMemo(() => toItems(events ?? NO_EVENTS, words), [events, words]);
    const said = useMemo(() => items.filter((item) => !isOpenRequest(item)), [items]);
    const asked = openRequests(items);
    return (
        <>
            {events === undefined && <Unread />}
            {events?.length === 0 && <Facts session={session} task={task} />}
            {events !== undefined && events.length > 0 && (
                <Transcript
                    sessionId={session.id}
                    place={scrollKey(session.id)}
                    events={events}
                    items={said}
                    working={session.status === "working"}
                    sendsToBackground={sendsToBackground}
                />
            )}
            <NextStrip sessionId={session.id} />
            <Dock requests={asked} sessionId={session.id} />
            <MessageBox session={session} asked={asked.length > 0} />
        </>
    );
}

/** In place of a conversation that was never read: that it is being read, or cannot be for now. */
function Unread() {
    const words = useWords();
    const away = useContext(HostAway);
    return (
        <p className="aside loading">
            {away
                ? "This conversation was not loaded yet. It is once the Mac can be reached again."
                : words.loadingConversation}
        </p>
    );
}
