import type { Draft } from "../sending";
import type {
    Account,
    AccountChoice,
    Action,
    ActionRun,
    AgentInfo,
    AgentSetup,
    ApiKeyInfo,
    AppCsp,
    AppShown,
    BackgroundOutput,
    BackgroundTask,
    BranchChoices,
    BrowserEvent,
    BrowserGo,
    BrowserSetup,
    BrowserSite,
    BrowserState,
    BuiltinMcpView,
    Changes,
    Check,
    Cleaned,
    Cleanup,
    CleanupKind,
    CleanupRun,
    CloudProvider,
    CloudTask,
    ConsoleLine,
    Costs,
    CustomLayout,
    Descendant,
    DeviceChoices,
    DeviceEvent,
    DeviceKey,
    DevicePlatform,
    DeviceState,
    DeviceTouch,
    DeviceWheel,
    DictationEvent,
    Environment,
    EnvironmentChoice,
    ExportFormat,
    ExportParts,
    FileChange,
    FileDiff,
    FileListing,
    FileVersion,
    Found,
    GitHubItem,
    GitHubItems,
    Guide,
    HookOutput,
    HookRun,
    Issue,
    IssueDetail,
    IssueFilter,
    IssueList,
    IssueRef,
    IssueSource,
    JiraSite,
    KeyInput,
    LineAuthors,
    LinkOpened,
    MarkColour,
    McpServerInput,
    McpServerView,
    Memories,
    MergeMethod,
    MergeReport,
    MergeRules,
    MergeWhen,
    ModelList,
    MouseInput,
    NewSchedule,
    NewWatch,
    Older,
    OutsideSessions,
    PageFound,
    PairedDevice,
    PairingStart,
    PhonePairingEvent,
    PhonePairingStart,
    PhoneStatus,
    PickedElement,
    Project,
    Published,
    Pull,
    PullDraft,
    PullFixes,
    PullUnderReview,
    QueuedMessage,
    Reachable,
    RemoteStatus,
    ReviewerList,
    ReviewList,
    ReviewListKind,
    ReviewSent,
    ReviewToSend,
    ReviewWork,
    RewindCheck,
    RewindDone,
    RoleInfo,
    Schedule,
    SearchHit,
    Session,
    SessionEvent,
    SessionHistory,
    SessionSettings,
    SessionSetup,
    Settings,
    SetupLog,
    SiblingLink,
    SideAnswer,
    SideTurn,
    SignInStart,
    SiteChoice,
    Skill,
    SlashCommand,
    Snapshot,
    Stylesheet,
    Task,
    TaskFile,
    TaskNaming,
    TaskStart,
    TaskStarted,
    Template,
    TerminalConfig,
    TerminalOpened,
    TerminalOutput,
    Tracker,
    TrackerSignIn,
    Turn,
    TurnChanges,
    TurnStats,
    Unpublished,
    UpdateState,
    Usage,
    UsageAsk,
    UsageOfAccount,
    VersionSide,
    ViewAnswer,
    Viewport,
    Watch,
    WindowClosed,
    WindowFound,
} from "./types";

/** Stops a subscription. */
export type Unsubscribe = () => void;

/**
 * What a window says when it is asked for something only the Mac does itself: never "open
 * Swarmed there", since `swarmed serve` serves with no window to open.
 */
export const ON_THE_MAC = "This is done only on the Mac itself.";

/**
 * Why the Mac cannot be reached: this device itself has no network, or the Mac says nothing. The
 * phone app knows three more (`Transport.cause`): it reaches none of the relays that lead to the
 * Mac, so that nothing is known of the Mac itself, they no longer take an app as old as this one,
 * or it has stopped trying, for a while after a mistake of its own or for good.
 */
export type LinkCause = "offline" | "no-relay" | "app-too-old" | "stopped" | "silent";

/** What a link that is down is: down for a cause, or only being made, with none known so far. */
export type LinkDown = LinkCause | "connecting";

/**
 * How the link to the Mac stands: up, or down since the Mac last gave a sign of life, `since` in
 * milliseconds since 1970, and whether it is being tried right now or waits for its next try.
 */
export type LinkStanding =
    { up: true } | { up: false; kind: LinkDown; since: number; trying: boolean };

/** A link that is up, as the app's own windows always have. */
export const LINK_UP: LinkStanding = { up: true };

/** A call that failed for want of the link, not by the Mac's word. As text it is what is said. */
export class LinkError extends Error {
    constructor(said = "The Mac did not answer.") {
        super(said);
    }

    override toString(): string {
        return this.message;
    }
}

/**
 * What would change something was not sent, as the link is lost, or was since it was asked for, or
 * as what it waited for got no answer.
 */
export class NotSent extends LinkError {
    constructor(said = "Not sent: the Mac cannot be reached right now.") {
        super(said);
    }
}

/**
 * What changes something was sent, and no answer came: it may be done, or not. Where the Mac may
 * still say which, `ask` asks it again, for as long as the call itself did: it answers and rejects
 * as the call would have, or with another of these. It never makes the call again.
 */
export class AnswerLost extends LinkError {
    constructor(readonly ask?: (() => Promise<unknown>) | undefined) {
        super("The Mac did not say whether it got this.");
    }
}

/**
 * What changes something was got by the Mac, which no longer knows what it answered: it may have
 * done it, or refused it. No `LinkError`, as the Mac did say this. Whoever made the call has what is
 * there looked at, and takes it neither for done nor for undone.
 */
export class AnswerGone extends Error {
    constructor() {
        super("The Mac got this, but no longer knows what came of it.");
    }

    override toString(): string {
        return this.message;
    }
}

/** The name a press went out by, with which another page can ask what came of it. */
export interface NamedPress {
    command: string;
    /** No other press has it. */
    key: string;
    /** The run of the Mac's Swarmed it was meant for. */
    run: string;
}

/**
 * A window in a browser that reaches the Mac over the network (`http.ts`), paired with it by a
 * one-time code. Only such a window has one: the app's own windows reach it directly.
 */
export interface RemoteLink {
    /** Whether this browser holds a device token the Mac took the last time it was asked. */
    paired(): boolean;
    /**
     * Redeems a one-time code shown on the Mac, under the name the user gives this device.
     * Rejects with the Mac's reason, such as a code that expired or was used.
     */
    pair(code: string, name: string): Promise<void>;
    /**
     * Reads what the Mac serves with this browser's token, before the window is drawn, so that
     * `offers` answers from the start. Rejects with why the Mac could not be reached; a token
     * the Mac refuses loses pairing instead (`onPaired`).
     */
    connect(): Promise<void>;
    /** Whether the Mac serves command `command` over the network; none before `connect`. */
    offers(command: string): boolean;
    /**
     * The most bytes a call may hold, its arguments and all: one larger is refused before it is
     * sent. `null` where the Mac does not say, as an older one, and before `connect`.
     */
    maxBody(): number | null;
    /**
     * Calls `listener` whenever pairing is won or lost: lost when the Mac refuses the token, as
     * once the device was revoked.
     */
    onPaired(listener: (paired: boolean) => void): Unsubscribe;
    /**
     * Calls `listener` whenever the commands the Mac serves are no longer those `offers` said
     * before, as once terminals and the task's browser were turned on or off there
     * (`remote_shell`): read again with each link to its events made.
     */
    onOffersChanged(listener: () => void): Unsubscribe;
    /**
     * Calls `listener` once when the Mac serves another UI than the one this page was loaded
     * with, or no longer says which: looked at with each link to its events made. At once where
     * that was found already. The page can then only be loaded again (`newerUi.ts`).
     */
    onUiChanged(listener: () => void): Unsubscribe;
    /**
     * Resolves once every call has been answered, those that wait for one before them too, none
     * has followed for a moment, and the Mac has just answered. A page loaded again before that
     * would cut a call off, or be gone altogether where the Mac cannot be reached: it is then
     * waited for, and with pairing lost this may never resolve.
     */
    settled(): Promise<void>;
    /** How the link stands now. While it is down, what would change something is refused. */
    standing(): LinkStanding;
    /** Calls `listener` whenever `standing` says something else than before. */
    onStanding(listener: () => void): Unsubscribe;
    /** Tries the link at once, however long it would wait for its next try; nothing while it is up. */
    retry(): void;
    /**
     * Calls `told` once the answer to `call` was lost and the Mac is being asked what came of it,
     * which `call` then waits for: at once where it is already, and never for one that is not asked
     * after. `call` is the very promise a method of `Api` returned, not one made of it.
     */
    whenSought(call: Promise<unknown>, told: () => void): void;
    /**
     * Calls `told` with the name `call` goes out by, right before it does: at once where it has, and
     * never for one that goes out without a name, or not at all. `call` as for `whenSought`.
     */
    whenNamed(call: Promise<unknown>, told: (press: NamedPress) => void): void;
    /**
     * Asks what came of `press`, which a page before this one made, as soon as there is a link. It
     * settles as that call would have there, and rejects with an `AnswerLost` where the Mac cannot
     * say it. Not for one of a day ago: the Mac forgets a press then, and says that it was not done.
     */
    askAfter(press: NamedPress): Promise<unknown>;
    /**
     * The phone app this page is shown in, which reaches the host for it (`bridge.ts`); absent in a
     * browser. Such a page is paired by itself: the app holds the pairing, and nothing here asks for
     * one.
     */
    app?: PhoneApp;
}

/**
 * What the phone app can bring to a page beyond the link to the host, by the name it says it with.
 * One more that a user would miss has its words for `newer` too (`bridge.ts`).
 */
export type AppOffer = "views" | "photos" | "look" | "own-screen" | "drafts" | "notices" | "share";

/** The colours a user can tell a host by in the phone app, by the words the app keeps them by. */
export type HostColour = "blue" | "green" | "violet" | "berry" | "grey";

/** The host a page in the phone app is of, by the name and the colour the user gave it there. */
export interface AppHost {
    name: string;
    colour: HostColour;
}

