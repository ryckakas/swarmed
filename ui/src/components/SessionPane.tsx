import { useMemo } from "react";
import { forkSession, snoozeSession } from "../actions";
import { api } from "../api";
import type { AgentEvent, Project, Session, Task } from "../api/types";
import { isSwarm } from "../appearance";
import { artifactName, artifactsOf } from "../artifacts";
import { placeName } from "../chats";
import { writtenHotkey } from "../hotkeys";
import { statusPartsSaid } from "../inBackground";
import { sessionKept } from "../pinned";
import { agentName, iconForAgent } from "../providerIcons";
import { scrollKey } from "../scrollSpot";
import { snoozed, wakeTime } from "../snooze";
import { useStore } from "../store";
import { findSession, findSessionHome } from "../tree";
import { useWords } from "../useWords";
import { capitalized, type Words } from "../wording";
import { CarryOnButton } from "./CarryOnDialog";
import { Composer } from "./Composer";
import { HelperView } from "./HelperView";
import {
    ArtifactIcon,
    CloudIcon,
    EndIcon,
    ForkIcon,
    GlobeIcon,
    IconButton,
    PanelIcon,
    SnoozeIcon,
} from "./IconButton";
import { NewTask } from "./NewTask";
import { CLAUDE, useAgents, useSendsToBackground, useUsageShown } from "./options";
import { Picker } from "./Picker";
import { ProviderMark } from "./ProviderMark";
import { PullReviews } from "./PullReviews";
import { RemoteButton } from "./RemoteButton";
import { SessionRole } from "./Role";
import { SessionTitle } from "./SessionTitle";
import { SetupPanel } from "./SetupPanel";
import { StatusLine } from "./StatusLine";
import { Egg, StatusMark, useStatusParts } from "./StatusMark";
import { SubAgentPane } from "./SubAgentPane";
import { Transcript } from "./Transcript";
import { UsageButton } from "./UsageButton";
import { WorkingWith, WorksForPicker } from "./WorksFor";

const SUPERVISION = {
    ask: "Edits allowed, commands ask",
    auto: "Auto mode decides",
    bypass: "Nothing asks",
    plan: "Plans first, acts once approved",
};

/** Stands in for a transcript that has not been read, without a new array on every render. */
const NO_EVENTS: AgentEvent[] = [];

/** The centre of the window: the selected session's conversation. */
export function SessionPane() {
    const projects = useStore((state) => state.projects);
    const selectedSessionId = useStore((state) => state.selectedSessionId);
    const events = useStore((state) =>
        selectedSessionId === null ? undefined : state.events[selectedSessionId],
    );
    const askToClose = useStore((state) => state.askToClose);
    const askToSnooze = useStore((state) => state.askToSnooze);
    const words = useWords();
    const panelOpen = useStore((state) => state.panelOpen);
    const togglePanel = useStore((state) => state.togglePanel);
    const session = findSession(projects, selectedSessionId);
    const home = session && findSessionHome(projects, session);
    const subView = useStore((state) => state.subView);
    const sendsToBackground = useSendsToBackground(session?.agent ?? "");
    const usageShown = useUsageShown(session?.agent);
    const reviewing = useStore((state) => state.reviewing);

    // A repository's pull requests take the centre in place of a session.
    if (reviewing) {
        return <PullReviews key={reviewing.project} project={reviewing.project} />;
    }
    if (!(session && home)) {
        return <NewTask projects={projects} />;
    }
    // The chats are no repository: what they are listed under stands in for its name.
    const where = placeName(home.project.name, words);
    if (subView?.sessionId === session.id) {
        return (
            <SubAgentPane
                session={session}
                crumbs={`${where} / ${home.task.name}`}
                id={subView.id}
                events={events ?? NO_EVENTS}
            />
        );
    }
    return (
        <article className="session">
            <header className="session-head">
                <div className="session-actions">
                    {/* First, so that the buttons after it stay where they are when it comes. */}
                    <ArtifactsButton events={events ?? NO_EVENTS} />
                    {/* An interactive helper has no conversation to carry on or hand on. */}
                    {!session.interactive && (
                        <ConversationActions
                            session={session}
                            home={home}
                            events={events ?? NO_EVENTS}
                            usageShown={usageShown}
                        />
                    )}
                    <BrowserButton task={home.task.id} running={home.task.browser} />
                    {!panelOpen && (
                        <IconButton
                            label={`Show the ${words.terms.task} panel`}
                            onClick={togglePanel}
                        >
                            <PanelIcon />
                        </IconButton>
                    )}
                    <IconButton
                        label={`Snooze: out of the sidebar's list and the inbox until a time (${writtenHotkey("snooze")})`}
                        onClick={() => askToSnooze(session.id)}
                    >
                        <SnoozeIcon />
                    </IconButton>
                    {/* Last, at the far right: it ends the session, apart from what carries it on. */}
                    <IconButton
                        label={closeLabel(session, words)}
                        danger
                        disabled={sessionKept(session) !== null}
                        onClick={() => askToClose(session.id)}
                    >
                        <EndIcon />
                    </IconButton>
                </div>
                <p className="crumbs">
                    {where} / {home.task.name}
                </p>
                <SessionTitle key={session.id} session={session} />
                <div className="session-meta">
                    <StatusWords session={session} />
                    <SnoozedUntil session={session} />
                    <p className="session-agent">
                        <ProviderMark icon={iconForAgent(session.agent)} />
                        {agentName(session.agent)}
                    </p>
                    {/* What the session is, apart from what can be changed about it. */}
                    <span className="session-meta-rule" aria-hidden="true" />
                    <SessionRole session={session} />
                    <WorksForPicker session={session} />
                    {!session.interactive && <CloneTo session={session} />}
                </div>
                <WorkingWith session={session} />
            </header>
            <SetupPanel project={home.project.name} task={home.task} />
            {session.interactive ? (
                <HelperView
                    key={`helper-${session.id}`}
                    session={session}
                    events={events ?? NO_EVENTS}
                />
            ) : (
                <Conversation
                    session={session}
                    task={home.task}
                    events={events}
                    sendsToBackground={sendsToBackground}
                />
            )}
            <StatusLine
                project={home.project.name}
                task={home.task}
                session={session}
                events={events ?? NO_EVENTS}
            />
        </article>
    );
}

