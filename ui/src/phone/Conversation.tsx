import { type ReactNode, useContext, useMemo, useState } from "react";
import type { AgentEvent, Project, Session, Task } from "../api/types";
import { placeName } from "../chats";
import { FullViews, type Views } from "../components/fullView";
import { HelperView } from "../components/HelperView";
import { MoreIcon } from "../components/IconButton";
import { HostAway } from "../components/NeedsHost";
import { OnTheMac, onMacOnly } from "../components/OnTheMac";
import { useSendsToBackground } from "../components/options";
import { Facts } from "../components/SessionPane";
import { SetupPanel } from "../components/SetupPanel";
import { StatusMark } from "../components/StatusMark";
import { Transcript } from "../components/Transcript";
import { Covered, useCovered } from "../components/touch";
import { standing } from "../deciding";
import { hasChanges } from "../groups";
import { isOpenRequest, openRequests } from "../pending";
import { scrollKey } from "../scrollSpot";
import { CONVERSATION_SHOWN, type PhoneShows, useStore } from "../store";
import { type Item, toItems } from "../transcript";
import { findSessionHome } from "../tree";
import { useWords } from "../useWords";
import { Changes, Commented } from "./Changes";
import { Dock } from "./Dock";
import { FilePage } from "./FilePage";
import { countOf } from "./lots";
import { MessageBox } from "./MessageBox";
import { NextStrip } from "./NextStrip";
import { ReviewFoot } from "./ReviewFoot";
import { useMovedBy } from "./useHold";
import { useListed } from "./useListed";
import { useLots } from "./useLots";
import { ViewHead } from "./ViewHead";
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
 *
 * Where its task has changes, a second tab beside the conversation lists them, and a file of theirs
 * opens over all of it. What lies under the file stays drawn, out of sight and out of reach, so that
 * the list is where it was left, and what the agent asks keeps what was typed in answer to it. As
 * the file comes and goes, and as the tab changes, the second tap of a double tap is nobody's: the
 * way back, and Send, lie where others lie under them.
 *
 * A view of the agent's, or an app, fills all of it too, from the place it has in what was said
 * (`components/fullView.ts`).
 */
export function Conversation({ session, onBack }: Props) {
    const projects = useStore((state) => state.projects);
    const events = useLastRead(useStore((state) => state.events[session.id]));
    const shows = useStore((state) => state.phoneShows[session.id]) ?? CONVERSATION_SHOWN;
    const words = useWords();
    const home = findSessionHome(projects, session);
    if (!home) {
        return null;
    }
    const { project, task } = home;
    const tabs = hasChanges(project) && !session.interactive;
    const { tab, file } = tabs ? shows : CONVERSATION_SHOWN;
    return (
        <article className="phone-conversation">
            <Under session={session} file={file !== null} tab={tab} view={shows.view}>
                <Head
                    session={session}
                    where={`${placeName(project.name, words)} / ${task.name}`}
                    onBack={onBack}
                >
                    {tabs && <Tabs sessionId={session.id} shown={tab} />}
                </Head>
                <SetupPanel project={project.name} task={task} />
                {session.interactive ? (
                    <>
                        <HelperView session={session} events={events ?? NO_EVENTS} />
                        <NextStrip sessionId={session.id} />
                    </>
                ) : (
                    <Talk
                        session={session}
                        home={home}
                        events={events}
                        tab={tab}
                        hidden={file !== null}
                    />
                )}
            </Under>
            {file && <FilePage session={session} file={file} />}
        </article>
    );
}

interface UnderProps {
    session: Session;
    /** Whether a file is open over it. */
    file: boolean;
    tab: PhoneShows["tab"];
    /** The view in it that fills the screen, by its id; `null` for none. */
    view: string | null;
    children: ReactNode;
}

/**
 * All of a conversation but the `file` open over it, which puts it out of reach. So does a `view`
 * that fills the screen, for all but that: it is one of what is in here, and `inert` would hold it
 * too.
 */
function Under({ session, file, tab, view, children }: UnderProps) {
    const covered = useCovered() || file;
    const viewing = view !== null;
    const views = useViews(session, view, covered);
    useMovedBy(`${tab} ${file} ${viewing}`);
    return (
        <Covered value={covered || viewing}>
            <FullViews value={views}>
                <div
                    className="phone-conversation-under"
                    data-covered={file}
                    data-viewing={viewing}
                    inert={file}
                >
                    {children}
                </div>
            </FullViews>
        </Covered>
    );
}