/** The user's look, as a page of the same host handed it to the app to keep (`look.ts`). */
export interface AppLook {
    /** The look itself, written by a page and read by one alone. */
    text: string;
    /** The colour behind the page, as `#rrggbb`; `null` where that is no plain colour. */
    background: string | null;
}

/** The hours that the phone writes its times in, as the user set it there. */
export type AppClock = 12 | 24;

/** A text not sent yet, as a page handed it to the app to keep (`keptDrafts.ts`). */
export interface AppDraft {
    /** Where it stood, and its text: both written by a page and read by one alone. */
    place: string;
    text: string;
}

/** The phone app around a page, past what it carries to and from the host. */
export interface PhoneApp {
    /** Whether the app has said its first word, which it does a moment after the page began. */
    said(): boolean;
    /** Whether this version of the app brings `offer`; none before the app's first word. */
    offers(offer: AppOffer): boolean;
    /**
     * The host this page is of, the same object each time; `null` before the app's first word, and
     * where that named none.
     */
    host(): AppHost | null;
    /**
     * The hours that the phone writes its times in, as they were set when the page began: a change
     * since holds from the page's next load on. `null` before the app's first word, and where that
     * did not say it: then the times are the language's (`clock.ts`).
     */
    clock(): AppClock | null;
    /** The look the app has kept of this host; `null` before its first word, and where it has none. */
    look(): AppLook | null;
    /** Has the app keep `look` for the next page, if it can keep one and has another. */
    keepLook(look: AppLook): void;
    /** What the app had kept of unsent text as it said its first word; none before that. */
    drafts(): readonly AppDraft[];
    /**
     * Tells the app that this page took those over and hands over each change from now on. Once,
     * before any `keepDraft`. Nothing where the app does not offer `drafts`, as `keepDraft`.
     */
    takeDrafts(): void;
    /** Has the app keep `text` as all there is at `place`, or nothing there for `null`. */
    keepDraft(place: string, text: string | null): void;
    /** Calls `listener` right before each press goes to the app, which holds it for what is said there. */
    onPress(listener: () => void): Unsubscribe;
    /**
     * Calls `listener` once the app has said its first word, by which `offers`, `host` and `look` answer.
     * Never where it has already: look at them after this.
     */
    onSaid(listener: () => void): Unsubscribe;
    /**
     * Tells the app how many layers lie open. With none, a Back of the system's is the app's own;
     * else it is handed to `onBack`. Before the app's first word the last number is kept for it. The
     * first time says that the screens are drawn, on which the app has them seen.
     */
    layers(open: number): void;
    /** Calls `listener` for each Back the app hands over, which closes the layer on top. */
    onBack(listener: () => void): Unsubscribe;
    /**
     * Has the app show its own screen over the page, from where a Back leads here again. Nothing
     * where the app does not offer `own-screen`.
     */
    showOwnScreen(): void;
    /**
     * Tells the app that the page is about to open a field for photos, and calls `open`, which opens
     * it, with the word the field is to carry: `null` where the app gave none within a second. In
     * place of one that still waits. At once, and without a word, where the app does not offer
     * `views`, as only one that shows them has to tell the page's field from another.
     */
    announceChoice(open: (word: string | null) => void): void;
    /**
     * Calls `listener` with the id of each view or app, as the host gave it one, whose document did
     * not come into its frame.
     */
    onViewFailed(listener: (view: string) => void): Unsubscribe;
    /**
     * Tells the app that these sessions wait for the user and no other does, by which it takes away
     * its notices of all others. Nothing where the app does not offer `notices`.
     */
    waiting(sessions: readonly number[]): void;
    /**
     * Calls `listener` with each session whose notice the user pressed, and so wants to see. The last
     * one pressed while nobody listened is kept, and is the first that the next listener hears of.
     */
    onOpen(listener: (session: number) => void): Unsubscribe;
    /** What other apps shared with this one. */
    shares: AppShares;
}

/**
 * Something that another app shared with the phone app, which may have done so without the user. It
 * waits until the user chose where it goes, or dropped it.
 */
export interface AppShare {
    id: number;
    hasText: boolean;
    /** How many images are in it. */
    images: number;
    /** Whether a page was given it before, so that it may be in a message already. */
    again: boolean;
}

/** What is in an `AppShare`. */
export interface SharedContent {
    text: string | null;
    /** What each image is asked for by (`AppShares.image`), once. */
    images: string[];
}

/** What other apps shared with the phone app, one at a time. None ever comes where it does not offer `share`. */
export interface AppShares {
    /**
     * Calls `listener` with what waits for a place, and with `null` once it does no more without the
     * page's doing. What waits already is the first it hears of.
     */
    onShare(listener: (share: AppShare | null) => void): Unsubscribe;
    /** What is in share `id`, for which the user chose a place; `null` once it is gone, or put off. */
    take(id: number): Promise<SharedContent | null>;
    /**
     * The image that is asked for by `address`, as the app drew it anew; `null` for one that it cannot
     * read. Fails where the app gives none, such as after it shows another host.
     */
    image(address: string): Promise<Blob | null>;
    /** All of it is where the user wanted it, and the app has been told what was typed there. */
    placed(id: number): void;
    /** The user does not want it. */
    dropped(id: number): void;
    /** The user turned away from it, or it could not be put anywhere. */
    later(id: number): void;
}

