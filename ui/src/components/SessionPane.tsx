import {
    type ReactNode,
    type RefObject,
    type SyntheticEvent,
    useEffect,
    useMemo,
    useRef,
} from "react";
import { forkSession, snoozeSession } from "../actions";
import { api } from "../api";
import type { AgentEvent, Project, Session, Task } from "../api/types";
import { isSwarm } from "../appearance";
import { artifactName, artifactsOf } from "../artifacts";
import { placeName } from "../chats";
import { standing } from "../deciding";
import { focusIsFree } from "../focus";
import { writtenHotkey } from "../hotkeys";
import { statusPartsSaid } from "../inBackground";
import { linkTo } from "../links";
import { styleOf } from "../look";
import { modelName, modelsFor } from "../models";
import { type Arrangement, arrangementOf, paneLayout } from "../panes";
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
import { ContextMeter } from "./ContextMeter";
import { type Said, useCopy } from "./Copyable";
import { DeviceButton } from "./DeviceButton";
import { ExportButton } from "./ExportDialog";
import { HelperView } from "./HelperView";
import {
    ArtifactIcon,
    CloudIcon,
    ColumnsIcon,
    DockIcon,
    EndIcon,
    ForkIcon,
    GlobeIcon,
    GridIcon,
    IconButton,
    PanelIcon,
    PopOutIcon,
    RowsIcon,
    SnoozeIcon,
    TakeOutIcon,
} from "./IconButton";
import { NewTask } from "./NewTask";
import { macOnly } from "./OnTheMac";
import { CLAUDE, useAgents, useSendsToBackground, useUsageShown } from "./options";
import { Picker } from "./Picker";
import { ProviderMark } from "./ProviderMark";
import { PullReviews } from "./PullReviews";
import { RemoteButton } from "./RemoteButton";
import { SessionRole } from "./Role";
import { SessionTitle } from "./SessionTitle";
import { SetupPanel } from "./SetupPanel";
import { SideChat } from "./SideChat";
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

/**
 * The centre of the window: a repository's pull requests, the new-task screen, or the sessions
 * on screen (`panes`), one alone or several side by side, laid out as the user arranged them
 * (`paneLayout` in `panes.ts`). Whatever acts on "the open session" follows the focused pane,
 * `selectedSessionId`.
 */
export function SessionPane() {
    const projects = useStore((state) => state.projects);
    const panes = useStore((state) => state.panes);
    const arrangement = useStore((state) => state.arrangement);
    const reviewing = useStore((state) => state.reviewing);

    // A repository's pull requests take the centre in place of a session.
    if (reviewing) {
        return <PullReviews key={reviewing.project} project={reviewing.project} />;
    }
    // A session the tree no longer has is on its way out of the panes (`leaving`).
    const shown = panes.filter((id) => findSession(projects, id) !== undefined);
    if (shown.length === 0) {
        return <NewTask projects={projects} />;
    }
    // How many are drawn, the one count the panes, their menu and their status lines go by.
    const count = shown.length;
    return (
        <div className="panes" data-layout={paneLayout(count, arrangement)}>
            {shown.map((id, place) => (
                <Pane key={id} sessionId={id} count={count} first={place === 0} />
            ))}
        </div>
    );
}

/**
 * The centre of a session's own window: that session alone, in the one pane it has, and
 * nothing in its place while the tree is read or once it went, when the window closes.
 */
export function WindowPane({ sessionId }: { sessionId: number }) {
    return (
        <div className="panes" data-layout="one">
            <Pane sessionId={sessionId} count={1} first={true} />
        </div>
    );
}

/**
 * One session's place in the centre. A press or the keyboard coming anywhere into it focuses
 * it, on the way down, before what was pressed acts: so a button in a pane acts on that pane's
 * session, and the task panel and the shortcuts follow. While split, its border says which
 * pane has the focus, by its colour alone, so that nothing moves.
 */
