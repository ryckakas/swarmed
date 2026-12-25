import type { ReactNode } from "react";
import type { MarkColour, Project, Session, Task } from "../api/types";
import { inSidebarOrder, placeName } from "../chats";
import { HighlightWords } from "../components/Highlight";
import { RunningDeviceIcon, TurningGlobeIcon } from "../components/IconButton";
import { StatusMark } from "../components/StatusMark";
import {
    ChatIcon,
    FoldChevron,
    GroupRowIcon,
    HookBadge,
    RepositoryIcon,
    type RowKind,
    SetupFlag,
    SetupLine,
    TaskIcon,
} from "../components/TreeParts";
import { badgeLabel, devicesShown } from "../devices";
import { doneSaid, doneTasks, openTasks } from "../putAway";
import { awakeSessions, snoozedMark, snoozedSessions } from "../snooze";
import { useStore } from "../store";
import {
    foldedSummary,
    nestedSessions,
    parentElsewhere,
    projectBackground,
    projectStatus,
    projectUnread,
    saysNoSessions,
} from "../tree";
import { useWords } from "../useWords";
import { capitalized, withArticle } from "../wording";
import { Menu } from "./Menu";
import { ScreenHead } from "./ScreenHead";
import { SessionRow } from "./SessionRow";

/**
 * Every repository, group and chat with its tasks and their sessions, as the sidebar lists them:
 * the same order, the same folds (the store's) and the same words. What the sidebar offers under
 * the pointer, and what only says something there, is left out.
 */
export function TaskList() {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    // The chats' home stays in the tree once its last chat is gone, and says nothing then.
    const places = inSidebarOrder(projects).filter((one) => !one.chats || listed(one).length > 0);
    return (
        <main className="phone-screen">
            <ScreenHead title={capitalized(words.terms.tasks)}>
                <Menu />
            </ScreenHead>
            <div className="phone-scroll">
                {places.length === 0 ? (
                    <Nothing />
                ) : (
                    places.map((place) => <Place key={place.id} place={place} />)
                )}
            </div>
        </main>
    );
}

/** The tasks listed under a place. A chat is never put away, so all of them are there. */
function listed(place: Project): Task[] {
    return place.chats ? place.tasks.filter((task) => !task.archived) : openTasks(place);
}

function kindOf(place: Project): RowKind {
    if (place.chats) {
        return "chat";
    }
    return place.group ? "group" : "repository";
}

/** Nothing to list yet: a repository is a folder on the Mac, so it is added there. */
function Nothing() {
    const words = useWords();
    return (
        <div className="phone-nothing">
            <p>{words.noRepositories}</p>
            <p>
                Add one on the Mac to start {withArticle(words.terms.task)} in it. It shows here as
                soon as it is there.
            </p>
        </div>
    );
}

interface FoldProps {
    heading: "h2" | "h3";
    folded: boolean;
    highlight?: MarkColour | null;
    onToggle(): void;
    children: ReactNode;
}

/** A name that folds away what is under it and brings it back; all of its row is the button. */
function Fold({ heading: Heading, folded, highlight = null, onToggle, children }: FoldProps) {
    return (
        <Heading className="phone-fold">
            <button
                type="button"
                className="phone-row"
                data-highlight={highlight ?? undefined}
                aria-expanded={!folded}
                onClick={onToggle}
            >
                <FoldChevron />
                {children}
            </button>
        </Heading>
    );
}

const PLACE_ICONS = {
    chat: <ChatIcon />,
    group: <GroupRowIcon />,
    repository: <RepositoryIcon />,
};

function Place({ place }: { place: Project }) {
    const words = useWords();
    const folded = useStore((state) => state.folded.includes(place.id));
    const toggleFolded = useStore((state) => state.toggleFolded);
    const now = useStore((state) => state.snoozeNow);
    const kind = kindOf(place);
    const tasks = listed(place);
    const done = place.chats ? [] : doneTasks(place);
    // Folded, it still shows whether one of its sessions needs something.
    const status = folded ? projectStatus(place, now) : null;
    return (
        <section className="phone-place">
            <Fold heading="h2" folded={folded} onToggle={() => toggleFolded(place.id)}>
                {PLACE_ICONS[kind]}
                <span className="phone-name">{placeName(place.name, words)}</span>
                {status && (
                    <StatusMark
                        status={status}
                        unread={projectUnread(place, now)}
                        background={projectBackground(place)}
                    />
                )}
                {folded && <span className="phone-count">{tasks.length}</span>}
            </Fold>
            {!folded && tasks.length === 0 && done.length === 0 && (
                <p className="phone-line">{words.noTasks}</p>
            )}
            {!folded && tasks.map((task) => <TaskRows key={task.id} task={task} kind={kind} />)}
            {!folded && done.length > 0 && <Done place={place.id} tasks={done} kind={kind} />}
        </section>
    );
}