/** Everything the UI asks of the app. The Tauri shell implements it; so does the mock. */
export interface Api {
    /**
     * The link to the Mac of a window in a browser elsewhere (`http.ts`); absent in the app's
     * own windows. What it does not serve shows as on the Mac.
     */
    remote?: RemoteLink;
    /** How remote access stands: where it listens, and why it reaches nothing when it does not. */
    remoteStatus(): Promise<RemoteStatus>;
    /** A one-time code to pair a device with, valid for a few minutes, with its QR code. */
    pairingStart(): Promise<PairingStart>;
    /** The devices paired with this Mac, oldest first, as the core orders them by id. */
    pairingDevices(): Promise<PairedDevice[]>;
    /** Revokes a paired device at once, whatever its kind; returns the devices left. */
    pairingRevoke(id: number): Promise<PairedDevice[]>;
    /** How the phone app's way in stands, and whether anything may show it. */
    phoneStatus(): Promise<PhoneStatus>;
    /**
     * Starts a pairing of the phone app, ending one already open. How it goes comes as
     * `onPhonePairing`'s events, which can be heard before this answers.
     */
    phonePairingStart(): Promise<PhonePairingStart>;
    /**
     * The user's answer to whether pairing `id`'s number is on their phone: `null` once it
     * counted, else why the yes paired nobody, in words.
     */
    phonePairingAnswer(id: number, yes: boolean): Promise<string | null>;
    /** Ends pairing `id` and voids its code; `null` for whichever this window has open. */
    phonePairingEnd(id: number | null): Promise<void>;
    /** Calls `listener` with how the pairing this window started goes. */
    onPhonePairing(listener: (event: PhonePairingEvent) => void): Promise<Unsubscribe>;
    overview(): Promise<Project[]>;
    /** The agents a session can run on, Claude Code first. */
    agents(): Promise<AgentInfo[]>;
    /** Every MCP server Swarmed knows of: those set up here, then Claude Code's own. */
    mcpServers(): Promise<McpServerView[]>;
    /** Adds a server set up here, or replaces the one of that name. Returns the new list. */
    mcpSave(server: McpServerInput): Promise<McpServerView[]>;
    /** Removes a server set up here, with its secrets. Returns the new list. */
    mcpRemove(name: string): Promise<McpServerView[]>;
    /**
     * The servers Swarmed installs and runs itself, each read again: its version, the quick
     * doctor of its own folder, and what of an older setup is still about.
     */
    builtinMcpServers(): Promise<BuiltinMcpView[]>;
    /** Runs a built-in's doctor again: the quick one, or the `full` one with the network. */
    builtinMcpCheck(name: string, full: boolean): Promise<BuiltinMcpView>;
    /**
     * Installs a built-in, or brings it up to date, with its `install_command`. What it prints
     * comes as a hook's output does, under no repository and `builtin:<name>`.
     */
    builtinMcpInstall(name: string): Promise<BuiltinMcpView>;
    /**
     * Turns a built-in on: from a `copy` of the user's existing setup, or else a fresh one, or
     * the one its folder holds already. A copy that fails leaves everything as it was.
     */
    builtinMcpTurnOn(name: string, copy: boolean): Promise<BuiltinMcpView>;
    /** Turns a built-in off. Its folder stays, ready to turn on again. */
    builtinMcpTurnOff(name: string): Promise<BuiltinMcpView>;
    /**
     * Runs the command that takes one registration outside Swarmed out, as read again by the
     * core, never as sent from here. Its output comes as `builtinMcpInstall`'s does.
     */
    builtinMcpRemoveRegistration(name: string, key: string): Promise<BuiltinMcpView>;
    /** Stops the agents of the idle sessions still on the old server: the next message starts them. */
    builtinMcpRestartSessions(name: string): Promise<BuiltinMcpView>;
    /** Opens a built-in's own page in the browser, starting it if it does not run. */
    builtinMcpOpen(name: string): Promise<void>;
    /** Moves the user's old setup's folders to the Trash, once the built-in is on and well. */
    builtinMcpTrashOld(name: string): Promise<BuiltinMcpView>;
    /** What Swarmed takes up and uses. Measuring the worktrees can take a few seconds. */
    /** The actions offered in `project`: those for every repository, then its own. */
    actions(project: string | null): Promise<Action[]>;
    /** Keeps an action, in `project`'s own or for every repository; returns what is offered. */
    actionSave(project: string | null, action: Action): Promise<Action[]>;
    /** Moves an action `by` places among those kept with it, earlier if negative; returns what is then offered. */
    actionMove(project: string | null, name: string, by: number): Promise<Action[]>;
    /** Drops an action; returns what is then offered. */
    actionRemove(project: string | null, name: string): Promise<Action[]>;
    /**
     * Starts the background action `name` for session `sessionId`, out of sight in its
     * worktree. Waits a few seconds for a quick end, then says how the run stands.
     */
    actionRun(sessionId: number, name: string): Promise<ActionRun>;
    /** Stops a background action's run. */
    actionRunStop(run: number): Promise<void>;
    /**
     * What a background action's run printed: from `from` on, or its latest part; `null` when
     * this Swarmed does not hold it, as for a run another one started.
     */
    actionRunOutput(run: number, from: number | null): Promise<BackgroundOutput | null>;
    /** The prompts the user keeps to send again, in the order the user keeps them in. */
    templates(): Promise<Template[]>;
    /**
     * Keeps a prompt, in place of the one of that name and where it stands, with its label (empty
     * for none); a new one goes last. Returns them all.
     */
    templateSave(name: string, text: string, label: string): Promise<Template[]>;
    /** Moves a kept prompt `by` places among the others, earlier if negative; returns them all. */
    templateMove(name: string, by: number): Promise<Template[]>;
    /** Drops a kept prompt; returns the rest. */
    templateRemove(name: string): Promise<Template[]>;
    /** The schedules, each with when it runs next and how its last run went. */
    schedules(): Promise<Schedule[]>;
    /**
     * Keeps a new schedule; returns them all. Refused for an empty prompt, a one-off at a time
     * already past, a new task each run for one that repeats, a session that is closed or not
     * there, every N hours outside 1 to 168, and weekdays with none chosen.
     */
    scheduleAdd(schedule: NewSchedule): Promise<Schedule[]>;
    /** Changes a schedule, refused as `scheduleAdd` is and for one that is gone; returns them all. */
    scheduleEdit(id: number, schedule: NewSchedule): Promise<Schedule[]>;
    /**
     * Pauses a schedule, or with `false` lets a paused one run again from now; returns them all.
     * A one-off resumed after its time goes then, late, up to a day late, and is missed past
     * that. A one-off that went has nothing to pause, and a running schedule nothing to resume.
     * Resuming is refused while what it points at is gone or closed.
     */
    schedulePause(id: number, paused: boolean): Promise<Schedule[]>;
    /** Removes a schedule for good; returns the rest. */
    scheduleRemove(id: number): Promise<Schedule[]>;
    /**
     * Runs a schedule now: it goes within seconds while the Swarmed that keeps house runs, or
     * once one does, whatever its previous run is doing and paused or not. A one-off is done
     * with once it went. A repeating one keeps its next time, unless a run was due when it was
     * asked: it is that run, and the schedule moves on. A place closed or gone pauses it
     * instead. Refused for one that is gone.
     */
    scheduleRunNow(id: number): Promise<void>;
    /** The watches, each with its last look and what it started, the latest first. */
    watches(): Promise<Watch[]>;
    /**
     * Keeps a new watch, whose first look takes stock; returns them all. Refused for an empty
     * prompt, a place to fill in its kind lacks, a limit outside 1 to 20 runs an hour, a
     * repository that is not there or the chats, and a place outside its repository or closed.
     */
    watchAdd(watch: NewWatch): Promise<Watch[]>;
    /**
     * Changes a watch, refused as `watchAdd` is and for one that is gone; returns them all. One
     * that looks for something else now takes stock again.
     */
    watchEdit(id: number, watch: NewWatch): Promise<Watch[]>;
    /**
     * Pauses a watch, or with `false` lets a paused one look again; returns them all. Resuming
     * takes stock first: what appeared while it was paused starts nothing. Refused while what
     * it points at is gone or closed.
     */
    watchPause(id: number, paused: boolean): Promise<Watch[]>;
    /** Removes a watch for good; returns the rest. */
    watchRemove(id: number): Promise<Watch[]>;
    usage(): Promise<Usage>;
    /** What removed tasks left behind, and the snapshots, as can be cleaned up. */
    cleanup(): Promise<Cleanup>;
    /**
     * Deletes the things of one kind named by their keys, after listing them again: only
     * what is still listed goes. Returns what was deleted, and what was not with why.
     * `atRisk` names those of the keys that were shown as losing work: one that loses work
     * now and was not shown so is kept, since the list the user read may be old. How it goes
     * is published as `cleanup` events; refused while another clean-up runs.
     */
    cleanupClean(kind: CleanupKind, keys: string[], atRisk: string[]): Promise<Cleaned>;
    /** The clean-up under way, or the last one: `null` before the first. */
    cleanupRun(): Promise<CleanupRun | null>;
    /** What the agents report their work has cost: by day and by task. */
    costs(): Promise<Costs>;
    /** The project's snapshots: what new tasks of each environment start from. */
    snapshots(project: string): Promise<Snapshot[]>;
    /** Keeps what the task's setup produced as the snapshot of its environment. */
    snapshotSave(project: string, task: string): Promise<Snapshot>;
    /** Forgets the snapshot of an environment; `null` is the one of tasks without any. */
    snapshotRemove(project: string, environment: string | null): Promise<void>;
    /** The sessions' turns added up by day, task, agent and model, the oldest day first. */
    analytics(): Promise<TurnStats[]>;
    /**
     * The effort an agent last ran a model with when the effort was left to it; `null` for
     * `model` is the agent's default model. `null` if no such session has run yet.
     */
    effortDefault(agent: string, model: string | null): Promise<string | null>;
    /** The agents that can be set up from the settings, and how far along each is. */
    agentSetups(): Promise<AgentSetup[]>;
    /** Installs a known agent and configures it. Its installer's output comes as hook output. */
    agentInstall(id: string): Promise<AgentSetup>;
    /** Makes an installed agent usable, offering `models` if given, else keeping its own. */
    agentConfigure(id: string, models: string[] | null): Promise<AgentSetup>;
    /** Asks an agent that knows its own models which ones it offers, and offers those. */
    agentModelsRefresh(id: string): Promise<AgentSetup>;
    /**
     * Asks Claude Code again which models `account` offers (`null`: the main account), and keeps
     * them: no message is sent, so no model is called. Refused, it keeps the list it had.
     */
    claudeModelsRefresh(account: string | null): Promise<ModelList>;
    /** Makes `model` what a session on the agent that picks none runs on, listing it first. */
    agentDefaultModel(id: string, model: string): Promise<AgentSetup>;
    /** Every model OpenRouter offers right now, named as agents take them. */
    openrouterModels(): Promise<string[]>;
    /** Lets the user choose files to point an agent at; empty if they cancelled. */
    pickFiles(): Promise<string[]>;
    /** Calls `listener` with the paths of files dropped on the window, from now on. */
    onFilesDropped(listener: (files: string[]) => void): Promise<Unsubscribe>;
    /** Lets the user choose a folder; `null` if they cancelled. */
    pickFolder(): Promise<string | null>;
    /**
     * Lets the user choose where to save a file of `format`, offering `name` as its name; the
     * path chosen, or `null` if they cancelled.
     */
    pickSavePath(name: string, format: ExportFormat): Promise<string | null>;
    /** Registers the git repository containing `path`. */
    projectAdd(path: string): Promise<Project>;
    /**
     * Adds a group called `name`: two or more of the repositories already added, by name, in
     * the order given. A task made in it is a folder with a task of each member on one branch.
     * Removing it is `projectRemove`, which leaves its repositories as they are.
     */
    groupAdd(name: string, members: string[]): Promise<Project>;
    /**
     * Takes a repository out of Swarmed: its tasks' worktrees, its sessions and the notes on it
     * are deleted, the repository itself is not touched. Without `force` it refuses if a task
     * holds unsaved work. Resolves to what its tasks' removals passed over, as `taskRemove`.
     */
    projectRemove(name: string, force: boolean): Promise<string[]>;
    /** Moves a project `by` places among the others in the sidebar, earlier for a negative number. */
    projectMove(project: string, by: number): Promise<void>;
    /** Moves a task `by` places among its project's other open tasks. */
    taskMove(project: string, task: string, by: number): Promise<void>;
    /** Moves a session `by` places among its task's others, or among those its starter started. */
    sessionMove(id: number, by: number): Promise<void>;
    /** Moves a cloud task `by` places among the others of its project. */
    cloudTaskMove(id: number, by: number): Promise<void>;
    /**
     * Pins a project above the others that are not pinned, put last among the pinned ones, or
     * with `pinned` false unpins it, put first among the others.
     */
    projectPin(project: string, pinned: boolean): Promise<void>;
    /**
     * Mutes a repository's notices, or with `muted` false lets them notify again. Its sessions
     * still count on the Dock and in the inbox.
     */
    projectMute(project: string, muted: boolean): Promise<void>;
    /** Pins a task above its project's other open tasks that are not pinned, or unpins it. */
    taskPin(project: string, task: string, pinned: boolean): Promise<void>;
    /** Pins a session above its siblings that are not pinned, or unpins it. */
    sessionPin(id: number, pinned: boolean): Promise<void>;
    /** Highlights a task in `colour` where it is, or with `null` takes its highlight off. */
    taskHighlight(project: string, task: string, colour: MarkColour | null): Promise<void>;
    /** Highlights a session in `colour` where it is, or with `null` takes its highlight off. */
    sessionHighlight(id: number, colour: MarkColour | null): Promise<void>;
    /**
     * Snoozes a session until `until`, in seconds since 1970, or with `null` wakes it. Refused
     * for a closed session, and for a time not in the future. Its agent is not stopped.
     */
    sessionSnooze(id: number, until: number | null): Promise<void>;
    /**
     * Removes a task's worktree and takes the task out of the tree. Its branch is kept. Without
     * `force` it refuses if the worktree holds unsaved work; nothing else stops it. Resolves to
     * what it passed over to get there, a teardown that failed say, for the user to read.
     */
    taskRemove(project: string, name: string, force: boolean): Promise<string[]>;
    /**
     * Puts a task away: stops its agents and its stack, closes its sessions if the settings say
     * so, and lists it with the done ones. Nothing is deleted. With `closeWorkers`, the open
     * sessions of other tasks that work for its sessions are closed too; their tasks stay.
     * Resolves to what went wrong on the way, a `stop` that failed say, for the user to read.
     */
    taskDone(project: string, name: string, closeWorkers: boolean): Promise<string[]>;
    /**
     * The open sessions of other tasks that work for a task's sessions, however far down: those
     * putting it away closes when asked to.
     */
    taskDescendantsElsewhere(project: string, name: string): Promise<Descendant[]>;
    /** Brings a task that was put away back to the others. Nothing is started. */
    taskUndone(project: string, name: string): Promise<void>;
    /** What a new task in the project can start from. */
    branchChoices(project: string): Promise<BranchChoices>;
    /**
     * A name for a task that starts with `prompt`, and a title for its first session, from
     * `agent`, which the task is to run on (`null` is Claude Code), on the model chosen for its
     * naming. `null` if naming is off or no answer came in time: the task is then named after
     * the prompt's first words. It is asked on the account the task is to run on.
     */
    taskNameFor(
        project: string,
        prompt: string,
        agent: string | null,
        account: AccountChoice,
    ): Promise<TaskNaming | null>;
    /**
     * Creates a task: a worktree on a new branch, or on `branch` if one is given, then the
     * project's `setup` hook. Resolves once it is set up, which can take a while.
     */
    taskNew(
        project: string,
        name: string,
        branch: string | null,
        environment: EnvironmentChoice,
        account: AccountChoice,
    ): Promise<Task>;
    /**
     * Starts a task from a prompt: a worktree on a new branch, or on `start.branch`, and its
     * first session, with the prompt waiting for the task's setup. Resolves once both are
     * written down, while the task is set up; how the setup goes arrives as `setup` events,
     * and the prompt goes once it finishes well. A name that is taken gives way to the first
     * free one, which the task returned has.
     */
    taskStart(project: string, name: string, start: TaskStart): Promise<TaskStarted>;
    /**
     * Runs a task's setup again; once it finishes well, what its sessions wait to send goes.
     * Resolves when it is over, and rejects with why it did not finish well.
     */
    taskSetup(project: string, name: string): Promise<Task>;
    /** Stops a task's setup, which leaves the task to be set up again. */
    taskSetupStop(project: string, name: string): Promise<void>;
    /**
     * Sends what a task's sessions wait to send until it is set up now, in the worktree as it
     * is. Resolves to the sessions it went to.
     */
    taskStartAnyway(project: string, name: string): Promise<number[]>;
    /** The end of what a task's last setup printed, and how it ended. */
    taskSetupLog(project: string, name: string): Promise<SetupLog>;
    /**
     * Hands a prompt to a cloud agent working on the project's repository, from the branch of
     * `task` if one is named and it has been pushed. Rejects, saying what to do, if the
     * repository is not on GitHub or has no cloud environment.
     */
    cloudDelegate(
        project: string,
        prompt: string,
        task: string | null,
        provider: CloudProvider,
    ): Promise<CloudTask>;
    /**
     * Hands the conversation of session `id` to a cloud agent, under what it is to do with it;
     * with no instruction it carries on where the conversation ended. Rejects like
     * `cloudDelegate`, and if nothing was said in the session.
     */
    cloudDelegateConversation(
        id: number,
        instruction: string,
        provider: CloudProvider,
    ): Promise<CloudTask>;
    /** The project's cloud tasks; with `refresh`, their statuses are asked for again first. */
    cloudTasks(project: string, refresh: boolean): Promise<CloudTask[]>;
    /** Takes a cloud task off the list, without stopping it. */
    cloudTaskForget(id: number): Promise<void>;
    /** Opens a cloud task's page at its provider. */
    cloudTaskOpen(id: number): Promise<void>;
    /** What a Codex cloud task changed, as a unified diff. Refused while it has none. */
    cloudTaskDiff(id: number): Promise<string>;
    /** Applies what a Codex cloud task changed to a local task's worktree, uncommitted. */
    cloudTaskApply(id: number, project: string, name: string): Promise<void>;
    /** Starts what a task keeps running. Says whether its project has a start command at all. */
    stackStart(project: string, task: string): Promise<boolean>;
    /** Stops what a task keeps running. */
    stackStop(project: string, task: string): Promise<void>;
    /** The end of what a task's stack has printed since it was last started. */
    stackLog(project: string, task: string): Promise<string>;
    /** Every skill Swarmed knows of: its own first, then each agent's. */
    skills(): Promise<Skill[]>;
    /** What a skill of Swarmed's own says to do, for editing. */
    skillBody(name: string): Promise<string>;
    /** Adds a skill of Swarmed's own, or replaces the one of that name. Gives all skills. */
    skillSave(name: string, description: string, body: string): Promise<Skill[]>;
    skillRemove(name: string): Promise<Skill[]>;
    /** Says whether a skill is offered to sessions whose agent lacks it. Gives all skills. */
    skillShare(origin: string, name: string, shared: boolean): Promise<Skill[]>;
    /** A project's environments, by name. */
    environments(project: string): Promise<Record<string, Environment>>;
    /** Adds an environment to a project, or replaces the one of that name. */
    environmentSave(project: string, name: string, environment: Environment): Promise<void>;
    environmentRemove(project: string, name: string): Promise<void>;
    /** The environment a new task of the project is set up in when none is chosen, if any. */
    environmentDefault(project: string): Promise<string | null>;
    /** Makes an environment the default for new tasks; `null` leaves them to the project's own setup. */
    environmentSetDefault(project: string, name: string | null): Promise<void>;
    /** Every account, by name; the main account, Claude Code's own sign-in, is none of them. */
    accounts(): Promise<Account[]>;
    /**
     * Adds an account of `agent`'s, run with `dir`, which must be given in full. Nothing is
     * written into the directory: the user signs the account in with its `sign_in`.
     */
    accountAdd(name: string, agent: string, dir: string): Promise<Account>;
    /**
     * Removes an account; refused, saying by what, while a task or session runs on it or a
     * schedule's new task is to.
     */
    accountRemove(name: string): Promise<void>;
    /** The account new tasks of the project run on when none is chosen; `null` is the main one. */
    accountDefault(project: string): Promise<string | null>;
    /** Makes an account the default for new tasks; `null` leaves them on the main account. */
    accountSetDefault(project: string, name: string | null): Promise<void>;
    /** The files the task has changed since its branch left its base, uncommitted ones included. */
    /** What of a task's work is not committed, and what is not pushed. */
    taskUnpublished(project: string, name: string): Promise<Unpublished>;
    /**
     * A commit message written for a task's uncommitted work, by the agent of `session` or,
     * without one or for Claude Code, by Claude Code's smallest model. Commits nothing.
     */
    taskCommitMessage(project: string, name: string, session: number | null): Promise<string>;
    /** A title and description written for the task's pull request. Opens nothing. */
    taskPullMessage(project: string, name: string, session: number | null): Promise<PullDraft>;
    /**
     * Commits everything in a task's worktree under `message`, unless the repository's `commit`
     * hook holds it. `pastHook` goes past that hook. Resolves once it is committed or held,
     * which can take as long as the hook does.
     */
    taskCommit(
        project: string,
        name: string,
        message: string,
        pastHook: boolean,
    ): Promise<Published>;
    /**
     * Pushes the branch a task's worktree is on to its remote, unless the repository's `push`
     * hook holds it, as `taskCommit` has it.
     */
    taskPush(project: string, name: string, pastHook: boolean): Promise<Published>;
    /**
     * A task's `commit` and `push` hooks as they stand, each with the end of what it printed:
     * every one under way and the last that ended, by number; none when none ran in this Swarmed.
     */
    taskHookRuns(project: string, name: string): Promise<HookRun[]>;
    /**
     * Stops hook run `run` of a task, with everything it started, and resolves once it is over:
     * what it stands before is not done.
     */
    taskHookStop(project: string, name: string, run: number): Promise<void>;
    /** Puts a task's worktree on another of the branches it has been on. */
    taskSwitch(project: string, name: string, branch: string): Promise<void>;
    /** A title and description to start a task's pull request from: its commits. */
    taskPullDraft(project: string, name: string): Promise<PullDraft>;
    /** Opens a pull request for a task's branch, as a draft if asked. */
    taskPullCreate(
        project: string,
        name: string,
        draft: PullDraft,
        asDraft: boolean,
    ): Promise<Pull>;
    /** The pull request of a task's branch with its checks; `null` if it has none. */
    taskPull(project: string, name: string): Promise<Pull | null>;
    /**
     * Links a member task's pull request from each open pull request of its siblings, at the end
     * of their descriptions, by the user's own `gh`, and says what became of each. Refused for a
     * task in no group; one that failed is said in its outcome, never the whole call's.
     */
    taskPullLinkSiblings(project: string, name: string): Promise<SiblingLink[]>;
    /**
     * A message about what holds a task's pull request back, for the user to read and send to the
     * agent of `session`: its failed checks with the last lines of their logs, and, while it is
     * open, a conflict with its base, to merge in, in the worktree that agent reaches it in (a
     * member's, named, from a group task's session). Refused when none failed and it does not
     * conflict.
     */
    taskPullFailure(project: string, name: string, session: number | null): Promise<string>;
    /**
     * The failed checks of a task's pull request as last read, each with what it reported where
     * that could be read (`summary`), through the user's own `gh`. Asked when the window shows a
     * failure, never on a timer; never kept, never told to an agent.
     */
    taskPullCheckSummaries(project: string, name: string): Promise<Check[]>;
    /** Opens a task's pull request in the browser, or the details of its check `check`. */
    taskPullOpen(project: string, name: string, check: string | null): Promise<void>;
    /**
     * How sending a task's pull request news to its agent by itself stands; `null` while the
     * setting is off, or before anything was kept for the task.
     */
    taskPullFixes(project: string, name: string): Promise<PullFixes | null>;
    /**
     * Ends a task's pause of sending its pull request news by itself, and says how it stands.
     * What came during the pause is not sent: the next look takes stock anew.
     */
    taskPullResume(project: string, name: string): Promise<PullFixes | null>;
    /**
     * The repository's issues that `filter` picks, the latest changed first, from its issue
     * source: GitHub through the user's own `gh`, Linear and Jira through their MCP servers as
     * Swarmed signed in to them. Without `gh`, off GitHub or not signed in, the list is empty and
     * says why, naming the tracker to sign in to.
     */
    projectIssues(project: string, filter: IssueFilter): Promise<IssueList>;
    /**
     * One issue read whole, with its comments: GitHub's by its number, the repository's
     * tracker's by its key. Rejects with the tool's reason when it cannot be read.
     */
    projectIssue(project: string, issue: IssueRef): Promise<IssueDetail>;
    /** The issue a task was started for, read now; `null` for a task that is for none. */
    taskIssue(project: string, name: string): Promise<Issue | null>;
    /** Where repository `project`'s issues are: GitHub unless another source was set. */
    projectIssueSource(project: string): Promise<IssueSource>;
    /**
     * Sets where repository `project`'s issues are. Refused for the chats, for a team or filter
     * not named or on more than one line, for a Jira project key that cannot be one, and for
     * JQL with an `ORDER BY` of its own.
     */
    projectIssueSourceSet(project: string, source: IssueSource): Promise<void>;
    /** Whether Swarmed is signed in to each tracker, and as whom. */
    trackerSignIns(): Promise<TrackerSignIn[]>;
    /** Begins signing in to `tracker`: the address to open in the browser, and an id to wait by. */
    trackerSignInStart(tracker: Tracker): Promise<SignInStart>;
    /**
     * Waits for the sign-in begun as `id` to come back from the browser, at most five minutes,
     * and says as whom. Rejects with why it did not.
     */
    trackerSignInFinish(id: string): Promise<TrackerSignIn>;
    /** Forgets the sign-in to `tracker`. */
    trackerSignOut(tracker: Tracker): Promise<void>;
    /** The Jira sites the Atlassian sign-in reaches. Rejects while not signed in to Jira. */
    jiraSites(): Promise<JiraSite[]>;
    /**
     * What Claude Code keeps in its auto-memory for repository `project`: the folder, and its
     * memories with the index first. An empty list where the folder is not there yet. A chat is
     * refused: it has no repository.
     */
    memories(project: string): Promise<Memories>;
    /** The whole text of memory `file` of repository `project`, its frontmatter included. */
    memory(project: string, file: string): Promise<string>;
    /** Opens memory `file` of repository `project` in the user's editor. */
    memoryOpen(project: string, file: string): Promise<void>;
    /**
     * A repository's pull requests of one list (`requested`: the user's review asked for,
     * `mine`: opened by the user, `open`: every open one), through the user's own `gh`. Without
     * `gh`, or off GitHub, the list is empty and says why.
     */
    projectReviewList(project: string, kind: ReviewListKind): Promise<ReviewList>;
    /**
     * A pull request read whole for reviewing: its text, conversation, files, threads and diff,
     * all of one head. Nothing is checked out. Rejects with `gh`'s reason.
     */
    projectReviewPull(project: string, number: number): Promise<PullUnderReview>;
    /** The commit a pull request's branch is on now. */
    projectReviewHead(project: string, number: number): Promise<string>;
    /**
     * Sends a review, as one, on the head the user read: held back, sending nothing, if the
     * head moved since.
     */
    projectReviewSend(project: string, number: number, review: ReviewToSend): Promise<ReviewSent>;
    /** Answers a thread on a pull request's lines, under its comment `commentId`. */
    projectReviewReply(
        project: string,
        number: number,
        commentId: number,
        body: string,
    ): Promise<void>;
    /** Marks a file of a pull request as viewed on GitHub, or takes the mark away. */
    projectReviewViewed(
        project: string,
        number: number,
        path: string,
        viewed: boolean,
    ): Promise<void>;
    /** What working on a pull request starts from: its branch, and a task on it, if any. Reads only. */
    projectReviewWork(project: string, number: number): Promise<ReviewWork>;
    /**
     * The guide kept for a pull request, whatever head it was written on; `null` for none. Asks
     * GitHub nothing.
     */
    projectReviewGuide(project: string, number: number): Promise<Guide | null>;
    /**
     * Has the agent of the settings (`guide_agent`, `guide_model`) write a guide of a pull
     * request from its diff and its own text, with no tools and no worktree; checks it, keeps it
     * in place of the one before, and returns it. Rejects with why it could not be written.
     */
    projectReviewGuideWrite(project: string, number: number): Promise<Guide>;
    /** What a repository allows for merging its pull requests. GitHub is asked once per run. */
    projectMergeRules(project: string): Promise<MergeRules>;
    /**
     * Merges a task's pull request with `method`, `when` asked, if its head is still `head`, the
     * one the user saw. No branch is deleted.
     */
    taskPullMerge(
        project: string,
        name: string,
        method: MergeMethod,
        when: MergeWhen,
        head: string,
    ): Promise<MergeReport>;
    /** Turns off the auto-merge of a task's pull request. */
    taskPullAutoMergeOff(project: string, name: string): Promise<MergeReport>;
    /**
     * Who can be asked to review a task's pull request: GitHub's suggestions first, then the
     * people its repository can assign, without the user and its author. Asks GitHub now.
     */
    taskPullReviewers(project: string, name: string): Promise<ReviewerList>;
    /**
     * Asks `login` to review a task's pull request, through the user's own `gh`, and gives it as
     * read again after, if it could be. Rejects with GitHub's refusal in its words.
     */
    taskPullAskReview(project: string, name: string, login: string): Promise<Pull | null>;
    taskChanges(project: string, name: string): Promise<FileChange[]>;
    /** One changed file's diff. */
    taskDiff(project: string, name: string, path: string): Promise<FileDiff>;
    /**
     * Who wrote each line the task's diff adds to one file: a turn of one of its sessions, or
     * several at work at once, outside any turn, or earlier than the checkpoints kept.
     */
    taskLineAuthors(project: string, name: string, path: string): Promise<LineAuthors>;
    /** The turns of a session whose checkpoints are kept, oldest first. */
    sessionTurns(id: number): Promise<Turn[]>;
    /** What one turn of a session changed, by the number of the message that began it. */
    sessionTurnChanges(id: number, message: number): Promise<TurnChanges>;
    /** How one file changed in one turn of a session. */
    sessionTurnDiff(id: number, message: number, path: string): Promise<FileDiff>;
    /**
     * A file the task changed as it was at the task's starting point (`old`) or as it is in the
     * worktree (`new`): an image as a checked `data:` address, text cut as diffs are, anything
     * else said in words. A path out of the worktree is refused.
     */
    taskChangeVersion(
        project: string,
        name: string,
        path: string,
        side: VersionSide,
    ): Promise<FileVersion>;
    /** Opens that version of a file the task changed in the system's viewer. */
    taskChangeOpen(project: string, name: string, path: string, side: VersionSide): Promise<void>;
    /**
     * A file one turn of a session changed as it was before its message (`old`) or when the turn
     * ended (`new`), read from the turn's checkpoints, as `taskChangeVersion` reads it.
     */
    sessionTurnVersion(
        id: number,
        message: number,
        path: string,
        side: VersionSide,
    ): Promise<FileVersion>;
    /** Opens that version of a file one turn changed in the system's viewer. */
    sessionTurnOpen(id: number, message: number, path: string, side: VersionSide): Promise<void>;
    /**
     * What taking session `id` back to before its message number `message` would do now:
     * whether it can, with its files or without, and what would change. Changes nothing.
     */
    sessionRewindCheck(id: number, message: number): Promise<RewindCheck>;
    /**
     * Takes session `id` back to before its message number `message`: that message and what
     * followed no longer count, and its agent goes on from there. With `files`, the worktree's
     * files go back to how they were before it too.
     */
    sessionRewind(id: number, message: number, files: boolean): Promise<RewindDone>;
    /** Puts back the files session `id`'s latest rewind took back. */
    sessionFilesPutBack(id: number): Promise<void>;
    /** Opens the task's worktree, with its branch checked out, in the user's editor. */
    taskOpenEditor(project: string, name: string): Promise<void>;
    /** What the folder `dir` of a task's worktree holds; the worktree itself for an empty `dir`. */
    taskFiles(project: string, name: string, dir: string): Promise<FileListing>;
    /**
     * One file of a task's worktree, to show in the window: refused for a path that leads out of
     * the worktree, by its wording or once links are followed.
     */
    taskFile(project: string, name: string, path: string): Promise<TaskFile>;
    /** Opens a file of a task's worktree in the user's editor. */
    taskOpenFile(project: string, name: string, path: string): Promise<void>;
    /** Opens the task's worktree in the terminal application the user chose. */
    taskOpenTerminal(project: string, name: string): Promise<void>;
    /** Opens the task's running stack in the default browser. */
    taskOpenUrl(project: string, name: string): Promise<void>;
    /** Opens a web or mail link in the user's browser, never in Swarmed's own window. */
    openLink(url: string): Promise<void>;
    /** The user's note on a repository, or on one of its tasks; empty if there is none. */
    note(project: string, task: string | null): Promise<string>;
    /** Replaces that note. Nothing but blank space removes it. */
    setNote(project: string, task: string | null, text: string): Promise<void>;
    /** The providers a key can be stored for, and which have one. */
    apiKeys(): Promise<ApiKeyInfo[]>;
    /** Stores a provider's key in the system's keychain. It cannot be read back. */
    setApiKey(name: string, key: string): Promise<void>;
    deleteApiKey(name: string): Promise<void>;
    /** The names of a repository's secrets, by name; their values are never read back. */
    projectSecrets(project: string): Promise<string[]>;
    /** Stores a repository's secret in the system's keychain, replacing one of the same name. */
    setProjectSecret(project: string, name: string, value: string): Promise<void>;
    /** Removes a repository's secret; its agents stop getting it from their next start. */
    deleteProjectSecret(project: string, name: string): Promise<void>;
    settings(): Promise<Settings>;
    /**
     * What of Swarmed's configuration could not be understood, each said for the user and led
     * by its file. What was understood is in use.
     */
    configProblems(): Promise<string[]>;
    /**
     * Replaces the settings. A branch prefix other than the one kept is checked by git's rules
     * first, and refused with git's reason.
     */
    setSettings(settings: Settings): Promise<void>;
    /**
     * The branch a task called fix-login would get with `prefix` as the branch prefix: the
     * login's when it is empty. Rejected with git's reason when git would not take it.
     */
    branchExample(prefix: string): Promise<string>;
    /** The names of the sounds a notice can play on this Mac, sorted; none elsewhere. */
    notifySounds(): Promise<string[]>;
    /**
     * Sends one notice now with `sound` (`default`, `none` or a sound's name), so it can be
     * heard before it is chosen.
     */
    notifyTry(sound: string): Promise<void>;
    /** The installed app's version, such as `0.1.0`: the app crate's, which is the workspace's. */
    version(): Promise<string>;
    /** Where updating Swarmed stands. */
    updateState(): Promise<UpdateState>;
    /** Looks for a new version now; with automatic updates on, downloads it too. */
    updateCheck(): Promise<UpdateState>;
    /** Downloads the new version if need be, and restarts Swarmed to install it. */
    updateRestart(): Promise<void>;
    /** Calls `listener` whenever where updating stands changes. */
    onUpdateState(listener: (state: UpdateState) => void): Promise<Unsubscribe>;
    /**
     * Whether this Mac can recognise speech for the message box: Swarmed's own app, on macOS.
     * Asks nothing of the system, so it is read at the start.
     */
    dictationAvailable(): Promise<boolean>;
    /**
     * The languages voice input can recognise on this Mac alone, as BCP-47 ids: those with a
     * model on the device. Starts a process to ask, so it is read only where it is shown.
     */
    dictationLanguages(): Promise<string[]>;
    /**
     * Starts listening for the message box of this window, ending a run already going. What is
     * heard comes as `onDictation`'s events, to this window alone; nothing is ever sent.
     */
    dictationStart(): Promise<void>;
    /** Stops listening: the run says what it heard last, then `ended`. */
    dictationStop(): Promise<void>;
    /** Calls `listener` with what each run of voice input this window started says. */
    onDictation(listener: (event: DictationEvent) => void): Promise<Unsubscribe>;
    /** The user's configuration of the terminal. */
    terminalConfig(): Promise<TerminalConfig>;
    /** Keeps `text`, JSON as written, as the terminal's configuration; fails with the reason if it cannot be used. */
    terminalConfigSave(text: string): Promise<TerminalConfig>;
    /** The user's custom layout. Fails if its file was edited into something unusable. */
    customLayout(): Promise<CustomLayout>;
    /** Keeps `text`, JSON as written, as the custom layout; fails with the reason if it cannot be drawn. */
    customLayoutSave(text: string): Promise<CustomLayout>;
    /** The user's own stylesheet: what the window applies, and what its file holds. */
    stylesheet(): Promise<Stylesheet>;
    /** Writes `text` to the user's stylesheet and applies it: saved in Settings, it is theirs. */
    stylesheetSave(text: string): Promise<Stylesheet>;
    /** Applies `text`, the stylesheet's file as the user was shown it, without writing it. */
    stylesheetAccept(text: string): Promise<Stylesheet>;
    /** Opens the user's stylesheet in their editor, made first with a starting comment. */
    stylesheetOpen(): Promise<void>;
    /** Leaves the user's stylesheet out until Swarmed quits, or with `false` takes it back. */
    stylesheetLeftOut(leftOut: boolean): Promise<Stylesheet>;
    /** Calls `listener` for every line a hook prints while a task is created or removed. */
    onHookOutput(listener: (output: HookOutput) => void): Promise<Unsubscribe>;
    /** Creates a session in a task. Its agent starts with the first message. */
    sessionNew(project: string, task: string, setup: SessionSetup): Promise<Session>;
    /**
     * A new session in the same task that starts with what was said in session `id`: all of
     * it, or its message number `from` and what was said after it, counting from 0 every
     * message sent into it. With `agent`, the new session runs on that agent: a clone of the
     * conversation for another agent to carry on.
     */
    sessionFork(id: number, from: number | null, agent?: string): Promise<Session>;
    /**
     * A new session in task `task` of `project`, on the same agent and under the same title,
     * that starts with all that was said in session `id`: for a chat whose work belongs in a
     * repository. The first session stays as it is.
     */
    sessionForkInto(id: number, project: string, task: string): Promise<Session>;
    /**
     * A page of the conversations started outside Swarmed that no session holds, such as in a
     * terminal, newest first. With `project`, those that go into that repository: Claude Code's
     * of any of its folders, and on the first page those of each agent that lists them over ACP
     * of its tasks' worktrees. With `null`, Claude Code's of every folder on this machine.
     * `before` is the `older` of the page before, `null` for the first. An agent that could not
     * be asked is a line in `problems`, never a rejection. A chat is refused: it has no
     * repository.
     */
    outsideSessions(project: string | null, before: Older | null): Promise<OutsideSessions>;
    /**
     * Takes conversation `id` of agent `agent` in as a new session where it goes (`Goes`): moved
     * into the task whose worktree it ran in, or carried on as a copy in a new task, with the
     * folder's uncommitted changes unless `changes` leaves them out, in the task whose worktree
     * holds the folder, or in a new chat. `project` and `task`, where given, are where it is to
     * go, and refused where it goes elsewhere; an agent other than Claude Code needs `project`.
     * The session shows what was said in it, and carries it on with its next message. Rejects
     * with the core's reason where it was refused, such as a move while it is still open in a
     * terminal.
     */
    sessionTakeIn(
        project: string | null,
        agent: string,
        id: string,
        task: string | null,
        changes: Changes,
    ): Promise<Session>;
    /**
     * Asks a question about session `id` on the side (`/btw`): its agent answers from what was
     * said there and the side questions `earlier`, with no tools, and nothing of it is kept in
     * the session, whose agent never hears it.
     */
    sessionSideQuestion(id: number, earlier: SideTurn[], question: string): Promise<SideAnswer>;
    /**
     * Keeps a side chat on session `id` as a fork: a new session in the same task that starts
     * with what was said there and then the side questions and answers `side`.
     */
    sessionSideKeep(id: number, side: SideTurn[]): Promise<Session>;
    /**
     * Stops the side question asked about session `id`, if one is being answered: its pane was
     * closed, and nobody waits for the answer. Its call ends refused.
     */
    sessionSideStop(id: number): Promise<void>;
    /**
     * Everything the session has said and been told, oldest first, and how far the read went
     * by event id: what is heard later with an id up to there, the history holds already. With
     * `waiting`, only the few events that say what it still waits on (`eventsWaiting`): a part of
     * the history, which never stands in for it.
     */
    sessionEvents(id: number, waiting?: boolean): Promise<SessionHistory>;
    /**
     * Starts a turn, starting the session's agent first if it is not running. `files` are
     * listed under the message by their paths, and the `sessions` and the pull requests and
     * issues (`github`, by number) it mentions under the words before them; a session the
     * session cannot read, or a number nobody read (`projectGithubRead`), is refused before
     * anything is sent.
     */
    sessionSend(
        id: number,
        text: string,
        files?: string[],
        sessions?: number[],
        github?: number[],
        elements?: number[],
    ): Promise<void>;
    /**
     * The sessions session `id` can mention with `@`: those its agent can read, those of its
     * own task first, then the latest at work.
     */
    sessionReachable(id: number): Promise<Reachable[]>;
    /** The sessions a new task's first message in `project` can mention, the latest at work first. */
    projectReachable(project: string): Promise<Reachable[]>;
    /**
     * What `#` offers in a repository for `query`, through the user's `gh`: with nothing typed
     * its latest changed pull requests and issues, for a number that one, for words those
     * GitHub's search finds; or why there are none. Kept by the core, so that a message
     * mentioning one goes without asking again.
     */
    projectGithubItems(project: string, query: string): Promise<GitHubItems>;
    /**
     * Reads the pull requests and issues `numbers` of a repository unless they were read a
     * moment ago: asked before a message mentioning them is sent, which then waits on nothing.
     */
    projectGithubRead(project: string, numbers: number[]): Promise<GitHubItem[]>;
    /**
     * Keeps images pasted into a message to the session, each in base64, as files of the
     * session's own, and resolves to their paths, to attach to the message like any file.
     * Rejects, saying why, an image in a format agents do not read or too large.
     */
    sessionImagesKeep(id: number, images: string[]): Promise<string[]>;
    /** An image pasted into the session, as a `data:` address to show it from. */
    sessionImage(id: number, path: string): Promise<string>;
    /** Opens an image pasted into the session in the system's viewer. */
    sessionImageOpen(id: number, path: string): Promise<void>;
    /**
     * An image in the worktree of the session's task, at its absolute `path`, as a `data:`
     * address to draw on before it goes with a message. Rejects, saying why, a path out of the
     * worktree (links followed) and anything but a PNG, JPEG, GIF or WebP image small enough.
     */
    sessionWorktreeImage(id: number, path: string): Promise<string>;
    /** The folder that holds every session's pasted images, a folder named by its id each. */
    attachmentsRoot(): Promise<string>;
    /**
     * Writes session `id`'s conversation as it counts now (what a rewind took back is left out)
     * to `path`, as a Markdown file or one self-contained HTML page, with what was said and the
     * `parts` asked for. Rejects a path that is not absolute or does not end as `format` does.
     */
    sessionExport(
        id: number,
        format: ExportFormat,
        parts: ExportParts,
        path: string,
    ): Promise<void>;
    /**
     * Tells a waiting message to the agent now, in the middle of its turn, without stopping
     * it: only for an agent that `hears_mid_turn`.
     */
    sessionTellNow(id: number, message: number): Promise<void>;
    /** Sends a message now: a turn under way is stopped, and it goes ahead of anything waiting. */
    sessionMessageNow(
        id: number,
        text: string,
        files?: string[],
        sessions?: number[],
        github?: number[],
        elements?: number[],
    ): Promise<void>;
    /** The messages waiting for the session's agent to finish, first to be sent first. */
    sessionQueue(id: number): Promise<QueuedMessage[]>;
    /**
     * Adds a message to the queue: it is sent by itself when the agent's turn ends well or is
     * stopped.
     */
    sessionEnqueue(
        id: number,
        text: string,
        files?: string[],
        sessions?: number[],
        github?: number[],
        elements?: number[],
    ): Promise<QueuedMessage[]>;
    /**
     * Rewrites a waiting message, with its files and the sessions it mentions listed under it
     * as when it was queued; no text and nothing attached take it out of the queue.
     */
    sessionQueueEdit(
        id: number,
        message: number,
        text: string,
        files?: string[],
        sessions?: number[],
        github?: number[],
        elements?: number[],
    ): Promise<QueuedMessage[]>;
    /**
     * Holds a waiting message while it is edited, or renews the hold: while the first one is
     * held the queue sends nothing by itself. `false` once the message no longer waits.
     */
    sessionQueueHold(id: number, message: number): Promise<boolean>;
    /** Lets go of a waiting message left as it was; a send held back for it goes now. */
    sessionQueueLetGo(id: number, message: number): Promise<void>;
    /** Sends the first waiting message now, for a queue a failed turn or a stopped agent left. */
    sessionSendQueued(id: number): Promise<void>;
    /**
     * Sends a waiting message now, ahead of the others. A turn under way is stopped first and
     * the message goes as soon as it has ended.
     */
    sessionSendNow(id: number, message: number): Promise<void>;
    /** Says the user has looked at the session, so it is no longer unread. */
    sessionMarkRead(id: number): Promise<void>;
    sessionAllow(id: number, requestId: string): Promise<void>;
    /** Answers the questions an agent put to the user, each by its text. */
    sessionAnswer(id: number, requestId: string, answers: Record<string, string>): Promise<void>;
    /**
     * Answers a change to Swarmed's configuration that an agent proposed. A repository's secret
     * is declined here, and kept only with its value (`configAnswerSecret`).
     */
    configAnswer(requestId: string, accepted: boolean): Promise<void>;
    /**
     * Keeps the secret an agent asked for, with the value the user typed: it goes to the
     * keychain, and every agent of the repository's tasks gets it from its next start.
     */
    configAnswerSecret(requestId: string, value: string): Promise<void>;
    sessionDeny(id: number, requestId: string, reason: string): Promise<void>;
    /** Stops the current turn; the session stays usable. */
    sessionInterrupt(id: number): Promise<void>;
    /** What a task's agents left running in the background, the running ones first. */
    taskBackground(project: string, name: string): Promise<BackgroundTask[]>;
    /** Asks a session's agent to stop something it left running. */
    sessionStopBackground(id: number, taskId: string): Promise<void>;
    /**
     * Asks a session's agent to send the command or sub-agent that call `toolUseId` waits on
     * to the background, or with `null` every one a call waits on: the call returns and the
     * turn goes on. `false` when it did not go: it had ended, or was there already.
     */
    sessionSendToBackground(id: number, toolUseId: string | null): Promise<boolean>;
    /**
     * What a command a session's agent left running printed: from `from` on, or its latest
     * part; `null` once the file is gone.
     */
    sessionBackgroundOutput(
        id: number,
        taskId: string,
        from: number | null,
    ): Promise<BackgroundOutput | null>;
    /**
     * The commands and skills a message can call by starting with `/`, as last reported by the
     * session's agent; for `null` or a session that has not run, by the newest session.
     */
    slashCommands(id: number | null): Promise<SlashCommand[]>;
    /**
     * Answers the questions a command such as `/model` put to the user, each by its text,
     * which makes the change. `null` puts them aside and changes nothing.
     */
    sessionCommandAnswer(
        id: number,
        requestId: string,
        answers: Record<string, string> | null,
    ): Promise<void>;
    /**
     * Changes the model and supervision. A running agent is told at once: the model applies
     * from its next turn, the supervision from its next action.
     */
    sessionConfigure(id: number, settings: SessionSettings): Promise<Session>;
    /**
     * Puts a session that has not begun on another agent, with that agent's default model.
     * Refused once the session has talked to its agent.
     */
    sessionSetAgent(id: number, agent: string): Promise<Session>;
    /**
     * Hands over an HTML document an agent wrote and returns the address a sandboxed frame
     * loads it from: an origin of its own, with no access to the app.
     */
    viewUrl(document: string): Promise<string>;
    /**
     * Which rule this page shows such documents by, given what it `found` out about itself
     * (`viewRule.ts`), or the address of the check to load first. The app's own windows find out
     * something else than a page elsewhere, and are told the rule at once.
     */
    viewRule(found: PageFound | WindowFound): Promise<ViewAnswer>;
    /** Opens such a document in the user's browser, under the same restrictions as the frame. */
    viewOpen(document: string): Promise<void>;
    /**
     * Makes the app an MCP server attached to a call ready for a frame, from the file it is
     * kept in, under the policy its server's declaration comes to: the address it loads from
     * (an origin of its own) and what it may reach.
     */
    appUrl(
        id: number,
        toolUseId: string,
        document: string,
        csp: AppCsp,
    ): Promise<AppShown & { address: string }>;
    /**
     * Calls a tool of its own server for the app shown under a call, through the session's
     * agent, which may ask the user first, and returns the tool's result.
     */
    sessionAppCall(id: number, toolUseId: string, tool: string, args: unknown): Promise<unknown>;
    /**
     * Opens the session's terminal, starting a shell in the task's worktree if none runs, and
     * returns what it has printed so far, to redraw it.
     */
    terminalOpen(id: number, cols: number, rows: number): Promise<TerminalOpened>;
    /** Types into the session's terminal. */
    terminalWrite(id: number, data: string): Promise<void>;
    terminalResize(id: number, cols: number, rows: number): Promise<void>;
    /** Calls `listener` for everything any session's terminal prints, from now on. */
    onTerminalOutput(listener: (output: TerminalOutput) => void): Promise<Unsubscribe>;
    /** The browser a task's Chrome runs on, or what would install one. */
    browserSetup(): Promise<BrowserSetup>;
    /** Installs Google Chrome with Homebrew, by the command `browserSetup` gives. */
    browserInstall(): Promise<BrowserSetup>;
    /** A task's browser as the pane shows it, without starting it. */
    browserState(taskId: number): Promise<BrowserState>;
    /** Starts the task's Chrome, or connects to the one that runs. */
    browserOpen(taskId: number): Promise<BrowserState>;
    /** Stops the task's Chrome. Its profile, with what was signed in to there, stays. */
    browserStop(taskId: number): Promise<void>;
    /**
     * Shows `tab` (the one shown, else the first, for `null`) at the room the pane gives it,
     * starting the task's Chrome if it does not run. Its pictures come from now on.
     */
    browserShow(taskId: number, tab: string | null, viewport: Viewport): Promise<BrowserState>;
    /** The pane is off screen: no more pictures. */
    browserHide(taskId: number): Promise<void>;
    /** Brings the window of a task's Chrome with a window of its own forward, on `tab`. */
    browserRaise(taskId: number, tab: string | null): Promise<void>;
    /** What the mouse did on the picture, passed on to the tab shown. */
    browserMouse(taskId: number, input: MouseInput): Promise<void>;
    /** A key on the picture, passed on to the tab shown. */
    browserKey(taskId: number, input: KeyInput): Promise<void>;
    /** Text pasted or composed on the picture, typed into the tab shown. */
    browserText(taskId: number, text: string): Promise<void>;
    /** Sends a tab to an address typed, back, forward, again, or stops it loading. */
    browserGo(taskId: number, tab: string, go: BrowserGo): Promise<void>;
    /** Opens a tab, on an address or empty, and returns its id. */
    browserTabNew(taskId: number, url: string | null): Promise<string>;
    browserTabClose(taskId: number, tab: string): Promise<void>;
    /** Answers the dialog a tab opened, with the text a `prompt` asks for. */
    browserDialog(taskId: number, tab: string, accept: boolean, text: string | null): Promise<void>;
    /** What a tab logged that is kept, oldest first. */
    browserConsole(taskId: number, tab: string): Promise<ConsoleLine[]>;
    /**
     * Puts the tab the pane shows into Chrome's inspect mode for a pick that goes to session
     * `sessionId`, and resolves once the user clicks an element: the element as read from
     * Chrome and kept with its picture in the session's folder. `null` when picking ended
     * without one: `browserPickEnd`, another pick, another tab shown, the browser gone.
     */
    browserPick(taskId: number, sessionId: number): Promise<PickedElement | null>;
    /** Ends picking in the task's browser without a pick. */
    browserPickEnd(taskId: number): Promise<void>;
    /** The elements picked for a session, by number, as they were kept. */
    sessionElements(id: number, numbers: number[]): Promise<PickedElement[]>;
    /** Calls `listener` for the pictures, tabs and console lines of every task's browser. */
    onBrowserEvent(listener: (event: BrowserEvent) => void): Promise<Unsubscribe>;
    /**
     * What the settings can pick each platform's device from, asked of `simctl` and the
     * Android emulator; for a platform where that cannot be asked, why not, in words.
     */
    deviceChoices(): Promise<DeviceChoices>;
    /** How a task's device stands, as written down, without starting it. */
    deviceState(taskId: number, platform: DevicePlatform): Promise<DeviceState>;
    /**
     * Opens a task's device: makes it on first use, boots it and opens its window, or brings
     * the simulator's forward if it runs already; resolves once it has booted. Refused for a
     * chat, for a platform with no device picked, and past `max_devices`, with why.
     */
    deviceOpen(taskId: number, platform: DevicePlatform): Promise<DeviceState>;
    /** Stops a task's device. It stays the task's, with what was installed on it. */
    deviceStop(taskId: number, platform: DevicePlatform): Promise<void>;
    /**
     * The Device pane shows the task's Android emulator at the room it gives: its pictures come
     * from now on, as `onDeviceEvent`'s frames, at that size. Refused for one that does not run
     * or runs in a window of its own, with why.
     */
    deviceShow(taskId: number, viewport: Viewport): Promise<void>;
    /** The Device pane is off screen: no more pictures. */
    deviceHide(taskId: number): Promise<void>;
    /** A finger on the emulator's picture, passed on to it. */
    deviceTouch(taskId: number, input: DeviceTouch): Promise<void>;
    /** A key on the emulator's picture, or one of its buttons, passed on to it. */
    deviceKey(taskId: number, input: DeviceKey): Promise<void>;
    /**
     * Text pasted or composed on the emulator's picture, typed into it as on a US keyboard: only
     * plain ASCII reaches it, the emulator drops the rest.
     */
    deviceText(taskId: number, text: string): Promise<void>;
    /** A scroll on the emulator's picture, passed on to it as a finger's drag. */
    deviceWheel(taskId: number, input: DeviceWheel): Promise<void>;
    /** Calls `listener` for the pictures of every task's emulator shown, and agents' asking. */
    onDeviceEvent(listener: (event: DeviceEvent) => void): Promise<Unsubscribe>;
    /** The sites allowed and refused in the tasks' browsers: everywhere, per repository, per task. */
    browserSites(): Promise<BrowserSite[]>;
    /**
     * Puts `host` on a list, allowed or refused: everywhere with both ids `null`, in repository
     * `projectId`'s tasks, or in task `taskId` alone. A host that cannot be one is refused, with
     * why.
     */
    browserSiteAdd(
        host: string,
        allowed: boolean,
        projectId: number | null,
        taskId: number | null,
    ): Promise<BrowserSite>;
    /** Takes a site off its list. */
    browserSiteRemove(id: number): Promise<void>;
    /**
     * Answers the site a navigation in session `sessionId`'s tab waits on. Refused when the
     * question is no longer open, or another Swarmed runs the session.
     */
    browserSiteAnswer(sessionId: number, requestId: string, choice: SiteChoice): Promise<void>;
    /**
     * Opens Claude Code on the screen of `command`, named without its slash, in a terminal of
     * the session's own apart from its shell, or shows the one that runs on it. Nothing it
     * shows is given to the agent. Refused for a command Swarmed does its own way.
     */
    claudeTerminalOpen(
        id: number,
        command: string,
        cols: number,
        rows: number,
    ): Promise<TerminalOpened>;
    claudeTerminalWrite(id: number, data: string): Promise<void>;
    claudeTerminalResize(id: number, cols: number, rows: number): Promise<void>;
    /** Ends the Claude Code the session opened, if one runs. */
    claudeTerminalClose(id: number): Promise<void>;
    /**
     * An interactive helper's terminal as it stands: its Claude Code, typed into and resized
     * as a screen is (`claudeTerminalWrite`, `claudeTerminalResize`) and heard on the same
     * stream, or its last screen once it has ended. Only closing the session ends it.
     */
    helperTerminalOpen(id: number, cols: number, rows: number): Promise<TerminalOpened>;
    /** Calls `listener` for everything such a Claude Code prints, and when it ends. */
    onClaudeTerminalOutput(listener: (output: TerminalOutput) => void): Promise<Unsubscribe>;
    /**
     * What the user's status line script prints for the session, or `null` if no script is
     * configured and the built-in pieces apply.
     */
    statusLine(id: number): Promise<string | null>;
    /**
     * The last usage figures heard for each account of each agent with a usage reader: each
     * agent's main account first, then its accounts by name. Asks no reader and fetches
     * nothing; changes arrive as `account_usage` events for Claude Code, naming the account,
     * and `agent_usage` events for any other.
     */
    accountUsages(): Promise<UsageOfAccount[]>;
    /**
     * Asks the session's reader for account usage now. Claude Code starts if it is not
     * running. Returns once asked, or once the question is set to go when Claude Code's own
     * copy of the figures is old enough for it to fetch them again, and says when; the plan's
     * limits and the extra usage arrive as the session's events, with nothing in the
     * conversation, and change the account's usage for its sessions. Other readers report
     * `agent_usage` or `usage_read_failed` events without
     * starting the session's agent.
     */
    sessionUsageRefresh(id: number): Promise<UsageAsk>;
    /**
     * Turns Remote Control of a Claude Code session on or off: whether it can be reached from
     * claude.ai and the Claude app. How it goes arrives as the session's `remote_control` events.
     */
    sessionRemoteControl(id: number, on: boolean): Promise<void>;
    /**
     * Lets a session a usage limit stopped go on by itself when the limit resets, and says when,
     * in seconds since 1970: a message is sent to it then. Every front end hears of it as a
     * `continuation` event. Refused when no limit still to reset stopped its latest turn.
     */
    sessionContinueAtReset(id: number): Promise<number>;
    /** Cancels a session's going on by itself when a usage limit resets. */
    sessionContinueCancel(id: number): Promise<void>;
    /**
     * Goes on with a session whose agent stopped with an error: its agent is started again and
     * told to continue where it stopped, a message recorded with `after_error`, never as typed.
     * Refused unless the session's status is `errored`, for a closed session, and while another
     * Swarmed runs it.
     */
    sessionGoOn(id: number): Promise<void>;
    /** Gives the session a title of the user's choosing. Every front end hears of it as an event. */
    sessionRename(id: number, title: string): Promise<Session>;
    /**
     * Has a session work for another of the same repository, in any task, or with `null` for
     * nobody. Refused for a closed one on either side, and for one that works for it already,
     * however far up. Both agents are told with their next message.
     */
    sessionSetParent(id: number, parent: number | null): Promise<Session>;
    /** The roles a session can have, in the order they are offered. */
    roles(): Promise<RoleInfo[]>;
    /**
     * Gives a session the role called `role`, or with `null` takes its role off. Once something
     * was said in it, the change is recorded and its agent is told with the next message.
     */
    sessionSetRole(id: number, role: string | null): Promise<Session>;
    /** Puts a mark on a session; the colour `none` takes it off. */
    sessionMark(id: number, colour: MarkColour | "none", label: string): Promise<Session>;
    /** The sessions in which `query` was said, closed ones included. */
    sessionsSearch(query: string): Promise<SearchHit[]>;
    /**
     * Repositories, tasks and sessions whose name, title, branch, pull request or issue number
     * hold every word; put-away tasks and closed sessions after open ones.
     */
    find(words: string): Promise<Found[]>;
    /** A task's closed sessions, the one closed last first. */
    sessionsClosed(project: string, task: string): Promise<Session[]>;
    /** Puts a closed session back in the tree, with its conversation as it was. */
    sessionReopen(id: number): Promise<Session>;
    /**
     * Stops the session's agent and takes the session out of the tree. Its history is kept.
     * With `withWorkers`, the open sessions that work for it, however far down and in whichever
     * task, are closed too, the deepest first; refused whole if another Swarmed runs one.
     * Resolves to the sessions closed, `id` last.
     */
    sessionClose(id: number, withWorkers: boolean): Promise<number[]>;
    /**
     * The sessions that work for a session, however far down and in whichever task, each right
     * after the one it works for; the closed ones too with `closed`. Those under a closed one
     * are listed either way.
     */
    sessionDescendants(id: number, closed: boolean): Promise<Descendant[]>;
    /** Deletes a session and its conversation for good, open or closed. */
    sessionDelete(id: number): Promise<void>;
    /** Calls `listener` for every event of every running session, from now on. */
    onSessionEvent(listener: (event: SessionEvent) => void): Promise<Unsubscribe>;
    /** Calls `listener` with the session a notification was about, when the user clicks it. */
    onNoticeOpened(listener: (sessionId: number) => void): Promise<Unsubscribe>;
    /**
     * The `swarmed://` links handed to the app since this was last asked, oldest first, each
     * resolved by the core; asking takes them, so each is answered once. A link that started
     * the app waits here for the window.
     */
    linksWaiting(): Promise<LinkOpened[]>;
    /** Calls `listener` when a link is waiting (`linksWaiting`), in the main window alone. */
    onLinkWaiting(listener: () => void): Promise<Unsubscribe>;
    /** Calls `listener` when events were dropped and anything on screen should be reloaded. */
    onEventsLagged(listener: () => void): Promise<Unsubscribe>;
    /** Calls `listener` with the id of one of Swarmed's own items in the menu bar, when chosen. */
    onMenu(listener: (item: string) => void): Promise<Unsubscribe>;
    /**
     * Pops session `id` out into a window of its own, with `draft`, what its message box held,
     * handed over in memory; or brings its window forward if it has one, which takes nothing.
     * Whether a window was opened, and so took the draft.
     */
    sessionWindowOpen(id: number, draft: Draft | null): Promise<boolean>;
    /**
     * Brings session `id`'s own window forward, if it has one; it never opens one. Whether it
     * had one.
     */
    sessionWindowForward(id: number): Promise<boolean>;
    /** Takes the draft handed over for session `id`, once; `null` when there is none. */
    sessionWindowDraft(id: number): Promise<Draft | null>;
    /**
     * Closes session `id`'s own window, with `draft` handed back to the main window, which opens
     * the session if `open` says so.
     */
    sessionWindowDock(id: number, draft: Draft | null, open: boolean): Promise<void>;
    /**
     * Shows session `id` where it is, as a clicked notice does: in its own window if it has one,
     * else in the main window.
     */
    sessionShow(id: number): Promise<void>;
    /** The sessions that have a window of their own. */
    sessionWindows(): Promise<number[]>;
    /** Calls `listener` in the main window when a session's own window went. */
    onSessionWindowClosed(listener: (closed: WindowClosed) => void): Promise<Unsubscribe>;
    /** Calls `listener` in a session's own window when the user asked to close it. */
    onWindowCloseAsked(listener: () => void): Promise<Unsubscribe>;
    /**
     * Tells every window that this one saved the configuration (settings, layout, stylesheet,
     * terminal), which the core says nothing of to its own process's windows.
     */
    configurationSaved(): Promise<void>;
    /** Calls `listener` when a window saved the configuration (`configurationSaved`). */
    onConfigurationSaved(listener: () => void): Promise<Unsubscribe>;
}