/** What the views and apps in the conversation of `session` need to fill the screen, as `full` does. */
function useViews(session: Session, full: string | null, covered: boolean): Views {
    return useMemo(() => {
        const { showOnPhone } = useStore.getState();
        const close = (id: string | null) => {
            // One that goes with its session, closed on the Mac, leaves nothing to say it of.
            if (useStore.getState().phoneShows[session.id]?.view === id) {
                showOnPhone(session.id, { view: null });
            }
        };
        return {
            full,
            covered,
            open: (id) => showOnPhone(session.id, { view: id }),
            close,
            head: (name) => <ViewHead session={session} name={name} onClose={() => close(full)} />,
        };
    }, [session, full, covered]);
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

/**
 * Whose conversation it is, the way back, and three dots for what can be done with it (`Tidy`). Its
 * tabs are on a line under that, or beside it on a screen that is wide and low.
 */
function Head({
    session,
    where,
    onBack,
    children,
}: {
    session: Session;
    /** The repository and the task it is in. */
    where: string;
    onBack: () => void;
    children: ReactNode;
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
            {children}
        </header>
    );
}

/**
 * The conversation, or what the task changed. The second says how many comments on that are not sent
 * yet, a number laid over it, so that they are not forgotten from the first. How many files there
 * are it does not say: they would be read over the phone's network after every tool call for it.
 */
function Tabs({ sessionId, shown }: { sessionId: number; shown: PhoneShows["tab"] }) {
    const words = useWords();
    const showOnPhone = useStore((state) => state.showOnPhone);
    const comments = countOf(useLots(sessionId));
    const tabs: [PhoneShows["tab"], ReactNode][] = [
        ["talk", "Conversation"],
        [
            "changes",
            <>
                {words.changes}
                <Commented key="count" count={comments} />
            </>,
        ],
    ];
    return (
        <div
            className="phone-shows"
            role="tablist"
            aria-label={`What to show of this ${words.session}`}
        >
            {tabs.map(([tab, label]) => (
                <button
                    key={tab}
                    type="button"
                    role="tab"
                    className="phone-shows-tab"
                    aria-selected={tab === shown}
                    onClick={() => showOnPhone(sessionId, { tab })}
                >
                    <span>{label}</span>
                </button>
            ))}
        </div>
    );
}

interface TalkProps {
    session: Session;
    home: { project: Project; task: Task };
    events: AgentEvent[] | undefined;
    tab: PhoneShows["tab"];
    /** Whether a file open over it hides it all. */
    hidden: boolean;
}

/**
 * What the chosen tab shows, and under it what the agent asks, then the message box or what sends
 * the comments on the changes. What it asks is docked there, where a thumb reaches it and the
 * keyboard never covers it, and so is left out of the transcript until it is answered. It is there
 * in both tabs and stays drawn as they change, with an answer half typed in it.
 */
function Talk({ session, home, events, tab, hidden }: TalkProps) {
    const words = useWords();
    const items = useMemo(() => toItems(events ?? NO_EVENTS, words), [events, words]);
    const asked = openRequests(items);
    const served = !onMacOnly("task_changes");
    const changes = tab === "changes";
    const listed = useListed(session, home, { on: changes && served, held: hidden });
    return (
        <>
            {!changes && <Said session={session} task={home.task} events={events} items={items} />}
            {changes && served && <Changes session={session} listed={listed} asked={asked} />}
            {changes && !served && (
                <OnTheMac
                    said="What this task changed is in Swarmed on the Mac."
                    className="phone-changes-on-the-mac"
                />
            )}
            <NextStrip sessionId={session.id} />
            <Dock requests={asked} sessionId={session.id} />
            {!changes && <MessageBox session={session} asked={asked.length > 0} />}
            {changes && served && (
                <ReviewFoot
                    sessionId={session.id}
                    taskId={listed.task.id}
                    source={listed.source}
                    asked={asked.length > 0}
                />
            )}
        </>
    );
}

interface SaidProps {
    session: Session;
    task: Task;
    events: AgentEvent[] | undefined;
    items: Item[];
}

/** What was said, without what the agent still asks. */
function Said({ session, task, events, items }: SaidProps) {
    const sendsToBackground = useSendsToBackground(session.agent);
    const said = useMemo(() => items.filter((item) => !isOpenRequest(item)), [items]);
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