/** The tasks put away, folded under the others until the user unfolds them. */
function Done({ place, tasks, kind }: { place: number; tasks: Task[]; kind: RowKind }) {
    const words = useWords();
    const shown = useStore((state) => state.doneShown.includes(place));
    const toggleDoneShown = useStore((state) => state.toggleDoneShown);
    return (
        <div className="phone-done">
            <QuietFold shown={shown} onToggle={() => toggleDoneShown(place)}>
                {words.done(tasks.length)}
            </QuietFold>
            {shown && tasks.map((task) => <TaskRows key={task.id} task={task} kind={kind} />)}
        </div>
    );
}

interface QuietFoldProps {
    shown: boolean;
    onToggle(): void;
    children: ReactNode;
}

/** A quiet line that unfolds into what is put aside: snoozed sessions, finished tasks. */
function QuietFold({ shown, onToggle, children }: QuietFoldProps) {
    return (
        <button
            type="button"
            className="phone-row phone-quiet"
            aria-expanded={shown}
            onClick={onToggle}
        >
            <FoldChevron />
            {children}
        </button>
    );
}

/** A task and, unless it is folded, its sessions. */
function TaskRows({ task, kind }: { task: Task; kind: RowKind }) {
    const folded = useStore((state) => state.foldedTasks.includes(task.id));
    const toggleTaskFolded = useStore((state) => state.toggleTaskFolded);
    const now = useStore((state) => state.snoozeNow);
    const summary = folded ? foldedSummary(task, now) : null;
    return (
        <div className="phone-task">
            <Fold
                heading="h3"
                folded={folded}
                highlight={task.highlight}
                onToggle={() => toggleTaskFolded(task.id)}
            >
                <TaskIcon kind={kind} />
                <span className="phone-name">{task.name}</span>
                <HighlightWords colour={task.highlight} />
                <SetupFlag task={task} />
                <Running task={task} />
                {summary?.status && (
                    <StatusMark
                        status={summary.status}
                        unread={summary.unread}
                        background={summary.background}
                    />
                )}
                {summary && <span className="phone-count">{summary.count}</span>}
            </Fold>
            {!folded && <TaskSessions task={task} />}
        </div>
    );
}

/**
 * What runs in a task beside its sessions, which is never hidden: its hook, its browser and its
 * devices. They only say so; what they show is on the Mac's screen.
 */
function Running({ task }: { task: Task }) {
    const words = useWords();
    const starting = useStore((state) => state.devicesStarting[task.id]);
    const windowed = useStore((state) => state.settings?.android_display === "window");
    return (
        <>
            <HookBadge task={task} />
            {task.browser && (
                <span
                    className="issue-badge browser-badge"
                    role="img"
                    aria-label="Its own browser runs"
                >
                    <svg viewBox="0 0 16 16" aria-hidden="true">
                        <TurningGlobeIcon />
                    </svg>
                </span>
            )}
            {devicesShown(task.devices, starting, windowed).map((mark) => (
                <span
                    key={mark.platform}
                    className="issue-badge device-badge"
                    data-platform={mark.platform}
                    data-ready={mark.ready}
                    role="img"
                    aria-label={badgeLabel(mark, words.terms.task)}
                >
                    <svg viewBox="0 0 16 16" aria-hidden="true">
                        <RunningDeviceIcon platform={mark.platform} ready={mark.ready} />
                    </svg>
                </span>
            ))}
        </>
    );
}

/**
 * A task's sessions that are awake, each under the one it works for, then the line to its snoozed
 * ones, and how many are closed.
 */
function TaskSessions({ task }: { task: Task }) {
    const words = useWords();
    const now = useStore((state) => state.snoozeNow);
    const awake = awakeSessions(task.sessions, now);
    const asleep = snoozedSessions(task.sessions, now);
    const done = doneSaid(task, Date.now() / 1000);
    return (
        <>
            {done && <p className="phone-line">{done}</p>}
            <SetupLine task={task} />
            {saysNoSessions(task) && <p className="phone-line">{words.noSessions}</p>}
            <ul className="phone-sessions">
                {nestedSessions(awake).map(({ session, depth }) => (
                    <li key={session.id}>
                        <SessionRow
                            session={session}
                            depth={depth}
                            elsewhere={parentElsewhere(awake, session)}
                        />
                    </li>
                ))}
            </ul>
            {asleep.length > 0 && <Snoozed task={task.id} sessions={asleep} />}
            {task.closed > 0 && <p className="phone-line">{words.closed(task.closed)}</p>}
        </>
    );
}

/** A task's snoozed sessions, folded away; the line shows the mark of what still runs or waits. */
function Snoozed({ task, sessions }: { task: number; sessions: Session[] }) {
    const words = useWords();
    const shown = useStore((state) => state.snoozedShown.includes(task));
    const toggleSnoozedShown = useStore((state) => state.toggleSnoozedShown);
    const atWork = snoozedMark(sessions);
    return (
        <>
            <QuietFold shown={shown} onToggle={() => toggleSnoozedShown(task)}>
                {atWork && <StatusMark status={atWork.status} background={atWork.background} />}
                {words.snoozed(sessions.length)}
            </QuietFold>
            {shown && (
                <ul className="phone-sessions">
                    {sessions.map((session) => (
                        <li key={session.id}>
                            <SessionRow session={session} asleep={true} />
                        </li>
                    ))}
                </ul>
            )}
        </>
    );
}