/** What a session has said, and the box to write the next message in. */
function Conversation({
    session,
    task,
    events,
    sendsToBackground,
}: {
    session: Session;
    task: Task;
    events: AgentEvent[] | undefined;
    sendsToBackground: boolean;
}) {
    const words = useWords();
    return (
        <>
            {events === undefined && <p className="aside loading">{words.loadingConversation}</p>}
            {events?.length === 0 && <Facts session={session} task={task} />}
            {events !== undefined && events.length > 0 && (
                <Transcript
                    key={`transcript-${session.id}`}
                    sessionId={session.id}
                    place={scrollKey(session.id)}
                    events={events}
                    working={session.status === "working"}
                    sendsToBackground={sendsToBackground}
                    quotable
                />
            )}
            <Composer key={`composer-${session.id}`} session={session} />
        </>
    );
}

/**
 * The buttons that carry a conversation on or hand it on: Remote Control, the usage it spent,
 * a fork, and the cloud or a task.
 */
function ConversationActions({
    session,
    home,
    events,
    usageShown,
}: {
    session: Session;
    home: { project: Project; task: Task };
    events: AgentEvent[];
    usageShown: ReturnType<typeof useUsageShown>;
}) {
    const words = useWords();
    return (
        <>
            {/* Only Claude Code can be reached from claude.ai. */}
            {session.agent === CLAUDE && (
                <RemoteButton key={`remote-${session.id}`} session={session} events={events} />
            )}
            {usageShown && (
                <UsageButton
                    key={`usage-${session.id}-${session.agent}`}
                    session={session}
                    shown={usageShown}
                    events={events}
                />
            )}
            <IconButton
                label={`${words.forkAll}: a new ${words.session} that starts from all of it, on the same ${words.terms.agent}`}
                onClick={() => void forkSession(session.id, null)}
            >
                <ForkIcon />
            </IconButton>
            <HandOn session={session} project={home.project} task={home.task} />
        </>
    );
}

/** What the close button says: what it asks, or why it is off while a pin keeps the session. */
function closeLabel(session: Session, words: Words): string {
    const kept = sessionKept(session);
    if (kept !== null) {
        return `${words.closeSession}. ${kept}`;
    }
    const archive = words.archiveSession.toLowerCase();
    return `${words.closeSession}: ${archive} it, or ${words.deleteSession.toLowerCase()} it for good`;
}

/** Shows or hides the task's own browser beside the conversation; marked while it runs. */
function BrowserButton({ task, running }: { task: number; running: boolean }) {
    const words = useWords();
    const open = useStore((state) => state.browserOpen.includes(task));
    const toggleBrowser = useStore((state) => state.toggleBrowser);
    const what = `the ${words.terms.task}'s own browser`;
    const label = open ? `Hide ${what}` : `Show ${what}${running ? ", which runs" : ""}`;
    return (
        <span className="browser-button" data-running={running} data-open={open}>
            <IconButton label={label} onClick={() => toggleBrowser(task)}>
                <GlobeIcon />
            </IconButton>
        </span>
    );
}

/**
 * Where what the session arrived at can go on: to a cloud agent, which works on a repository,
 * or from a chat, which has none, into a task of a repository.
 */
function HandOn({ session, project, task }: { session: Session; project: Project; task: Task }) {
    const words = useWords();
    const askToDelegate = useStore((state) => state.askToDelegate);
    if (project.chats) {
        return <CarryOnButton session={session} chat={task} />;
    }
    return (
        <IconButton
            label={`${words.delegate}: what this ${words.session} arrived at, as a brief or as the whole conversation`}
            onClick={() =>
                askToDelegate({ project: project.name, task: task.name, session: session.id })
            }
        >
            <CloudIcon />
        </IconButton>
    );
}