function Pane({ sessionId, count, first }: { sessionId: number; count: number; first: boolean }) {
    const focused = useStore((state) => state.selectedSessionId === sessionId);
    const focusPane = useStore((state) => state.focusPane);
    const pane = useRef<HTMLDivElement>(null);
    const pressed = useRef(false);
    useKeyboardFollows(pane, focused, pressed);
    const focus = (event: SyntheticEvent) => {
        if (!focused) {
            pressed.current = event.type === "pointerdown";
            focusPane(sessionId);
        }
    };
    return (
        <div
            ref={pane}
            className="pane"
            data-session={sessionId}
            data-focused={count > 1 ? focused : undefined}
            onPointerDownCapture={focus}
            onFocusCapture={focus}
        >
            {/* The side chat stands beside the conversation, in the pane's own row: so it is
                there in split view too, and a small pane lays it over the conversation. */}
            <div className="pane-row">
                <SessionView sessionId={sessionId} count={count} first={first} />
                <SideChat sessionId={sessionId} />
            </div>
        </div>
    );
}

/**
 * Brings the keyboard along as the focus comes to a pane by a shortcut or from the sidebar,
 * while it was in another pane or nowhere: so that what is typed goes where the border says,
 * never into another pane (`keyboardTo`). Not when the pane itself was pressed (`pressed`),
 * which may be the start of a selection, nor from anywhere else that has the keyboard, such as
 * the sidebar, nor when a link opened it (`linkMoved`): a link never gives the keyboard away.
 */
function useKeyboardFollows(
    pane: RefObject<HTMLDivElement | null>,
    focused: boolean,
    pressed: RefObject<boolean>,
) {
    // biome-ignore lint/correctness/useExhaustiveDependencies: only as the focus comes here
    useEffect(() => {
        const here = pane.current;
        const byPress = pressed.current;
        pressed.current = false;
        if (!(focused && here) || byPress || useStore.getState().linkMoved) {
            return;
        }
        const active = document.activeElement;
        const inOther = active?.closest(".pane");
        if (focusIsFree(active, document.body) || (inOther && inOther !== here)) {
            keyboardTo(here, active);
        }
    }, [focused]);
}

/**
 * Gives the keyboard to what pane `here` types into: its message box, else the terminal it
 * shows in the box's place. With neither, as in a sub-agent's view, it leaves the other pane
 * for nowhere: the pane itself is not made to take it, which would also have a press on its
 * text take it, and a request arriving then could no longer (`focusIsFree`).
 */
function keyboardTo(here: HTMLElement, active: Element | null) {
    const target =
        here.querySelector<HTMLElement>(".composer-box textarea") ??
        here.querySelector<HTMLElement>(".xterm-helper-textarea");
    if (target) {
        target.focus();
    } else if (active instanceof HTMLElement) {
        active.blur();
    }
}

/**
 * A session's conversation in its pane, or a sub-agent of it that was opened there. While
 * several are on screen (`count`), its header also offers to take it out of the split, and the
 * first pane's to arrange them, whichever of the two it shows.
 */
function SessionView({
    sessionId,
    count,
    first,
}: {
    sessionId: number;
    count: number;
    first: boolean;
}) {
    const projects = useStore((state) => state.projects);
    const events = useStore((state) => state.events[sessionId]);
    const words = useWords();
    const session = findSession(projects, sessionId);
    const home = session && findSessionHome(projects, session);
    const subView = useStore((state) => state.subView);
    const sendsToBackground = useSendsToBackground(session?.agent ?? "");
    const usageShown = useUsageShown(session?.agent);

    if (!(session && home)) {
        return null;
    }
    // The chats are no repository: what they are listed under stands in for its name.
    const where = placeName(home.project.name, words);
    const split =
        count > 1 ? <SplitActions sessionId={session.id} first={first} count={count} /> : null;
    if (subView?.sessionId === session.id) {
        return (
            <SubAgentPane
                session={session}
                crumbs={`${where} / ${home.task.name}`}
                id={subView.id}
                events={events ?? NO_EVENTS}
                actions={split}
            />
        );
    }
    return (
        <article className="session">
            <header className="session-head">
                <SessionActions
                    session={session}
                    home={home}
                    events={events ?? NO_EVENTS}
                    usageShown={usageShown}
                    split={split}
                />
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
                    {/* What can be changed about it, apart from what it is, and saving it as a
                        file: folded away in a small pane, where the conversation needs the room
                        more. */}
                    <span className="session-meta-changes">
                        <span className="session-meta-rule" aria-hidden="true" />
                        <SessionRole session={session} />
                        <WorksForPicker session={session} />
                        {!session.interactive && (
                            <>
                                <CloneTo session={session} />
                                <ExportButton session={session} />
                            </>
                        )}
                        <CopyLinkButton sessionId={session.id} />
                    </span>
                    {/* Last, at the row's end: what comes before it stays put as it arrives. */}
                    <ContextMeter session={session} events={events} />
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
                paneCount={count}
            />
        </article>
    );
}