/**
 * A menu of the other agents: choosing one starts a session on it that begins with all that was
 * said here. This session stays as it is, on its own agent.
 */
function CloneTo({ session }: { session: Session }) {
    const words = useWords();
    const others = useAgents().filter((agent) => agent.id !== session.agent);
    if (others.length === 0) {
        return null;
    }
    return (
        <Picker
            label={`${words.cloneTo} another ${words.terms.agent}: a new ${words.session} there that starts from this conversation`}
            value=""
            onChange={(agent) => agent && void forkSession(session.id, null, agent)}
            options={[
                ["", words.cloneTo],
                ...others.map((agent): [string, string] => [agent.id, agent.name]),
            ]}
        />
    );
}

/**
 * The claude.ai artifacts the session worked with (#614), as an icon among the header's buttons
 * with the same native menu as the other pickers lying unseen over it, so it is opened and
 * operated like them. The menu lists them the latest first, by title where the agent said one;
 * choosing one opens it in the browser, as a link in the conversation opens. Nothing for a
 * session that used none (`artifacts.ts`).
 */
function ArtifactsButton({ events }: { events: AgentEvent[] }) {
    const words = useWords();
    const report = useStore((state) => state.report);
    const artifacts = useMemo(() => artifactsOf(events), [events]);
    if (artifacts.length === 0) {
        return null;
    }
    const which =
        artifacts.length === 1
            ? "The claude.ai artifact"
            : `${artifacts.length} claude.ai artifacts`;
    const label = `${which} this ${words.session} worked with: choose one to open it in your browser`;
    return (
        <span className="icon-button artifacts-button" title={label}>
            <svg viewBox="0 0 16 16" aria-hidden="true">
                <ArtifactIcon />
            </svg>
            <select
                aria-label={label}
                value=""
                onChange={(event) => {
                    const url = event.target.value;
                    if (url) {
                        api.openLink(url).catch(report);
                    }
                }}
            >
                <option value="">Open in your browser:</option>
                {artifacts.map((artifact) => (
                    <option key={artifact.url} value={artifact.url}>
                        {artifactName(artifact)}
                    </option>
                ))}
            </select>
        </span>
    );
}

/** What a session that has not said anything yet will work with. */
function Facts({ session, task }: { session: Session; task: Task }) {
    const words = useWords();
    const swarm = useStore((state) => isSwarm(state.settings?.style));
    return (
        <div className="facts-wrap">
            {swarm && (
                <p className="facts-egg">
                    <Egg label={words.status.idle[0] ?? ""} />
                </p>
            )}
            <p>{words.emptySession}</p>
            <dl className="facts">
                <dt>{capitalized(words.terms.worktree)}</dt>
                <dd className="mono">{task.worktree_path}</dd>
                <dt>{capitalized(words.terms.branch)}</dt>
                <dd className="mono">{task.branch}</dd>
                <dt>Supervision</dt>
                <dd>{SUPERVISION[session.supervision]}</dd>
                <dt>{capitalized(words.terms.model)}</dt>
                <dd>{session.model ?? "Claude Code's default"}</dd>
            </dl>
        </div>
    );
}

/**
 * While the session is snoozed, until when, beside its status: pressing it wakes the session
 * now, as the clock beside one that goes on by itself cancels that.
 */
function SnoozedUntil({ session }: { session: Session }) {
    const now = useStore((state) => state.snoozeNow);
    if (!snoozed(session, now) || session.snoozed_until === null) {
        return null;
    }
    // Against the clock, not the time the snoozes were looked at: past midnight, tomorrow's
    // time reads as today's.
    const said = `Snoozed until ${wakeTime(session.snoozed_until, new Date())}`;
    return (
        <button
            type="button"
            className="session-snoozed"
            title={`${said}: out of the sidebar's list and the inbox until then. Press to wake it now.`}
            aria-label={`${said}. Wake it now.`}
            onClick={() => void snoozeSession(session.id, null)}
        >
            <svg className="session-continues-clock" viewBox="0 0 16 16" aria-hidden="true">
                <SnoozeIcon />
            </svg>
            <span>{said}</span>
        </button>
    );
}

/**
 * The session's status in a mark and in words, which always say the same, as two chips: the
 * status, then what it left running in the background with a dot that pulses while it runs.
 * Idle with something running says only what runs, beside the mark that shows it.
 */
function StatusWords({ session }: { session: Session }) {
    const parts = useStatusParts(session.status, session.unread, session.background);
    const mark = (
        <StatusMark
            status={session.status}
            unread={session.unread}
            background={session.background}
            label={statusPartsSaid(parts)}
        />
    );
    return (
        <p className="session-statuses">
            {parts.word !== null && (
                <span className={`session-status status-${session.status}`}>
                    {mark}
                    {parts.word}
                </span>
            )}
            {parts.running !== null && (
                <span className="session-status session-running">
                    {parts.word === null ? (
                        mark
                    ) : (
                        <span className="session-running-dot" aria-hidden="true" />
                    )}
                    {parts.running}
                </span>
            )}
        </p>
    );
}