/** What Copy link says, by what came of the last press: one at a time, in one room. */
const LINK_FACES: [face: Said | null, label: string][] = [
    [null, "Copy link"],
    ["copied", "Copied"],
    ["refused", "Not copied"],
];

/**
 * The control in a session's header that copies its `swarmed://` link (`linkTo`), drawn as
 * Export beside it. The link is written here, in the press, which alone may write the
 * clipboard; it says Copied for a moment, every label in one room the width of the longest, so
 * that nothing after it moves.
 */
function CopyLinkButton({ sessionId }: { sessionId: number }) {
    const { said, copy } = useCopy(linkTo({ kind: "session", sessionId }));
    return (
        <button
            type="button"
            className="picker picker-plain link-copy"
            title="Copy link: a swarmed:// link that opens this session, from a note or a message"
            onClick={copy}
        >
            {LINK_FACES.map(([face, label]) => (
                <span key={label} className="link-copy-face" data-on={face === said}>
                    {label}
                </span>
            ))}
        </button>
    );
}

/**
 * The buttons in a session's top right corner. While split, what split view offers (`split`)
 * comes first, so that the others stay where they are as it comes and goes.
 */
function SessionActions({
    session,
    home,
    events,
    usageShown,
    split,
}: {
    session: Session;
    home: { project: Project; task: Task };
    events: AgentEvent[];
    usageShown: ReturnType<typeof useUsageShown>;
    split: ReactNode;
}) {
    const askToClose = useStore((state) => state.askToClose);
    const askToSnooze = useStore((state) => state.askToSnooze);
    const panelOpen = useStore((state) => state.panelOpen);
    const togglePanel = useStore((state) => state.togglePanel);
    // In a session's own window there is no task panel or browser pane to show.
    const ownWindow = useStore((state) => state.windowOf !== null);
    const words = useWords();
    return (
        <div className="session-actions">
            {split}
            {/* First of the rest, so that the buttons after it stay where they are when it comes. */}
            <ArtifactsButton events={events} />
            {/* An interactive helper has no conversation to carry on or hand on. */}
            {!session.interactive && (
                <ConversationActions
                    session={session}
                    home={home}
                    events={events}
                    usageShown={usageShown}
                />
            )}
            {!ownWindow && <BrowserButton task={home.task.id} running={home.task.browser} />}
            {/* Its devices are in windows of their own, so a session's own window offers them too. */}
            <DeviceButton task={home.task} chat={home.project.chats} />
            {!(panelOpen || ownWindow) && (
                <IconButton label={`Show the ${words.terms.task} panel`} onClick={togglePanel}>
                    <PanelIcon />
                </IconButton>
            )}
            <WindowButton sessionId={session.id} ownWindow={ownWindow} />
            <IconButton
                label={`Snooze: out of the sidebar's list and the inbox until a time (${writtenHotkey("snooze")})`}
                onClick={() => askToSnooze(session.id)}
                {...macOnly("session_snooze")}
            >
                <SnoozeIcon />
            </IconButton>
            {/* Last, at the far right: it ends the session, apart from what carries it on. */}
            <IconButton
                label={closeLabel(session, words)}
                danger
                disabled={sessionKept(session) !== null}
                onClick={() => askToClose(session.id)}
                {...macOnly("session_close")}
            >
                <EndIcon />
            </IconButton>
        </div>
    );
}

/**
 * Pops the session out into a window of its own, or in its own window, docks it back into the
 * main window's focused pane: its draft goes with it either way.
 */
function WindowButton({ sessionId, ownWindow }: { sessionId: number; ownWindow: boolean }) {
    const words = useWords();
    const popOut = useStore((state) => state.popOut);
    const dockBack = useStore((state) => state.dockBack);
    if (ownWindow) {
        return (
            <IconButton
                label={`Dock back: the ${words.session} goes back into the main window, in its focused pane`}
                onClick={() => void dockBack(api)}
                {...macOnly("session_window_dock")}
            >
                <DockIcon />
            </IconButton>
        );
    }
    return (
        <IconButton
            label={`Open in a window of its own: the ${words.session} leaves this window for its own (⌘-click in the sidebar)`}
            onClick={() => void popOut(api, sessionId)}
            {...macOnly("session_window_open")}
        >
            <PopOutIcon />
        </IconButton>
    );
}

/** The ways several sessions on screen can be arranged, as the menu offers them. */
const ARRANGEMENTS: [Arrangement, string][] = [
    ["columns", "Side by side"],
    ["rows", "Stacked"],
    ["grid", "Grid"],
];

/**
 * What a pane's header offers while several sessions are on screen: in the first pane, the menu
 * of arrangements; in every pane, taking its session out of the split, which does not close it.
 */
function SplitActions(props: { sessionId: number; first: boolean; count: number }) {
    const { sessionId, first, count } = props;
    const words = useWords();
    const takeOutOfSplit = useStore((state) => state.takeOutOfSplit);
    return (
        <>
            {first && <ArrangeMenu count={count} />}
            <IconButton
                label={`Take out of the split: the ${words.session} stays open, in the sidebar`}
                onClick={() => takeOutOfSplit(sessionId)}
            >
                <TakeOutIcon />
            </IconButton>
        </>
    );
}

/**
 * The arrangement of the `count` sessions on screen, as an icon of it with a native menu lying
 * unseen over it, as the artifacts' button has: side by side, stacked, or, from three on, a
 * grid, which with two would look the same as side by side.
 */
function ArrangeMenu({ count }: { count: number }) {
    const words = useWords();
    const arrangement = useStore((state) => state.arrangement);
    const arrange = useStore((state) => state.arrange);
    const layout = paneLayout(count, arrangement);
    const shown = layout === "one" ? "columns" : layout;
    const offered = ARRANGEMENTS.filter(([value]) => value !== "grid" || count >= 3);
    const label = `Arrange the ${words.sessions} on screen: side by side, stacked, or in a grid (${writtenHotkey("arrange-panes")})`;
    return (
        <span className="icon-button pane-arrange" title={label}>
            <svg viewBox="0 0 16 16" aria-hidden="true">
                {shown === "rows" && <RowsIcon />}
                {shown === "grid" && <GridIcon />}
                {shown === "columns" && <ColumnsIcon />}
            </svg>
            <select
                aria-label={label}
                value={shown}
                onChange={(event) => arrange(arrangementOf(event.target.value))}
            >
                {offered.map(([value, name]) => (
                    <option key={value} value={value}>
                        {name}
                    </option>
                ))}
            </select>
        </span>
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
                {...macOnly("session_fork")}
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
 * or from a chat, which has none, into a task of a repository. A group's session has neither
 * for now: the cloud takes one repository.
 */
function HandOn({ session, project, task }: { session: Session; project: Project; task: Task }) {
    const words = useWords();
    const askToDelegate = useStore((state) => state.askToDelegate);
    if (project.chats) {
        return <CarryOnButton session={session} chat={task} />;
    }
    if (project.group) {
        return null;
    }
    return (
        <IconButton
            label={`${words.delegate}: what this ${words.session} arrived at, as a brief or as the whole conversation`}
            onClick={() =>
                askToDelegate({ project: project.name, task: task.name, session: session.id })
            }
            {...macOnly("cloud_delegate_conversation")}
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
            {...macOnly("session_fork")}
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

/**
 * What a session that has not said anything yet will work with: its model by the name its agent
 * gives it on the session's account, or as it is where that has none.
 */
export function Facts({ session, task }: { session: Session; task: Task }) {
    const words = useWords();
    const swarm = useStore((state) => isSwarm(styleOf(state)));
    const agent = useAgents().find((one) => one.id === session.agent);
    const models = modelsFor(agent, session.account);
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
                <dd>
                    {session.model ? modelName(models, session.model) : "Claude Code's default"}
                </dd>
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
            {...macOnly("session_snooze")}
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
    const parts = useStatusParts(standing(session), session.unread, session.background);
    const mark = (
        <StatusMark
            status={standing(session)}
            unread={session.unread}
            background={session.background}
            label={statusPartsSaid(parts)}
        />
    );
    return (
        <p className="session-statuses">
            {parts.word !== null && (
                <span className={`session-status status-${standing(session)}`}>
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
