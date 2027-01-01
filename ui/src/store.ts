import { create } from "zustand";
import { MAIN_ACCOUNT, usageKey, usagesByKey } from "./accounts";
import { runSaid, type Starting, startingWith, startingWithout } from "./actionbar";
import { newestAgents } from "./agentsNow";
import { AnswerLost, type Api, LINK_UP, LinkError, type LinkStanding, NotSent } from "./api/client";
import type {
    AccountUsage,
    Action,
    AgentEvent,
    CleanupItem,
    CleanupKind,
    CleanupRun,
    CustomLayout,
    DevicePlatform,
    DictationEvent,
    Guide,
    HookRun,
    Issue,
    IssueSource,
    LinkOpened,
    NoteTarget,
    PhoneStatus,
    Project,
    PublishHook,
    Pull,
    PullFixes,
    QueuedMessage,
    RemoveTarget,
    Schedule,
    SessionEvent,
    SessionHistory,
    SessionSettings,
    Settings,
    SetupProgress,
    Stylesheet,
    Template,
    TerminalConfig,
    Unpublished,
    UpdateState,
    Watch,
    WindowClosed,
} from "./api/types";
import { problemOf } from "./branchPrefix";
import { type BrowserAsked, openedBy, paneOpenFor, stillAsked } from "./browser";
import { CHATS } from "./chats";
import {
    answerBelongs,
    type CheckReports,
    reportsAsked,
    reportsRead,
    reportsToAsk,
} from "./checkReports";
import { CLAUDE } from "./claude";
import { laterRun, refusedRun, removedTasks } from "./cleanup";
import type { CloudTarget } from "./cloud";
import type { Comparison } from "./components/CompareDialog";
import {
    type DevicesStarting,
    deviceStartsUnseen,
    withDeviceStart,
    withoutDeviceStart,
} from "./devices";
import {
    asked,
    caretNoted,
    type Dictation,
    type DictationAsk,
    type DictationChange,
    type DictationNotice,
    type DictationTarget,
    heard as dictationHeard,
    droppedFor,
    letGo,
    NO_DICTATION,
    noticeKept,
    stopped,
} from "./dictation";
import { withElementToken } from "./elements";
import { FirstReads } from "./firstReads";
import { focusIsIdle } from "./focus";
import { andLate } from "./foundLate";
import { membersOf, removalTarget, throughGroupTask } from "./groups";
import {
    type GuideHeld,
    type GuideProblem,
    NOTHING_HELD,
    readTaken,
    stepWithin,
    writeDone,
    writingStarted,
} from "./guide";
import { foldsShowing, type HighlightTarget } from "./highlights";
import { type IssueLink, type IssuesTarget, issueLink, withIssuePrompt } from "./issues";
import { forgetImages } from "./keptImages";
import { LinkShown } from "./linkShown";
import {
    type LinkAsk,
    type LinkedDraft,
    type LinkTake,
    linkArrived,
    linkEmptied,
    linkHome,
    linkStep,
    linkTaken,
    linkWhen,
    type NewLink,
} from "./links";
import { hostSaidLook, type Look, styleOf } from "./look";
import { type AppContext, contextsBack, contextsTaken, contextsWith, withAllowed } from "./mcpApps";
import type { OutsideScope } from "./outside";
import {
    foldsListed,
    foldsWithout,
    type PanelFolds,
    type PanelPart,
    partToggled,
    readPanelFolds,
} from "./panelFolds";
import {
    type Arrangement,
    nextArrangement as arrangementAfter,
    arrangementOf,
    besideCaller,
    besideFocused,
    focusedAlone,
    type OnScreen,
    opened,
    paneStepped,
    panesRead,
    panesWritten,
    splitToggled,
    withoutSessions,
} from "./panes";
import {
    type AnswerGoing,
    type AnswersGoing,
    answerHeld,
    answersAfter,
    answersWaiting,
    askedRead,
    eventsWaiting,
    goingAfterRead,
    goingStands,
    type HalfAnswers,
    type PlanRevision,
    revisionPending,
    revisionsAfter,
} from "./pending";
import {
    choicesAlong,
    goesAlong,
    NEW_TAB,
    type NewChoices,
    type NewPlace,
    type NewStarted,
    placeKey,
    placeShown,
    placesListed,
    withChoices,
    wordsAt,
} from "./phoneNew";
import { type PromptBox, promptBox } from "./promptBox";
import {
    hookHeard,
    hooksAnswered,
    hooksDoubted,
    missesOutput,
    movedOn,
    NO_HOOKS,
    type TaskHooks,
    wentPast,
    withoutDone,
} from "./publishHooks";
import { pullNewsHeard } from "./pullFixes";
import { pullsOf, withMessage } from "./pulls";
import { doneShownFor, type Removed, removedIds, removedSaid } from "./putAway";
import type { Asking } from "./questions";
import {
    changesHeard,
    editsQueued,
    oneMoreHeard,
    type QueueEdits,
    queueEditChanged,
    queuesAnswered,
    withQueueEdit,
} from "./queue";
import { type Dismissed, readDismissals, readDismissed } from "./rateLimit";
import type { Browsing } from "./recall";
import type { RemovalWording } from "./removal";
import { type ReviewComment, withComment, withCommentsBack } from "./review";
import {
    draftEmpty,
    draftKey,
    emptyDraft,
    FIRST_VIEW,
    type PullLink,
    draftProject as projectOfDraft,
    type ReviewDraft,
    type ReviewView,
} from "./reviewing";
import { NEVER_STORED } from "./rowNumbers";
import { type ScheduleAsk, whyPaused } from "./schedules";
import { type ScrollSpot, withoutPlaces } from "./scrollSpot";
import type { PhoneSearch } from "./searching";
import { type Draft, joined, NO_DRAFT, putBack, withDraft } from "./sending";
import type { SettingsTab } from "./settingsMenu";
import { heard, readFrom, type SetupSeen } from "./setup";
import {
    type SideChats,
    sideAnswered,
    sideAsked,
    sideDrafted,
    sideKeepable,
    sideKeeping,
    sideOpened,
    sideRefused,
    sideTurnsSaid,
} from "./side";
import { foldedWhenSnoozed, snoozedShownFor } from "./snooze";
import { answersInOrder, NOTHING_PUT_ASIDE, type StylesheetPutAside } from "./stylesheet";
import { atWork, type SubAgent, subAgentsIn } from "./subagents";
import { type Tidying, tidyingListed, tidyingWithout } from "./tidying";
import { type TitleDraft, titleDraft, titlesSaved } from "./titles";
import {
    applySessionEvent,
    findSession,
    findSessionHome,
    foldedWhenEmptied,
    mayHaveEdited,
    stillListed,
    taskIdOf,
    toggledId,
    unfoldedFor,
    withId,
    withoutIds,
    withoutSession,
    withRead,
    withSession,
} from "./tree";
import { turnsBegan } from "./turns";
import { type RunningTokens, runningCount, withTurnTokens } from "./turnTokens";
import { unlessSame } from "./unchanged";
import type { Source } from "./useChanges";
import type { WatchAsk } from "./watches";
import { poppedOut, windowClosed } from "./windows";
import { wordsFor } from "./wording";

/** What can be shown over the window, from the menu bar or a shortcut, and closed again. */
export type Banner = "about" | "shortcuts";

/** What is being done to a task's stack until it is done. */
export type StackChange = "starting" | "stopping";

/** A task the core is asked about: its repository and name, and the id what is kept of it goes by. */
export interface TaskTarget {
    project: string;
    task: string;
    taskId: number;
}

/**
 * The repository whose pull requests the centre shows in place of a session, and the session
 * they replaced, to go back to; `null` for none, or once that session is gone.
 */
export interface Reviewing {
    project: string;
    back: number | null;
}

/** A session the user asked to take back, and to before which message: `null` to be chosen. */
export interface Rewinding {
    sessionId: number;
    message: number | null;
}

/** What the phone screens show of a session beside its conversation. */
export interface PhoneShows {
    tab: "talk" | "changes";
    /** The file open over the conversation, whichever tab is under it. */
    file: FileShown | null;
    /** Where each file was left, by its source and path. */
    left: Record<string, { top: number; left: number }>;
    /** Whose changes a group's task shows, one repository at a time; `null` for the first. */
    repository: string | null;
    /** The view or the app that fills the screen, by its id (`fullView.ts`); `null` for none. */
    view: string | null;
}

/** A changed file open on the phone screens, and the line of it picked for a comment. */
export interface FileShown {
    /** Whose comments they are: the task's, or the member's of a group's task. */
    taskId: number;
    source: Source;
    path: string;
    /** The line picked for a comment, by its place and what it reads; `null` for none. */
    at: { line: number; side: "new" | "old"; code: string } | null;
}

/** What is shown of a session nobody chose anything for: one object, so that a read makes none. */
export const CONVERSATION_SHOWN: PhoneShows = {
    tab: "talk",
    file: null,
    left: {},
    repository: null,
    view: null,
};

interface State {
    projects: Project[];
    /** `loading` until the first read finished; an error message if it failed. */
    load: "loading" | "ready" | { error: string };
    /**
     * The session that has the focus: what acts on "the open session" (shortcuts, the task
     * panel, the Browser pane, Allow and Deny) acts on it. Always one of `panes`, and `null`
     * exactly when `panes` is empty.
     */
    selectedSessionId: number | null;
    /**
     * The sessions on screen in the centre, in order, `MOST_PANES` at most, each in one pane
     * only: one alone, or several side by side (`panes.ts`). Empty whenever the centre shows
     * something else, such as the new-task view or pull requests. In memory only.
     */
    panes: number[];
    /** How several panes are arranged, the user's choice, kept on this machine. */
    arrangement: Arrangement;
    /**
     * Whether one session shows at a time, as on the phone screens: `panes` then hold the focused
     * one alone, whatever would put another beside it. What is on screen counts as read.
     */
    onePane: boolean;
    /** Shows one session at a time, or lets others stand beside it again. */
    showOnePane(one: boolean): void;
    /**
     * Whether a narrow browser elsewhere shows the full window in place of the phone screens
     * (`phoneScreens.ts`): the user's choice, kept in that browser.
     */
    fullWindow: boolean;
    showFullWindow(full: boolean): void;
    /**
     * How the link to the Mac stands (`linkShown.ts`), the one thing the phone screens go by to say
     * that it cannot be reached and to turn off what needs it. Always up in the app's own windows.
     */
    link: LinkStanding;
    /** Tries the link at once, however long it would wait. */
    retryLink(): void;
    /** The phone screens' tab, by its id (`phone/tabs.tsx`); `null` until one was chosen. */
    phoneTab: string | null;
    showPhoneTab(tab: string): void;
    /**
     * Where the phone screens' New starts something (`phoneNew.ts`); `null` until it was chosen.
     * Read it with `placeShown`, as what it names may be gone.
     */
    phoneNew: NewPlace | null;
    /**
     * Shows New for `place`, whatever is on screen. The words typed there go along, unless they are to
     * `stay` at the place they were typed for.
     */
    showPhoneNew(place: NewPlace, words?: "stay"): void;
    /** What is chosen in New by place, as `placeKey` calls it; nothing where all is left open. */
    newChoices: Record<string, NewChoices>;
    chooseNew(place: NewPlace, change: Partial<NewChoices>): void;
    /** What New holds for a session in a task and has not sent, by the task's id; in memory. */
    newSessionDrafts: Record<number, Draft>;
    /** Changes what New's box holds for `place`. */
    editNewWords(place: NewPlace, change: Partial<Draft>): void;
    /** What New has to say of the last start at each place, as `placeKey` calls it. */
    newStarted: Record<string, NewStarted>;
    noteStarted(place: NewPlace, started: NewStarted | null): void;
    /** What the phone screens' Search found last, and what it is on its way to; in memory. */
    phoneSearch: PhoneSearch;
    setPhoneSearch(change: Partial<PhoneSearch>): void;
    /**
     * The sessions popped out of the main window into windows of their own (`windows.ts`), in
     * memory only. A session is in one place at a time: none of these is in `panes`, and
     * choosing one brings its window forward. Empty in a session's own window.
     */
    windowed: number[];
    /**
     * The session this window is for, when it is a session's own window (`SessionWindow`):
     * `panes` hold that session alone for as long as the window lasts, and the window closes
     * when it leaves them (`leaving`). `null` in the main window.
     */
    windowOf: number | null;
    /** The repository preselected on the new-task screen, shown when no session is selected. */
    draftProject: string | null;
    /**
     * What each session's message box holds and has not sent, by the session's id. Only in
     * memory: it lasts as long as the window, and nothing typed and unsent is written anywhere,
     * but for what the phone app keeps on the phone, encrypted (`keepDrafts.ts`).
     */
    drafts: Record<number, Draft>;
    /** Plans the user chose to discuss, tied to their exact pending requests, in memory only. */
    planRevisions: Record<number, PlanRevision>;
    /**
     * The answers half given to questions (`QuestionPrompt`), by session and by the request they
     * answer: chosen, typed or skipped, and not sent. In memory only. One goes once its request
     * no longer waits, however it was answered, and with its session, as its draft does.
     */
    halfAnswers: HalfAnswers;
    /** Keeps where the user is among the questions of `requestId` in session `sessionId`. */
    holdAnswer(sessionId: number, requestId: string, asking: Asking): void;
    /**
     * The requests whose answer was sent and is not known to have reached the Mac, or whether it
     * was refused there, by session: until what the session asks was read again, which has them no
     * more or has them wait still.
     */
    lostAnswers: Record<number, string[]>;
    /**
     * The answers sent from here in a browser elsewhere whose request is not known to be settled,
     * by session and by the request. Kept here and not where the request is drawn, so that it
     * takes no second press wherever that is, also after leaving the conversation and coming back.
     */
    answersGoing: AnswersGoing;
    /** Notes that `pressed` was pressed on request `requestId` of session `sessionId`. */
    answerGoes(sessionId: number, requestId: string, pressed: AnswerGoing["pressed"]): void;
    /** Notes how such an answer stands, or with `null` that its request can be pressed again. */
    answerStands(sessionId: number, requestId: string, is: AnswerGoing["is"] | null): void;
    /** Notes that no answer came to the one sent to request `requestId`, and has it looked up. */
    answerLost(api: Api, sessionId: number, requestId: string): void;
    /**
     * Forgets what was read of session `sessionId` and reads it again, once the link is up:
     * something was sent to it, and is done or not.
     */
    doubtSession(api: Api, sessionId: number): void;
    /**
     * What each session's Compact now line (`ContextCard`) holds and has not sent, by the
     * session's id: what to keep when compacting. In memory only, and forgotten with the
     * session, as its draft is.
     */
    compactKeeps: Record<number, string>;
    /** Changes what session `sessionId`'s Compact now line holds; an empty one is not kept. */
    editCompactKeep(sessionId: number, text: string): void;
    /** Opens the composer for feedback on this pending plan without changing its draft. */
    proposePlanChanges(sessionId: number, requestId: string): void;
    /** Keeps a pending plan's revision intent, or clears it on cancellation or delivery. */
    setPlanRevision(sessionId: number, revision: PlanRevision | null): void;
    /** Changes what the message box of session `sessionId` holds. */
    editDraft(sessionId: number, change: Partial<Draft>): void;
    /**
     * Puts a message that could not be sent back in its session's box, wherever the user is by
     * then, unless something else was written there meanwhile, which is theirs to keep.
     */
    putDraftBack(sessionId: number, unsent: Draft): void;
    /**
     * Where going through the messages sent with ↑ and ↓ stands in each session's message box.
     * It holds what was typed before the first ↑, which is not in `drafts` while a sent message
     * is in the box, so it is kept here, where opening another session does not lose it.
     */
    recalls: Record<number, Browsing>;
    /** Notes where going through the messages sent stands in session `sessionId`, or that it ended. */
    noteRecall(sessionId: number, browsing: Browsing | null): void;
    /**
     * Each session's side chat (`/btw`, ⌘;): questions about it answered beside its conversation,
     * never in it (`side.ts`). In memory only: closing the pane throws a chat away, and it is
     * forgotten with its session, as its draft is.
     */
    sideChats: SideChats;
    /** Opens session `sessionId`'s side chat, keeping one already open as it is. */
    openSide(sessionId: number): void;
    /** Changes what the box of session `sessionId`'s side chat holds. */
    editSideDraft(sessionId: number, draft: string): void;
    /**
     * Asks `question` in session `sessionId`'s side chat, opening it if it is not: one question
     * at a time, its answer taken only by the chat it was asked in, still open.
     */
    askSide(api: Api, sessionId: number, question: string): Promise<void>;
    /**
     * Keeps session `sessionId`'s side chat as a fork, as Fork does with the conversation and
     * the side chat after it, opens the fork, and closes the side chat. Once: pressed again while
     * it keeps, it makes no second fork.
     */
    keepSide(api: Api, sessionId: number): Promise<void>;
    /**
     * Closes session `sessionId`'s side chat, throwing away what it holds, and stops the question
     * it asks, if any: work nobody sees any more does not run on.
     */
    closeSide(api: Api, sessionId: number): void;
    /**
     * What apps shown in each session's conversation left for the agent, to go with the user's
     * next message there (`ui/update-model-context`). In memory only, and forgotten with the
     * session, as its draft is.
     */
    appContexts: Record<number, AppContext[]>;
    /** Keeps what the app of call `toolUseId` left for session `sessionId`'s agent; `null` takes it away. */
    keepAppContext(sessionId: number, toolUseId: string, context: AppContext | null): void;
    /** What apps left for session `sessionId`'s agent, which goes with a message now: it is let go. */
    takeAppContexts(sessionId: number): AppContext[];
    /** Puts back what apps left for session `sessionId`, when the message it went with was not sent. */
    putAppContextsBack(sessionId: number, contexts: AppContext[]): void;
    /**
     * The yes the user gave to show apps that reach the network, by `consentKey`: a server and
     * what its app reaches; and, where the page cannot keep them off it, to show any app or view,
     * a view by `viewKey`. In memory only, so that it lasts in the app's own window until Swarmed
     * quits, and in a page elsewhere until that is loaded again.
     */
    appsAllowed: string[];
    /** Remembers the yes to show what goes by `key`, for as long as `appsAllowed` lasts. */
    allowApps(key: string): void;
    /**
     * Where each transcript was left, by `scrollKey`: a session's, and a sub-agent's under its
     * session. In memory only, and forgotten with the session, as its draft is.
     */
    scrolls: Record<string, ScrollSpot>;
    /** Keeps where a transcript was left, if its session is still there to come back to. */
    keepScroll(sessionId: number, key: string, spot: ScrollSpot): void;
    /**
     * How many times the user asked each transcript, by `scrollKey`, to go to its latest
     * message from outside it: by sending from its session's box, or by answering one of its
     * requests (`answerRequest`). Its transcript goes there when the count changes
     * (`useScrollSpot`). In memory only, and forgotten with the session, as its draft is.
     */
    latestAsked: Record<string, number>;
    /** Asks the transcript at `place` to go to its latest message and follow what arrives. */
    askLatest(place: string): void;
    /**
     * The sessions whose header shows everyone working for them as a tree. Every other one folds
     * them into one line that counts them, which is how a session starts. In memory only, and
     * forgotten with the session, as its draft is.
     */
    workersShown: number[];
    /** Unfolds the tree of those working for session `sessionId`, or folds it again. */
    toggleWorkersShown(sessionId: number): void;
    /**
     * The posted messages each transcript shows whole, by `scrollKey` and then by the message's
     * item key: every other one shows its first three lines (`MessageFold`). The keys count the
     * window's own list of events, so a reload, which reads that list again, forgets them all.
     * In memory only, and forgotten with the session, as its draft is.
     */
    openMessages: Record<string, number[]>;
    /** Shows message `key` of the transcript at `place` whole, or folds it again. */
    toggleMessage(place: string, key: number): void;
    /** What the new-task box holds and has not sent, per repository by its name; in memory too. */
    newTaskDrafts: Record<string, Draft>;
    /** Changes what the new-task box holds for repository `project`. */
    editNewTaskDraft(project: string, change: Partial<Draft>): void;
    /** The issue the new task of each repository is for, by the repository's name; in memory. */
    newTaskIssues: Record<string, IssueLink>;
    /** Says which issue the new task of repository `project` is for; `null` for none. */
    linkIssue(project: string, link: IssueLink | null): void;
    /**
     * Starts a task on an issue, listed from `source`: the new-task view of its repository
     * opens with the issue's prompt in the box, for the user to read and send, and the task is
     * linked to the issue.
     */
    startFromIssue(
        project: string,
        issue: Pick<Issue, "number" | "key" | "title" | "url">,
        source: IssueSource,
    ): void;
    /**
     * The `swarmed://` links held beside the new-task box, by the box's name as
     * `newTaskDrafts` keeps it: placed in an empty box, or waiting beside what was typed
     * (`links.ts`). In memory only, and gone once that box's task is sent.
     */
    newTaskLinked: Record<string, LinkedDraft>;
    /** The box the last link filled and which link that was, for New task to follow. */
    linkLanded: { home: string; at: number } | null;
    /** Replaces what was typed in box `home` with the link beside it, adds it below, or dismisses it. */
    takeLink(home: string, how: LinkTake): void;
    /** A link to a place asked about before anything changes (`LinkDialog`); `null` for none. */
    linkAsk: LinkAsk | null;
    /** Asks about a link to a place, or withdraws the question with `null`. */
    askAboutLink(ask: LinkAsk | null): void;
    /**
     * The link that came while the user was busy, held unopened for them to show or dismiss
     * (`LinkHeld`, `linkWhen`): the newest, in the place of any older one. `null` for none.
     */
    linkHeld: LinkOpened | null;
    /** Lets the held link go, opening nothing. */
    dismissHeldLink(): void;
    /**
     * Whether what is on screen was last changed by a link, with no key or pointer pressed
     * since: then nothing that appears takes the keyboard by itself (New task's box, a pane's),
     * and the user clicks into what the link brought. The window's next key or press clears it.
     */
    linkMoved: boolean;
    /** Says a key or the pointer was pressed: what is on screen is the user's again. */
    noteUserInput(): void;
    /**
     * The repository whose pull requests the centre shows, in place of a session: while set,
     * no session is selected. In memory only.
     */
    reviewing: Reviewing | null;
    /** Shows a repository's pull requests in the centre, in place of what is there. */
    showReviews(project: string): void;
    /** Goes back from the pull requests to the session they replaced, if it is still there. */
    reviewBack(api: Api): Promise<void>;
    /** How each repository's pull requests were left, by its name, to come back to; in memory. */
    reviewViews: Record<string, ReviewView>;
    /** Changes how a repository's pull requests are shown. */
    setReviewView(project: string, change: Partial<ReviewView>): void;
    /**
     * The user's reviews of pull requests not sent yet, by `draftKey`: in memory only, never on
     * disk, so leaving the view loses nothing and closing the window keeps nothing.
     */
    reviewDrafts: Record<string, ReviewDraft>;
    /** Changes a pull request's draft, begun on `head` if there is none; an empty one goes. */
    editReviewDraft(key: string, head: string, edit: (draft: ReviewDraft) => ReviewDraft): void;
    /** Drops a pull request's draft. */
    clearReviewDraft(key: string): void;
    /**
     * Each pull request's guide as the window holds it, by `draftKey`: the one kept, and
     * whether one is being written. In memory only; the core keeps the guide itself.
     */
    guides: Record<string, GuideHeld>;
    /** Reads the guide kept for a pull request, unless one is written meanwhile. */
    readGuide(api: Api, project: string, number: number): Promise<void>;
    /**
     * Has a guide written for a pull request, in place of the one kept once it is, and starts
     * it at its first step. What was kept stays shown meanwhile; a refusal is held in its words.
     */
    writeGuide(api: Api, project: string, number: number): Promise<void>;
    /** The step each pull request's guide is at, by `draftKey`; the first if none. In memory. */
    guideAt: Record<string, number>;
    /** Goes `by` steps on in a pull request's guide of `count` steps, stopping at its ends. */
    stepGuide(key: string, by: number, count: number): void;
    /**
     * Puts `message` into the box of a new chat, after what is typed there, and shows it, for
     * the user to read and send: nothing is sent by itself.
     */
    startChatWith(message: string): void;
    /** The pull request the new task of each repository is for, by the repository's name. */
    newTaskPulls: Record<string, PullLink>;
    /** Says which pull request the new task of repository `project` is for; `null` for none. */
    linkPull(project: string, link: PullLink | null): void;
    /**
     * Starts a task on a pull request: the new-task view of its repository opens with the
     * message about it in the box, for the user to read and send, and the task is made on its
     * branch.
     */
    startFromPull(project: string, link: PullLink): void;
    /** The repository whose issues are listed, and the issue picked there first. */
    issuesOf: IssuesTarget | null;
    /** Opens a repository's issues; `null` puts them away. */
    showIssues(target: IssuesTarget | null): void;
    /** The repository whose Claude Code memories are shown. */
    memoriesOf: string | null;
    /** Shows what Claude Code keeps in its memory for a repository; `null` puts it away. */
    showMemories(project: string | null): void;
    /**
     * Whose conversations started outside Swarmed are listed, to take one in: a repository's, or
     * every one on this machine.
     */
    outsideOf: OutsideScope | null;
    /** Lists the conversations started outside Swarmed of `scope`; `null` puts them away. */
    showOutside(scope: OutsideScope | null): void;
    /** The events of every session whose transcript has been opened. */
    events: Record<number, AgentEvent[]>;
    /**
     * How far the read of each transcript in `events` went, by event id (`SessionHistory.upto`):
     * an event heard later with an id up to there, the transcript holds already (`heldAlready`).
     * It goes with the transcript.
     */
    historyUpto: Record<number, number>;
    /**
     * What sessions still wait on, of which a card says so without the conversation around it
     * (`followAsked`): the events `eventsWaiting` picks, and how far their read went. A part of a
     * history, it never passes for the whole one, and so stands apart from `events`.
     */
    asked: Record<number, SessionHistory>;
    /** Per task id, a count that goes up whenever its agents may have changed files. */
    edits: Record<number, number>;
    /**
     * The stacks being started or stopped, by task id, until that is done. Kept per task, so
     * that it shows on that task alone, and still does when it is opened again meanwhile.
     */
    stackChanges: Record<number, StackChange>;
    /** Notes that the stack of task `taskId` is being started or stopped, or that it is done. */
    noteStackChange(taskId: number, change: StackChange | null): void;
    /**
     * What each task's commit message box holds and has not committed, by the task's id. Only
     * in memory, as the message box's drafts are.
     */
    commitDrafts: Record<number, string>;
    editCommitDraft(taskId: number, message: string): void;
    /**
     * Commits what a task changed, under what its commit message box holds, or pushes its
     * branch, noted in `publishing` meanwhile; `pastHook` goes past the repository's hook. The
     * message leaves the box only once it is committed: held by the hook, or refused, it stays
     * to try again with.
     */
    publish(api: Api, target: TaskTarget, act: PublishHook, pastHook: boolean): Promise<void>;
    /**
     * Each task's `commit` and `push` hooks under way and the last that ended, by the task's id
     * (`publishHooks.ts`), as this window heard of them and the core answered, and whether it
     * was asked. In memory only: what a hook prints may be secret.
     */
    publishHooks: Record<number, TaskHooks>;
    /** Asks the core for a task's runs, as a window opened meanwhile needs. */
    readPublishHooks(api: Api, target: TaskTarget): Promise<void>;
    /**
     * What is left to publish of a task was read, asked for at `asked`: a run that held what is
     * done by now is forgotten (`withoutDone`).
     */
    noteUnpublished(taskId: number, left: Unpublished, asked: number): void;
    /**
     * The file each task's Files tab shows in place of its list, by the task's id: kept here, as
     * the tab is drawn only while chosen, so going to Changes and back finds the file still
     * shown, the comments on it beside the diff's. Only in memory.
     */
    fileShown: Record<number, string>;
    /** Shows a file of task `taskId` in its Files tab; `null` shows the list again. */
    showFile(taskId: number, path: string | null): void;
    /**
     * The turn the Changes tab shows of each session, by the session's id: the number of the
     * message that began it. None for a session whose task's whole changes are shown. Kept here
     * so that going to a turn of another task's session (a line's author) shows it once the
     * panel moves there. In memory only, and forgotten with the session, as its draft is.
     */
    turnShown: Record<number, number>;
    /** Shows the turn of `sessionId` begun by message `message`; `null` shows the whole task. */
    showTurn(sessionId: number, message: number | null): void;
    /**
     * What the phone screens show of each session beside its conversation, by the session's id; one
     * with no entry shows `CONVERSATION_SHOWN`. Kept here, so that a turn of the phone, or going to
     * the full window and back, finds the same tab, file and picked line. In memory only.
     */
    phoneShows: Record<number, PhoneShows>;
    /** Changes what the phone screens show of `sessionId`; what `change` leaves out stays. */
    showOnPhone(sessionId: number, change: Partial<PhoneShows>): void;
    /**
     * The sub-agents each session's agent has started and not yet seen done, as far as this
     * window has heard; which are at work is `working` in `subagents.ts`.
     */
    subAgents: Record<number, SubAgent[]>;
    /**
     * The sub-agent whose own conversation is on screen in place of its session's, if any. One
     * for the whole window, not one per pane: opening a sub-agent in one pane closes the one
     * shown in another.
     */
    subView: { sessionId: number; id: string } | null;
    /** Shows what a sub-agent of a session says and does, in place of the session itself. */
    openSub(api: Api, sessionId: number, id: string): Promise<void>;
    /** Goes back from a sub-agent to its session. */
    closeSub(): void;
    /** When each session's running turn began, as seen from this window. */
    turnBegan: Record<number, number>;
    /**
     * The tokens each running turn has used so far, by the transcript it shows in
     * (`scrollKey`): a session's own, and each sub-agent's under its session. Published as they
     * change and never stored, so only what this window has heard.
     */
    turnTokens: Record<string, RunningTokens>;
    /**
     * Goes up each time an agent reports something it left running starting or ending, or a
     * background action's run starts or ends.
     */
    backgroundHeard: number;
    /**
     * The last figures of each account of each agent with a reader, by `usageKey`: the agent's
     * id for its main account, `agent/name` for another. Figures never cross accounts or
     * providers. `null` until the initial read, which asks no reader for new figures.
     */
    accountUsages: Record<string, AccountUsage> | null;
    /**
     * The latest line a hook or an installer printed, by what it was printed for
     * (`hookKey`): a task being made or removed, or an agent being installed. Kept apart, so
     * that two at once do not share one line.
     */
    hookLines: Record<string, string>;
    /** Forgets the line kept under `key`, for something that starts printing anew. */
    forgetHookLine(key: string): void;
    /**
     * What each task's setup printed and where it stands, by the task's id, as this window
     * heard it and read it from the setup's log. Kept here, so that opening another session and
     * coming back loses nothing.
     */
    setups: Record<number, SetupSeen>;
    /**
     * The clean-up under way, or the last one, as the core said it (`laterRun`). Kept here,
     * since it goes on after the dialog that asked for it, and the settings, are closed.
     */
    cleaning: CleanupRun | null;
    /** Reads how the clean-up stands, as settings opened meanwhile need. */
    readCleaning(api: Api): Promise<void>;
    /**
     * Asks for a clean-up and follows it to its end, whatever is shown meanwhile: the tasks it
     * removed are forgotten as Remove… forgets them, and a clean-up refused is said as one
     * that did not go ahead. How it goes is heard as `cleanup` events.
     */
    cleanUp(api: Api, ask: CleanupAsk): Promise<void>;
    /** Reads the end of a task's setup log into `setups`; `began` names the run under way, if any. */
    readSetupLog(api: Api, target: TaskTarget, began: number | null): Promise<void>;
    /**
     * The task each repository's new-task view is making, by the repository's name, until it is
     * written down and its first session opened: `NAMING` while a model names it.
     */
    creating: Record<string, string>;
    /** Notes the task a repository's new-task view is making, or with `null` that it is made. */
    noteCreating(project: string, name: string | null): void;
    /** The last thing that went wrong when acting on a session, shown until dismissed. */
    problem: string | null;
    /**
     * The usage notice as it was last dismissed for each account, by name (`MAIN_ACCOUNT` for
     * the main one), kept on this machine: it stays away in every session on that account until
     * a higher level, or until its window resets. One account's leaves the others' alone.
     */
    usageDismissed: Record<string, Dismissed>;
    dismissUsage(account: string | null, dismissed: Dismissed): void;
    refresh(api: Api): Promise<void>;
    /**
     * Focuses a session and loads its transcript if it has not been opened yet: one already in
     * a pane keeps its place, any other takes the focused pane's.
     */
    open(api: Api, sessionId: number): Promise<void>;
    /**
     * Reads into `asked` what session `sessionId` still waits on, without opening it, so that it
     * stays unread, and has it follow the session's events from then on. A read that fails is told
     * to whoever asked alone.
     */
    followAsked(api: Api, sessionId: number): Promise<void>;
    /**
     * Opens a session beside the focused one, after it, and focuses it: in its place when
     * there is no room, and as `open` does when nothing is on screen.
     */
    openBeside(api: Api, sessionId: number): Promise<void>;
    /** Gives the focus to the pane of session `sessionId`, if it is in one. */
    focusPane(sessionId: number): void;
    /**
     * Turns split view over: several panes become the focused one alone, and one gets session
     * `next` beside it, with the focus left where it was. `null` changes nothing.
     */
    toggleSplit(api: Api, next: number | null): Promise<void>;
    /** Arranges the panes as `arrangement`, and remembers it on this machine. */
    arrange(arrangement: Arrangement): void;
    /**
     * Arranges the panes the next way (`nextArrangement` in `panes.ts`), while the centre is
     * split. With one pane or none it changes nothing: the arrangement kept is the one the user
     * last saw.
     */
    nextArrangement(): void;
    /** Focuses the pane after the focused one, or before it, going round. */
    stepPane(by: 1 | -1): void;
    /**
     * Takes session `sessionId` out of the split, open as it was: its pane goes, and a focus
     * it had passes to a neighbour. Not the last pane, which has no split to leave.
     */
    takeOutOfSplit(sessionId: number): void;
    /**
     * Shows session `sessionId` after the pane of `caller`, whose agent asked to: only if the
     * caller is on screen, there is room, and the session is in the tree. The focus stays.
     */
    placeBeside(api: Api, caller: number, sessionId: number): Promise<void>;
    /**
     * Pops session `sessionId` out of the main window into a window of its own, its draft with
     * it: out of whichever pane held it, as a session going is, though it is not gone.
     */
    popOut(api: Api, sessionId: number): Promise<void>;
    /**
     * Puts the session of this window, a session's own, back into the main window's focused
     * pane, its draft with it, and closes this window.
     */
    dockBack(api: Api): Promise<void>;
    /** Shows the new-task screen, for `project` if one is given. */
    startNew(project?: string): void;
    apply(event: SessionEvent): void;
    /** Changes a session's model and supervision. */
    configure(api: Api, sessionId: number, settings: SessionSettings): Promise<void>;
    /** Puts a session that has not begun on another agent. */
    setAgent(api: Api, sessionId: number, agent: string): Promise<void>;
    /** The user's preferences; `null` until they are read. */
    settings: Settings | null;
    /** Whether the task panel on the right is shown. */
    panelOpen: boolean;
    togglePanel(): void;
    /**
     * The tasks whose Browser pane is shown beside their sessions' conversations, each with its
     * own Chrome. Kept per task, so that going to another task's session neither opens its pane
     * nor starts its Chrome.
     */
    browserOpen: number[];
    /** Shows task `task`'s Browser pane, or hides it; `open` says which, else it is turned over. */
    toggleBrowser(task: number, open?: boolean): void;
    /** A tab an agent asked to show (`show_browser`), for the pane of its task to go to. */
    browserAsked: BrowserAsked | null;
    /** Opens the pane on what an agent asked to show, or forgets it once gone to (`null`). */
    askBrowser(asked: BrowserAsked | null): void;
    /**
     * The tasks whose Device pane, their Android emulator drawn live, is shown beside their
     * sessions' conversations. Kept per task, as `browserOpen` is, and on this machine: going to
     * another task's session neither opens its pane nor starts its emulator.
     */
    devicePaneOpen: number[];
    /** Shows task `task`'s Device pane, or hides it; `open` says which, else it is turned over. */
    toggleDevicePane(task: number, open?: boolean): void;
    /**
     * The tasks' devices started from this window that the tree does not show yet, by task id
     * (`devices.ts`): drawn booting in the header and the sidebar meanwhile. In memory only; one
     * goes once a tree read shows its device, once its start ends, booted or refused, and with
     * its task.
     */
    devicesStarting: DevicesStarting;
    /**
     * Starts task `taskId`'s device on `platform`, or brings the simulator's window forward,
     * drawn booting from the press until the tree shows it; why it was refused is said, unless
     * it was stopped from here meanwhile (`stopDevice`). A second press while one is awaited
     * asks nothing more: the core would wait on the first.
     */
    openDevice(api: Api, taskId: number, platform: DevicePlatform): Promise<void>;
    /**
     * Stops task `taskId`'s device on `platform`, even while it is made; a start from here that
     * is then refused for it says nothing, as the user asked for that. Why not is said.
     */
    stopDevice(api: Api, taskId: number, platform: DevicePlatform): Promise<void>;
    /** Changes some of the user's preferences and keeps the rest. */
    changeSettings(api: Api, change: Partial<Settings>): Promise<void>;
    /** The user's configuration of the terminal, once read. */
    terminalConfig: TerminalConfig | null;
    /** Has the core check `text` as the terminal's configuration and keep it; resolves to what is wrong with it, or to nothing. */
    saveTerminalConfig(api: Api, text: string): Promise<string | null>;
    /**
     * Has the core check `prefix` as the branch prefix and keep it. Resolves to what is wrong
     * with it, or to nothing once it is kept, as the core wrote it down.
     */
    saveBranchPrefix(api: Api, prefix: string): Promise<string | null>;
    /** The user's custom layout, once read; drawn when the settings choose it. */
    customLayout: CustomLayout | null;
    /** Whether that was read: there may be none. */
    layoutRead: boolean;
    /**
     * The look that the phone app kept of the host, until the host has said all of it: `look.ts` says
     * which of the two is drawn. Never among the settings, which are written back as they are.
     */
    look: Look | null;
    /**
     * Has the core check `text` as the custom layout and keep it. Resolves to what is wrong
     * with it, or to nothing once it is kept and drawn.
     */
    saveCustomLayout(api: Api, text: string): Promise<string | null>;
    /** The user's own stylesheet, once read: what the window applies, and what its file holds. */
    stylesheet: Stylesheet | null;
    /**
     * Has the core write `text` as the user's stylesheet and apply it: saved in Settings, it is
     * theirs. Resolves to what went wrong, or to nothing.
     */
    saveStylesheet(api: Api, text: string): Promise<string | null>;
    /** Applies `text`, the stylesheet's file as the user was shown it when told it changed. */
    acceptStylesheet(api: Api, text: string): Promise<string | null>;
    /** Turns the user's stylesheet on or off, as its setting, and reads it again. */
    useStylesheet(api: Api, on: boolean): Promise<void>;
    /** Takes back the stylesheet this run left out, or leaves it out with `true`. */
    leaveStylesheetOut(api: Api, leftOut: boolean): Promise<void>;
    /** What of the stylesheet's notices the user put aside. In memory only. */
    stylesheetAside: StylesheetPutAside;
    putStylesheetAside(aside: Partial<StylesheetPutAside>): void;
    /** The ids of the repositories whose tasks are folded away in the sidebar. */
    folded: number[];
    toggleFolded(projectId: number): void;
    /** The ids of the tasks whose sessions are folded away in the sidebar. */
    foldedTasks: number[];
    toggleTaskFolded(taskId: number): void;
    /**
     * The ids of the repositories whose Done group, of the tasks put away, is unfolded in the
     * sidebar. Folded until the user unfolds it, or opens a session of a task in it.
     */
    doneShown: number[];
    toggleDoneShown(projectId: number): void;
    /**
     * The time the snoozes are looked at, in milliseconds since 1970: a session snoozed until
     * later is out of the sidebar's list and the inbox, and counts as idle and read. Set as the
     * tree is read and by the wake timer (`useSnoozeWakes`), so that a session wakes on time
     * with nothing asked of the core.
     */
    snoozeNow: number;
    /** Looks at the snoozes again, now: a session whose time came wakes, and its task unfolds. */
    wakeDue(): void;
    /**
     * The ids of the tasks whose Snoozed fold is unfolded in the sidebar. Folded until the user
     * unfolds it, or opens a snoozed session of the task. In memory only.
     */
    snoozedShown: number[];
    toggleSnoozedShown(taskId: number): void;
    /** The session the snooze dialog is open for, if any. */
    snoozing: number | null;
    /** Opens the snooze dialog for a session; `null` puts it away. */
    askToSnooze(sessionId: number | null): void;
    /** What the phone screens' sheet of what can be done with a session is open for, if anything. */
    tidying: Tidying | null;
    /** Opens that sheet; `null` puts it away. */
    askToTidy(tidying: Tidying | null): void;
    /**
     * Puts a task away and reads the tree again. What went wrong on the way, a `stop` that
     * failed say, is said; a refusal is thrown, for whoever asked to say.
     */
    putAway(api: Api, project: string, task: string, closeWorkers: boolean): Promise<void>;
    /**
     * Brings a task that was put away back to the others, and reads the tree again. Resolves to
     * whether that was found out late, its answer lost: nothing is to be started in it then.
     */
    bringBack(api: Api, project: string, task: string): Promise<boolean>;
    /** Whether the status line under the message box is shown, or folded away, with one pane. */
    statusOpen: boolean;
    /**
     * Whether the status lines are shown while the centre is split; hidden by default, to save
     * room (`statusShown` in `panes.ts`). Kept on this machine, apart from `statusOpen`.
     */
    statusInSplit: boolean;
    /** Shows or hides the status lines: `statusInSplit` while split, `statusOpen` otherwise. */
    toggleStatus(): void;
    /** The sessions whose terminal is shown in place of their message box. */
    terminalsOpen: number[];
    /** Shows session `sessionId`'s terminal in place of its message box, or hides it. */
    toggleTerminal(sessionId: number): void;
    /**
     * Words of one of the agent's replies waiting to be quoted into a session's message box,
     * once that is on screen: the box puts the quote in at its caret.
     */
    quoteWaiting: { sessionId: number; text: string } | null;
    /** Quotes `words` into the message box of `sessionId`, which takes the terminal's place. */
    quoteReply(sessionId: number, words: string): void;
    /** The words waiting to be quoted into session `sessionId`'s box, once: `null` if none. */
    takeQuote(sessionId: number): string | null;
    /**
     * A saved prompt waiting to go into a message box (`promptBox`), once that box is drawn:
     * after what is typed there, never sent.
     */
    promptWaiting: { into: PromptBox; text: string } | null;
    /**
     * Puts `text` into the message box on screen (`promptBox`), the focused session's, which
     * takes its terminal's place, or New task's; nothing when none is on screen.
     */
    putPrompt(text: string): void;
    /** The prompt waiting to go into box `into`, once: `null` if none. */
    takePrompt(into: PromptBox): string | null;
    /**
     * Whether voice input can listen on this Mac (`dictationAvailable`), read once with the
     * settings as the window starts, so that a message box draws its microphone from the first;
     * `null` until it is read.
     */
    dictationAvailable: boolean | null;
    /**
     * Voice input in this window (`dictation.ts`): the run going, in one message box, and a run
     * asked for while it ends. In memory only: what is heard lives in the drafts, as typed text.
     */
    dictation: Dictation;
    /** What the last run could not do, said under its box until another starts or it is dismissed. */
    dictationNotice: DictationNotice | null;
    /** A run the key held to talk asked for, waiting for the message box on screen to take it. */
    dictationAsked: { into: PromptBox; byHold: boolean } | null;
    /** Starts voice input as `ask` says: at once, or once a run still ending has ended. */
    dictate(api: Api, ask: DictationAsk): void;
    /**
     * Stops voice input in `target`'s box, or in any with `null`. `drop` also leaves unplaced
     * what it says from then on, for a draft sent or a box gone from the screen.
     */
    stopDictation(api: Api, target: DictationTarget | null, drop: boolean): void;
    /**
     * Stops what holding the key to talk started, as it is let go of, or once the window can no
     * longer hear it let go of; a run started by a click goes on.
     */
    letGoOfDictation(api: Api): void;
    /** Takes in what a run of voice input says: its words into its box's draft. */
    hearDictation(api: Api, event: DictationEvent): void;
    /** Notes where the caret of `target`'s box stands, for words heard after an edit. */
    noteDictationCaret(target: DictationTarget, at: number): void;
    /** Takes the notice under the box away. */
    dismissDictationNotice(): void;
    /**
     * Asks the message box on screen (`promptBox`) for a run, as holding the key to talk does:
     * a session's box takes its terminal's place. Nothing when no box is on screen.
     */
    askToDictate(byHold: boolean): void;
    /** The run asked for box `into`, once: `null` if none was. */
    takeDictationAsk(into: PromptBox): { byHold: boolean } | null;
    /**
     * A pick under way in the Browser pane: the page of `task` in Chrome's inspect mode, for an
     * element to point session `session`'s agent at. `null` while nothing is picked.
     */
    picking: { task: number; session: number } | null;
    notePicking(picking: { task: number; session: number } | null): void;
    /** Whether the shortcut asked for a pick, for the pane to start once it shows a tab. */
    pickAsked: boolean;
    askToPick(asked: boolean): void;
    /** The token of a picked element waiting to go into a session's message box, at its caret. */
    pickWaiting: { sessionId: number; text: string } | null;
    /**
     * Puts the token of an element picked for `sessionId` into its message box: at the caret if
     * the session is on screen, else at the end of its draft.
     */
    placePick(sessionId: number, token: string): void;
    /** The token waiting to go into session `sessionId`'s box, once: `null` if none. */
    takePick(sessionId: number): string | null;
    /** A command waiting to be typed into a session's terminal, once that is on screen. */
    terminalCommand: { sessionId: number; text: string } | null;
    /**
     * Shows the terminal and has `text` typed into the shell of `sessionId`. A Claude Code
     * shown there in its place makes way and keeps running: the command is run at once, where
     * the user sees it, never held back for whenever the shell is next shown.
     */
    runInTerminal(sessionId: number, text: string): void;
    /**
     * The background actions whose runs are being started, by session, a few seconds at most:
     * their buttons wait meanwhile, wherever they are drawn.
     */
    actionsStarting: Starting;
    /**
     * Starts a background action for `sessionId`, out of sight, marked as being started until
     * its press comes back, and says so if it failed at once (`runSaid`). What it printed is
     * never said: it is read in the task's Background list.
     */
    startAction(api: Api, sessionId: number, action: Action): Promise<void>;
    /**
     * The command, without its slash, that each session opened Claude Code on in its terminal,
     * shown there in place of the shell until it ends or the user goes back to the shell.
     */
    claudeTerminals: Record<number, string>;
    /** Shows the terminal with Claude Code opened on `command`'s screen in place of the shell. */
    openClaudeTerminal(sessionId: number, command: string): void;
    /** Shows the session's shell again, once its Claude Code has ended or is being ended. */
    leaveClaudeTerminal(sessionId: number): void;
    /**
     * The command waiting for the terminal of `sessionId`, which is then no longer waiting: so
     * however often it is asked for, it is typed once.
     */
    takeTerminalCommand(sessionId: number): string | null;
    /** Goes up whenever the user's actions were changed, so what shows them reads them again. */
    actionsChanged: number;
    noteActionsChanged(): void;
    /**
     * Goes up whenever a repository's secrets were changed, from here or by a secret kept in a
     * proposal's card, so what lists their names reads them again.
     */
    secretsChanged: number;
    noteSecretsChanged(): void;
    /**
     * Goes up whenever the lists of sites allowed and refused in the tasks' browsers were
     * changed, from Settings, a site's card or another Swarmed, so what shows them reads them
     * again.
     */
    browserSitesChanged: number;
    noteBrowserSitesChanged(): void;
    /**
     * Goes up whenever this Swarmed's core says a device was paired or revoked
     * (`paired_devices`): from Settings here, or by a browser elsewhere redeeming a code through
     * its server. So Remote access reads its list again. `swarmed device` on the command line
     * tells only its own process: a list open here shows its change the next time it is read.
     */
    pairedDevicesChanged: number;
    notePairedDevicesChanged(): void;
    /**
     * Goes up whenever the core says how remote access stands changed (`remote_access`): its
     * server started, stopped, or could not listen, such as on a port another program holds.
     * So Remote access reads it again.
     */
    remoteAccessChanged: number;
    noteRemoteAccessChanged(): void;
    /**
     * How the phone app's way in stands (`phoneRead`), read before Settings is opened, so that
     * nothing of it pops in there; `null` until it is read, and always in a paired browser.
     */
    phone: PhoneStatus | null;
    /**
     * The actions offered in each repository, by its name, as last read (`readActions`): those
     * for every repository, then its own. What the action bar shows and the palette lists, so
     * that the palette has them as it opens. In memory, and forgotten with the repository.
     */
    actionsOf: Record<string, Action[]>;
    /**
     * Reads the actions offered in repository `project` into `actionsOf`, again whenever
     * `actionsChanged` goes up for what shows them. Of two reads of one repository, the one
     * asked for last is kept. What went wrong is said, and leaves what was read before.
     */
    readActions(api: Api, project: string): Promise<void>;
    /**
     * The session the user last asked to rename, from wherever, with a count that goes up each
     * time a rename is asked for: only that session's title starts an edit.
     */
    renameAsked: { sessionId: number; count: number } | null;
    /** Asks to rename session `sessionId`: its title starts an edit. */
    askToRename(sessionId: number): void;
    /** Whether the settings are on screen. */
    settingsOpen: boolean;
    /** The tab of the settings that is on screen, or was last. */
    settingsTab: SettingsTab;
    /** The part of each tab that is on screen, or was last; none for one still at its first. */
    settingsParts: Partial<Record<SettingsTab, string>>;
    /** Shows or hides the settings; opening can name the tab to show, and the part of it. */
    showSettings(open: boolean, tab?: SettingsTab, part?: string): void;
    /**
     * The titles being typed and not saved, by session, from the first change on: a field that
     * was only opened holds nothing. In memory only, and forgotten with the session, as its draft
     * is.
     */
    titleDrafts: Record<number, TitleDraft>;
    /** Keeps what the title's field of session `sessionId` holds; `null` once it is over. */
    editTitle(sessionId: number, draft: TitleDraft | null): void;
    /** Gives a session a new title, as `saveTitle` does, and says what went wrong. */
    rename(api: Api, sessionId: number, title: string): Promise<void>;
    /** The repository or task the user asked to remove, until they confirm or think again. */
    removing: RemoveTarget | null;
    /** Asks to remove `target`, or for a member task its group task (`removalTarget`). */
    askToRemove(target: RemoveTarget | null): void;
    /**
     * The removals under way, each by what names it (`removalKey`), with what the dialog said as
     * the user confirmed it: closing the dialog stops none, asking again starts no second one,
     * and the dialog says the same until the removal ends, however the tree changes meanwhile
     * (`removalShown`).
     */
    removals: Record<string, RemovalWording>;
    removalBegun(key: string, said: RemovalWording): void;
    removalEnded(key: string): void;
    /**
     * Leaves the session on screen if it belongs to what is about to be removed, before the
     * removal stops its agents and takes its worktree away: nothing shown may read that worktree
     * meanwhile. The centre goes to the new-task view of the task's repository, or of another
     * repository when the repository itself is going.
     */
    leaveForRemoval(target: RemoveTarget): void;
    /** Notes that the user has looked at a session, here and in the core. */
    markRead(api: Api, sessionId: number): void;
    /** Goes up whenever the agents or their models change, so menus read them again. */
    agentsVersion: number;
    agentsChanged(): void;
    /** Per session, the messages waiting for its agent to finish. */
    queues: Record<number, QueuedMessage[]>;
    /** Per session, how many changes of its queue were heard: what `queueAnswer` goes by. */
    queuesHeard: Record<number, number>;
    /**
     * Takes a change of a session's queue, as the core published it. Never what the core
     * answers when asked, which goes through `queueAnswer`.
     */
    setQueue(sessionId: number, messages: QueuedMessage[]): void;
    /**
     * Takes what the core answers that a session's queue holds, unless a change of it is heard
     * before the answer comes. Every change is published, so that change is as new as the
     * answer or newer, and an answer can reach the window after an event published later: the
     * queue read as a session opens put back a prompt its task's setup had just sent.
     */
    queueAnswer(sessionId: number, answer: Promise<QueuedMessage[]>): Promise<void>;
    /** Reads what a session's queue holds, once the link is back if it is down. */
    readQueue(api: Api, sessionId: number): void;
    /**
     * The edits of waiting messages under way (`MessageQueue`), by session and by message. In
     * memory only. One goes once it is finished or left, once its message leaves the queue, and
     * with its session, as its draft does.
     */
    queueEdits: QueueEdits;
    /** Opens waiting message `message` of session `sessionId` for editing, holding `draft`. */
    openQueueEdit(sessionId: number, message: number, draft: Draft): void;
    /**
     * Changes what the open edit of a waiting message holds, or ends it with `null`. Nothing for
     * one not open: an image pasted into it can arrive after it closed.
     */
    editQueued(sessionId: number, message: number, draft: Draft | null): void;
    /** The repository, task or session work is being handed to the cloud from. */
    delegating: CloudTarget | null;
    /** Opens the form that delegates to the cloud; `null` puts it away. */
    askToDelegate(target: CloudTarget | null): void;
    /** The repository whose environments are being edited. */
    environmentsOf: string | null;
    /** Opens a repository's environments; `null` puts them away. */
    askForEnvironments(project: string | null): void;
    /** The repository or task whose note is being edited. */
    noting: NoteTarget | null;
    /** Opens a note; `null` puts it away. */
    askForNote(target: NoteTarget | null): void;
    /** The task or session whose highlight palette is open in the sidebar. */
    highlighting: HighlightTarget | null;
    /**
     * Opens the highlight palette of a task's or a session's row, unfolding what hides the
     * row; `null` puts it away.
     */
    askToHighlight(target: HighlightTarget | null): void;
    /**
     * The user's comments on each task's diff, by the task's id, until they are sent: each as it is
     * typed, from its first letter on.
     */
    reviews: Record<number, ReviewComment[]>;
    /** Puts a comment on a line, changes it, or with empty text takes it away. */
    comment(taskId: number, comment: ReviewComment): void;
    /** Drops a task's comments, which are not wanted. */
    clearReview(taskId: number): void;
    /** Takes a task's comments out as they are sent; none when it is asked for a second time. */
    takeReview(taskId: number): ReviewComment[];
    /**
     * Puts comments back that could not be sent, beside those written since. Not once the task is
     * gone: nobody could send or clear them, and a page would wait for them for good.
     */
    putReviewBack(taskId: number, comments: ReviewComment[]): void;
    /**
     * Each task's pull request by the task's id, as the core last read it: from the tree, and
     * from each reading it publishes since. `null` for none. The window never asks `gh` on a
     * timer: the core follows them (`following.rs`), and opening a task's panel asks once.
     */
    pulls: Record<number, Pull | null>;
    /** Asks again for a task's pull request. Not hearing back changes nothing. */
    loadPull(api: Api, project: string, task: string, taskId: number): Promise<void>;
    /**
     * How many readings or changes of each task's pull request were heard, by the task's id,
     * in memory only: what shows how sending its news by itself stands asks again when its
     * count moves (`pullFixes.ts`), never on a timer.
     */
    pullNews: Record<number, number>;
    /**
     * How sending each task's pull request news to its agent by itself stands, by the task's
     * id, as the window last asked the core: in memory only, asked when its card shows and
     * again as `pullNews` moves. Absent until first answered; `null` when nothing is kept.
     */
    pullFixes: Record<number, PullFixes | null>;
    /** Asks the core how sending a task's news by itself stands. A failed ask keeps `null`. */
    readPullFixes(api: Api, project: string, task: string, taskId: number): Promise<void>;
    /** The tasks whose Resume is under way, so their button waits. */
    pullResuming: number[];
    /** Ends a task's pause of sending its news by itself, and keeps how it stands after. */
    resumePullFixes(api: Api, project: string, task: string, taskId: number): Promise<void>;
    /**
     * The tasks whose pull request card has its failed checks folded to their headline, so a
     * long list of them does not push the rest of the card away. Shown until the user folds
     * them; in memory only.
     */
    failuresFolded: number[];
    toggleFailuresFolded(taskId: number): void;
    /**
     * The parts of the task panel folded to their heading (`panelFolds.ts`), so that those left
     * open get the room. Each is open until the user folds it; remembered on this machine.
     */
    panelFolds: PanelFolds;
    togglePanelPart(part: PanelPart, id: number): void;
    /**
     * The tasks whose work is being committed or pushed, their pull request opened or their
     * branch switched, from the panel: marked on their card's heading too, so that folding it
     * never hides that it runs. A `commit` or `push` hook can have that take minutes, in which
     * the card is drawn anew whenever another task is opened and this one again.
     */
    publishing: number[];
    notePublishing(taskId: number, underWay: boolean): void;
    /**
     * The tasks whose commit message, or pull request's title and description, is being written
     * for the user: marked on their card's heading as `publishing` is.
     */
    messageWriting: number[];
    noteMessageWriting(taskId: number, underWay: boolean): void;
    /**
     * What each task's failed checks reported, by the task's id, as the window last asked the
     * core: in memory only, asked once per head commit and failure (`checkReports.ts`).
     */
    checkReports: Record<number, CheckReports>;
    /**
     * Asks the core what a task's failed checks reported, if `pull` shows a failure not asked
     * about at its head commit. Not hearing back says nothing more, and asks no more.
     */
    readCheckReports(
        api: Api,
        project: string,
        task: string,
        taskId: number,
        pull: Pull,
    ): Promise<void>;
    /**
     * Puts a message about what holds a task's pull request back, its failed checks with the
     * last lines of their logs and a conflict with its base, into session `sessionId`'s message
     * box after what is typed there, for the user to read and send. It is written for that
     * session's agent: from a group task's session, it names the member's worktree. Nothing is
     * sent.
     */
    draftFailure(api: Api, project: string, task: string, sessionId: number): Promise<void>;
    /** A task's worktree was put on another branch: whatever reads its files reads again. */
    worktreeMoved(taskId: number): void;
    /** The cloud task whose changes are being looked at, by Swarmed's id for it. */
    cloudDiffOf: number | null;
    showCloudDiff(id: number | null): void;
    /** The two tasks set side by side, while they are. */
    comparing: Comparison | null;
    /** Sets two tasks side by side; `null` puts the comparison away. */
    compare(comparison: Comparison | null): void;
    /** The prompts the user keeps to send again. */
    templates: Template[];
    setTemplates(templates: Template[]): void;
    /** The schedules, as the core last said; `null` until they are read. */
    schedules: Schedule[] | null;
    /**
     * Reads the schedules again, or takes `answer`, a change's answer, in their place. Answers
     * are taken in the order they were asked: one that arrives late does not put back a list a
     * later one replaced.
     */
    readSchedules(api: Api, answer?: Promise<Schedule[]>): Promise<void>;
    /** Whether the list of schedules is open. */
    schedulesOpen: boolean;
    showSchedules(open: boolean): void;
    /** What the schedule editor is open on: a schedule to change, or a new one; `null` if shut. */
    scheduling: ScheduleAsk | null;
    askToSchedule(ask: ScheduleAsk | null): void;
    /** The watches, as the core last said; `null` until they are read. */
    watches: Watch[] | null;
    /**
     * Reads the watches again, or takes `answer`, a change's answer, in their place, the answers
     * taken in the order they were asked, as the schedules' are.
     */
    readWatches(api: Api, answer?: Promise<Watch[]>): Promise<void>;
    /** What the watch editor is open on: a watch to change, or a new one; `null` if shut. */
    watching: WatchAsk | null;
    askToWatch(ask: WatchAsk | null): void;
    /** Whether the search across conversations is open. */
    searchOpen: boolean;
    /** The words searched for last, kept for the next time the search opens; in memory. */
    searchWords: string;
    /** Opens or closes the search; opening with `words` searches for them, else for the last. */
    showSearch(open: boolean, words?: string): void;
    setSearchWords(words: string): void;
    /** Whether the command palette is open. */
    paletteOpen: boolean;
    showPalette(open: boolean): void;
    /**
     * The sessions opened last, newest first, `RECENT_SESSIONS` at most: what the palette lists
     * before anything is typed. In memory only, and forgotten with the session, as its draft
     * is, and when it is closed.
     */
    recentSessions: number[];
    /** Whether the list of everything that waits for the user is open. */
    inboxOpen: boolean;
    showInbox(open: boolean): void;
    /**
     * Whether the game is unfolded on New brood, kept while New brood is away so it comes back
     * as it was left; in memory only, so each run of the app starts with it folded.
     */
    gameOpen: boolean;
    setGameOpen(open: boolean): void;
    /** The About view or the keyboard shortcuts, over the window; `null` when neither is. */
    banner: Banner | null;
    showBanner(banner: Banner | null): void;
    /**
     * Whether the Mac serves a newer UI than this page of a browser elsewhere was loaded with
     * (`newerUi.ts`): the page loads again by itself once nothing in it is unsent.
     */
    uiNewer: boolean;
    /** Whether the phone's photo chooser or camera is open for this page (`phone/choosing.ts`). */
    choosingPhotos: boolean;
    /** The installed app's version; `null` until it is read. */
    version: string | null;
    /** Where updating Swarmed stands, as the app last said. */
    update: UpdateState;
    /**
     * The session the user asked to take back, and to before which message (`null`: to be
     * chosen, as `/rewind` asks), until they confirm or change their mind.
     */
    rewinding: Rewinding | null;
    /** Asks before taking a session back: `null` withdraws the question. */
    askToRewind(rewinding: Rewinding | null): void;
    /** The session the user asked to close, until they confirm or change their mind. */
    closing: number | null;
    /** Asks before closing: `null` withdraws the question. */
    askToClose(sessionId: number | null): void;
    /** A closed session the user is asked about deleting for good, if any. */
    deleting: { id: number; title: string } | null;
    askToDelete(session: { id: number; title: string } | null): void;
    /** Deletes a session and its conversation for good, open or closed. */
    deleteSession(api: Api, sessionId: number): Promise<void>;
    /**
     * Forgets what this window kept of tasks that were removed, and of their sessions: their
     * conversations, queues and the like. Nothing reads them again.
     */
    forgetTasks(taskIds: number[]): void;

    /**
     * Stops a session and takes it out of the tree; with `withWorkers`, the open sessions that
     * work for it too, however far down. Throws what went wrong, for `confirmClose` to tell apart.
     */
    close(api: Api, sessionId: number, withWorkers: boolean): Promise<void>;
    report(problem: unknown): void;
    dismissProblem(): void;
}

/** What was heard of a session while its history was being read. */
export interface Reading {
    /** Whether an event arrived that the history may not hold yet, so it is read again. */
    missedEvent: boolean;
    /** The pieces of a reply still being written, which no history holds. */
    streamed: string;
}

/** Sessions whose history is being read, and what arrived for them meanwhile. */
const loading = new Map<number, Reading>();

/**
 * The reads of the tree asked for, and the latest whose answer was taken. The core answers each
 * read on a thread of its own, and several are often under way at once (an action's, the event
 * it sets off, another process's changes), so an answer can reach the window after one asked for
 * later. Taken, it would put back the tree as it was before: a row pinned or moved since, back
 * in its old place (#407).
 */
const treeReads = { asked: 0, taken: 0 };

/** Whether the answer to tree read `read` is newer than any taken, which it then is. */
function takesRead(read: number): boolean {
    if (read <= treeReads.taken) {
        return false;
    }
    treeReads.taken = read;
    return true;
}

/**
 * Reads the tree, and keeps the answer only if it is newer than any kept (`treeReads`).
 *
 * A window that shows no tree yet has the agents read beside it and waits for both, so that what a
 * session is offered by what its agent can do stands there from the first moment, in every window
 * and on the phone screens. Later reads wait for the tree alone.
 */
async function readTree(api: Api, set: (change: (state: State) => Partial<State>) => void) {
    treeReads.asked += 1;
    const read = treeReads.asked;
    const agents = useStore.getState().load === "ready" ? null : agentsSettled(api);
    let projects: Project[];
    try {
        projects = await api.overview();
    } catch (error) {
        treeUnread(read, error);
        return;
    }
    if (agents !== null) {
        await agents;
    }
    // Only now, after all that was waited for: a tree asked for later may have been taken since.
    if (takesRead(read)) {
        const link = linkShown?.answered(read) ? { link: LINK_UP } : {};
        // A session that is gone, with its task or repository, cannot stay in the centre.
        set((state) => ({ ...readAgain(state, projects), ...link }));
    }
}

/**
 * Has the agents read, and is done once they are or that failed: a window opens without them all
 * the same, and whoever shows something of them asks again and says what is wrong (`useAgents`).
 */
async function agentsSettled(api: Api) {
    await newestAgents(api).catch(() => undefined);
}

/**
 * Tree read `read` failed. What an earlier one read stays on screen, and with it everything that is
 * open; only a window that never read one has nothing but the failure to show.
 */
function treeUnread(read: number, error: unknown) {
    const { load, report } = useStore.getState();
    if (load === "ready") {
        report(error);
    } else if (takesRead(read)) {
        useStore.setState({ load: { error: String(error) } });
    }
    linkShown?.failed(read);
}

/** What follows the link of a window elsewhere, while one is connected; the app's own have none. */
let linkShown: LinkShown | null = null;

/** The events that say something in the background started or ended: the lists read again. */
const MOVES_BACKGROUND = new Set<AgentEvent["type"]>(["background", "action_run"]);

/** Whether an event says something in the background started or ended. */
export function movesBackground(event: AgentEvent): boolean {
    return MOVES_BACKGROUND.has(event.type);
}

/**
 * The events that end the reply being written, or take its place: the whole reply, a tool call
 * the agent goes on to, and the end of the turn however it came. The core sends the whole
 * reply before any of the others, so they only find pieces still standing after a turn that
 * was cut short.
 */
const ENDS_REPLY = new Set<AgentEvent["type"]>([
    "text",
    "tool_use",
    "turn_done",
    "exited",
    "user_message",
]);

/**
 * Takes note of an event that arrived while its session's history was being read. Only an
 * event the core stores is a reason to read again: a reply arrives in many pieces that are
 * never stored, and reading again for each would go on for as long as the agent writes. The
 * pieces are kept instead, to stand at the end of the history once it is read.
 */
export function heardWhileReading(reading: Reading, event: AgentEvent): void {
    if (event.type === "text_delta") {
        reading.streamed += event.text;
    }
    if (ENDS_REPLY.has(event.type)) {
        reading.streamed = "";
    }
    if (!NEVER_STORED.has(event.type)) {
        reading.missedEvent = true;
    }
}

/** A history that was just read, with the reply that is still being written at its end. */
export function withStreamed(history: AgentEvent[], streamed: string): AgentEvent[] {
    return streamed === "" ? history : [...history, { type: "text_delta", text: streamed }];
}

/**
 * Reads a session's history, again if an event arrived while reading, so none is lost. An event
 * heard only after the answer may be in it all the same (`heldAlready`).
 */
async function readHistory(api: Api, sessionId: number): Promise<SessionHistory> {
    const state: Reading = { missedEvent: false, streamed: "" };
    loading.set(sessionId, state);
    try {
        let history = await api.sessionEvents(sessionId);
        while (state.missedEvent) {
            state.missedEvent = false;
            history = await api.sessionEvents(sessionId);
        }
        return { ...history, events: withStreamed(history.events, state.streamed) };
    } finally {
        loading.delete(sessionId);
    }
}

/**
 * Whether a published event is one its session's transcript holds already: stored under an id
 * no higher than the one its history read went up to (`historyUpto`). The core publishes an
 * event only once it is stored, and its answer and its events take different ways to the
 * window, so a read can hold an event heard only after the answer, as a new task's first
 * message, sent as the task opens. Only an event that was stored has an id.
 */
export function heldAlready(upto: Record<number, number>, published: SessionEvent): boolean {
    const read = upto[published.session_id];
    const id = published.event_id;
    return read !== undefined && id !== undefined && id !== null && id <= read;
}

/**
 * The transcripts and sub-agents after a published event. One the transcript holds already
 * (`heldAlready`) is not added again, which would show it twice, and changes no sub-agent.
 */
function withHeard(state: State, published: SessionEvent): Pick<State, "events" | "subAgents"> {
    if (heldAlready(state.historyUpto, published)) {
        return { events: withHeldEvent(state.events, published), subAgents: state.subAgents };
    }
    return {
        events: appendEvent(state.events, published),
        subAgents: withSubAgents(state.subAgents, published),
    };
}

/**
 * The transcripts after an event one of them holds already (`heldAlready`): as they were, but
 * for a reply still being written at the end of that one, which the event ends here too if it
 * ends a reply. The pieces heard while its history was read stand after it (`withStreamed`),
 * though the whole reply they belong to may be in it already; left standing, the reply would
 * show twice, once as being written.
 */
export function withHeldEvent(
    events: Record<number, AgentEvent[]>,
    published: SessionEvent,
): Record<number, AgentEvent[]> {
    const open = events[published.session_id];
    if (open?.at(-1)?.type !== "text_delta" || !ENDS_REPLY.has(published.event.type)) {
        return events;
    }
    return { ...events, [published.session_id]: open.slice(0, -1) };
}

/**
 * What a session waits on after a published event, unless its read held that already
 * (`heldAlready`); the same as before if it changes nothing. `null` after a rewind, which counts by
 * messages that are not in it: it has to be read again.
 */
function askedAfter(asked: SessionHistory | null, published: SessionEvent): SessionHistory | null {
    if (asked === null || heldAlready({ [published.session_id]: asked.upto }, published)) {
        return asked;
    }
    if (published.event.type === "rewound") {
        return null;
    }
    const events = eventsWaiting([...asked.events, published.event]);
    const same = events.length === asked.events.length;
    return same && events.every((one, at) => one === asked.events[at])
        ? asked
        : { ...asked, events };
}

/** What each session waits on after a published event, of those a card asked for. */
function withAsked(
    asked: Record<number, SessionHistory>,
    published: SessionEvent,
): Record<number, SessionHistory> {
    const id = published.session_id;
    const held = asked[id];
    if (held === undefined) {
        return asked;
    }
    const after = askedAfter(held, published);
    if (after === held) {
        return asked;
    }
    return after === null ? without(asked, [id]) : { ...asked, [id]: after };
}

/**
 * A session's events with one more, if its transcript is open. A background action's run is
 * nothing said in the conversation: only its count, on the session's row, follows it.
 */
export function appendEvent(
    events: Record<number, AgentEvent[]>,
    published: SessionEvent,
): Record<number, AgentEvent[]> {
    const open = events[published.session_id];
    if (!open || published.event.type === "action_run") {
        return events;
    }
    return { ...events, [published.session_id]: withEvent(open, published.event) };
}

/**
 * `events` with one more. The pieces of a reply that is still being written are kept as one
 * growing event at the end. The whole reply takes its place, as does anything else that ends
 * it. Whatever else arrives meanwhile, a new title or a sub-agent's word, has nothing to do
 * with the reply and goes in before it, so the text written so far stays on screen.
 */
export function withEvent(events: AgentEvent[], event: AgentEvent): AgentEvent[] {
    const last = events.at(-1);
    if (last?.type !== "text_delta") {
        return [...events, event];
    }
    const earlier = events.slice(0, -1);
    if (event.type === "text_delta") {
        return [...earlier, { ...event, text: last.text + event.text }];
    }
    return ENDS_REPLY.has(event.type) ? [...earlier, event] : [...earlier, event, last];
}

/** The sub-agents at work after an event, a new record only if the event changed them. */
function withSubAgents(
    all: Record<number, SubAgent[]>,
    published: SessionEvent,
): Record<number, SubAgent[]> {
    const before = all[published.session_id] ?? NO_SUB_AGENTS;
    const after = atWork(before, published.event);
    return after === before ? all : { ...all, [published.session_id]: after };
}

const NO_SUB_AGENTS: SubAgent[] = [];

/**
 * The edit counts after an event: one more for the task of a session that may have edited, and,
 * for a group task's session, for each of its members, whose worktrees its agent works in.
 */
function countEdit(state: State, published: SessionEvent): Record<number, number> {
    const taskId = taskIdOf(state.projects, published.session_id);
    if (taskId === undefined || !mayHaveEdited(published.event)) {
        return state.edits;
    }
    const members = membersOf(state.projects, taskId).map(({ task }) => task.id);
    const edits = { ...state.edits };
    for (const id of [taskId, ...members]) {
        edits[id] = (edits[id] ?? 0) + 1;
    }
    return edits;
}

const PANEL_OPEN = "swarmed.panel-open";
const BROWSER_OPEN = "swarmed.browser-open-tasks";
const DEVICE_PANE_OPEN = "swarmed.device-open-tasks";
const STATUS_OPEN = "swarmed.status-open";
const STATUS_IN_SPLIT = "swarmed.status-in-split";
const ARRANGEMENT = "swarmed.pane-arrangement";
const FULL_WINDOW = "swarmed.full-window";
const FOLDED = "swarmed.folded-projects";
const FOLDED_TASKS = "swarmed.folded-tasks";
const PANEL_FOLDS = "swarmed.folded-panel-parts";
/** The main account's dismissal, where it was kept before there were accounts. */
const USAGE_DISMISSED = "swarmed.usage-dismissed";
/** Every other account's, by name. */
const USAGE_DISMISSED_ACCOUNTS = "swarmed.usage-dismissed-accounts";

/**
 * `all` with `dismissed` as `account`'s, kept on this machine: the main account's where it was
 * kept before there were accounts, so that an older Swarmed still finds it, the others apart.
 */
function keepDismissal(
    all: Record<string, Dismissed>,
    account: string | null,
    dismissed: Dismissed,
): Record<string, Dismissed> {
    const kept = { ...all, [account ?? MAIN_ACCOUNT]: dismissed };
    if (account === null) {
        writeStored(USAGE_DISMISSED, JSON.stringify(dismissed));
    } else {
        const { [MAIN_ACCOUNT]: _main, ...others } = kept;
        writeStored(USAGE_DISMISSED_ACCOUNTS, JSON.stringify(others));
    }
    return kept;
}

/** The usage notice's dismissals as this machine kept them, by account; those readable. */
function readUsageDismissed(): Record<string, Dismissed> {
    const read = (key: string, fallback: string): unknown => {
        try {
            return JSON.parse(localStorage.getItem(key) ?? fallback);
        } catch {
            return null;
        }
    };
    const main = readDismissed(read(USAGE_DISMISSED, "null"));
    const others = readDismissals(read(USAGE_DISMISSED_ACCOUNTS, "{}"));
    delete others[MAIN_ACCOUNT];
    return main === null ? others : { ...others, [MAIN_ACCOUNT]: main };
}

/** A list of ids remembered on this machine; empty if nothing usable is stored. */
function readIds(key: string): number[] {
    try {
        const stored: unknown = JSON.parse(localStorage.getItem(key) ?? "[]");
        return Array.isArray(stored) ? stored.filter((id) => typeof id === "number") : [];
    } catch {
        return [];
    }
}

/** The parts of the task panel folded on this machine; none if nothing usable is stored. */
function readStoredPanelFolds(): PanelFolds {
    try {
        return readPanelFolds(localStorage.getItem(PANEL_FOLDS));
    } catch {
        return {};
    }
}

function writeStored(key: string, value: string) {
    try {
        localStorage.setItem(key, value);
    } catch {
        // Without storage the choice just lasts until the window closes.
    }
}

/** A yes or no remembered on this machine; `fallback` if nothing, or nothing readable, is stored. */
function readFlag(key: string, fallback: boolean): boolean {
    try {
        const stored = localStorage.getItem(key);
        return stored === null ? fallback : stored === "true";
    } catch {
        return fallback;
    }
}

function writeFlag(key: string, value: boolean) {
    try {
        localStorage.setItem(key, String(value));
    } catch {
        // Without storage the choice just lasts until the window closes.
    }
}

/**
 * What showing or hiding the status lines changes, remembered on this machine: the split
 * view's own choice while several panes are on screen, the one pane's otherwise.
 */
function statusToggled(state: State): Partial<State> {
    if (state.panes.length > 1) {
        const statusInSplit = !state.statusInSplit;
        writeFlag(STATUS_IN_SPLIT, statusInSplit);
        return { statusInSplit };
    }
    const statusOpen = !state.statusOpen;
    writeFlag(STATUS_OPEN, statusOpen);
    return { statusOpen };
}

/**
 * The sessions on screen as the page was loaded again, and the phone screens' tab, for the page
 * that comes: in the browser tab's own storage, taken out by it. Ids alone, never what a session
 * says or is called.
 */
const ON_SCREEN = "swarmed.on-screen";

/**
 * Keeps what is on screen for the page loaded next to open. A session's own window has its
 * session in its address instead.
 */
export function keepOnScreen() {
    const { panes, selectedSessionId, phoneTab, windowOf } = useStore.getState();
    if (windowOf !== null) {
        return;
    }
    try {
        const onScreen = { panes, focused: selectedSessionId, tab: phoneTab };
        sessionStorage.setItem(ON_SCREEN, panesWritten(onScreen));
    } catch {
        // Without storage the page opens as it does the first time.
    }
}

/** What the page before this one kept (`keepOnScreen`), once; nothing if nothing usable. */
function takeOnScreen(): OnScreen {
    try {
        const written = sessionStorage.getItem(ON_SCREEN);
        sessionStorage.removeItem(ON_SCREEN);
        return panesRead(written);
    } catch {
        return panesRead(null);
    }
}

/** How the panes were last arranged on this machine; side by side if nothing usable is kept. */
function readArrangement(): Arrangement {
    try {
        return arrangementOf(localStorage.getItem(ARRANGEMENT));
    } catch {
        return arrangementOf(null);
    }
}

/**
 * What every view that takes the centre from the sessions sets: no pane, and so no focus or
 * sub-agent shown in one. The one way to clear the panes, so that the two never disagree.
 */
const NOTHING_ON_SCREEN: Pick<State, "selectedSessionId" | "panes" | "subView"> = {
    selectedSessionId: null,
    panes: [],
    subView: null,
};

/** The sub-agent shown, unless its session is no longer in `panes`, or is opened anew. */
function subViewKept(
    subView: State["subView"],
    panes: number[],
    opening?: number,
): State["subView"] {
    const kept = subView !== null && panes.includes(subView.sessionId);
    return kept && subView.sessionId !== opening ? subView : null;
}

/** Runs an action on a session; if it fails, the reason is shown instead of thrown. */
async function reporting(action: () => Promise<void>) {
    try {
        await action();
    } catch (error) {
        useStore.getState().report(error);
    }
}

/**
 * Gives session `sessionId` the title `title`; the tree follows when the app confirms it. One that
 * could not be saved is there to be saved again, as its field may be gone by then: not over what
 * was typed since, nor for a session that went meanwhile. It goes by itself where the Mac did save it
 * and only the answer was lost, once the session is called that (`titlesSaved`). Throws what went
 * wrong.
 */
export async function saveTitle(api: Api, sessionId: number, title: string): Promise<void> {
    try {
        await api.sessionRename(sessionId, title);
    } catch (error) {
        const { projects, titleDrafts, editTitle } = useStore.getState();
        const session = findSession(projects, sessionId);
        if (session && titleDrafts[sessionId] === undefined) {
            const draft = titleDraft(title, session.title);
            editTitle(sessionId, draft && { ...draft, unsaved: true });
        }
        throw error;
    }
}

/** `record` without the entries of `ids`; the same object if it had none of them. */
function without<K extends string | number, T>(record: Record<K, T>, ids: K[]): Record<K, T> {
    if (!ids.some((id) => id in record)) {
        return record;
    }
    const kept = { ...record };
    for (const id of ids) {
        delete kept[id];
    }
    return kept;
}

/** `record` with `id` set to `value`, or without `id` for `null`. */
function withEntry<K extends string | number, T>(
    record: Record<K, T>,
    id: K,
    value: T | null,
): Record<K, T> {
    return value === null ? without(record, [id]) : { ...record, [id]: value };
}

/** The texts with `id`'s set to `text`; an empty one is not kept. */
function withText(texts: Record<number, string>, id: number, text: string): Record<number, string> {
    return withEntry(texts, id, text === "" ? null : text);
}

/** The commit drafts with task `taskId`'s set to `message`; an empty one is not kept. */
function withCommitDraft(
    drafts: Record<number, string>,
    taskId: number,
    message: string,
): Record<number, string> {
    return withEntry(drafts, taskId, message === "" ? null : message);
}

/**
 * What was typed or chosen and not sent, without that of sessions `sessionIds` and tasks
 * `taskIds`, which can no longer be written to. Everything `unsentPlaces` counts by session or
 * task goes through here: left behind, a page would wait for it for good.
 */
function withoutUnsent(state: State, sessionIds: number[], taskIds: number[]): Partial<State> {
    return {
        drafts: without(state.drafts, sessionIds),
        recalls: without(state.recalls, sessionIds),
        compactKeeps: without(state.compactKeeps, sessionIds),
        sideChats: without(state.sideChats, sessionIds),
        halfAnswers: without(state.halfAnswers, sessionIds),
        lostAnswers: without(state.lostAnswers, sessionIds),
        answersGoing: without(state.answersGoing, sessionIds),
        queueEdits: without(state.queueEdits, sessionIds),
        titleDrafts: without(state.titleDrafts, sessionIds),
        commitDrafts: without(state.commitDrafts, taskIds),
        reviews: without(state.reviews, taskIds),
        newSessionDrafts: without(state.newSessionDrafts, taskIds),
    };
}

/** The comments of each task with `comments` back on task `taskId`, while that is still listed. */
function reviewsWithBack(state: State, taskId: number, comments: ReviewComment[]) {
    const listed = state.projects.some(({ tasks }) => tasks.some((task) => task.id === taskId));
    return listed
        ? withEntry(state.reviews, taskId, withCommentsBack(state.reviews[taskId] ?? [], comments))
        : state.reviews;
}

/** The sessions and the tasks listed in `before` that `projects` no longer lists. */
function goneFrom(before: Project[], projects: Project[]) {
    const tasksOf = (tree: Project[]) =>
        tree.flatMap((project) => project.tasks.map((task) => task.id));
    const sessionsOf = (tree: Project[]) =>
        tree.flatMap((project) =>
            project.tasks.flatMap((task) => task.sessions.map((session) => session.id)),
        );
    const tasks = new Set(tasksOf(projects));
    const sessions = new Set(sessionsOf(projects));
    return {
        sessionIds: sessionsOf(before).filter((id) => !sessions.has(id)),
        taskIds: tasksOf(before).filter((id) => !tasks.has(id)),
    };
}

/**
 * Forgets everything kept of sessions `sessionIds` and tasks `taskIds`, which are gone: a
 * deleted session's conversation must not stay behind, to be read by mistake or to sit in
 * memory for nothing.
 */
function forgotten(state: State, sessionIds: number[], taskIds: number[]): Partial<State> {
    for (const id of sessionIds) {
        loading.delete(id);
    }
    forgetImages(sessionIds);
    const of = <T extends { sessionId: number }>(held: T | null): T | null =>
        held !== null && sessionIds.includes(held.sessionId) ? null : held;
    return {
        // Left on screen with its conversation forgotten, it would show as loading for good.
        ...leaving(state, sessionIds),
        events: without(state.events, sessionIds),
        historyUpto: without(state.historyUpto, sessionIds),
        ...askedForgotten(state, sessionIds),
        subAgents: without(state.subAgents, sessionIds),
        turnBegan: without(state.turnBegan, sessionIds),
        turnTokens: withoutPlaces(state.turnTokens, sessionIds),
        claudeTerminals: without(state.claudeTerminals, sessionIds),
        terminalsOpen: withoutIds(state.terminalsOpen, sessionIds),
        renameAsked: of(state.renameAsked),
        queues: without(state.queues, sessionIds),
        queuesHeard: without(state.queuesHeard, sessionIds),
        ...withoutUnsent(state, sessionIds, taskIds),
        planRevisions: without(state.planRevisions, sessionIds),
        appContexts: without(state.appContexts, sessionIds),
        scrolls: withoutPlaces(state.scrolls, sessionIds),
        latestAsked: withoutPlaces(state.latestAsked, sessionIds),
        openMessages: withoutPlaces(state.openMessages, sessionIds),
        workersShown: withoutIds(state.workersShown, sessionIds),
        turnShown: without(state.turnShown, sessionIds),
        phoneShows: without(state.phoneShows, sessionIds),
        actionsStarting: without(state.actionsStarting, sessionIds),
        recentSessions: withoutIds(state.recentSessions, sessionIds),
        promptWaiting: promptKept(state.promptWaiting, sessionIds),
        dictation: droppedFor(state.dictation, sessionIds),
        dictationNotice: noticeKept(state.dictationNotice, sessionIds),
        dictationAsked: promptKept(state.dictationAsked, sessionIds),
        subView: of(state.subView),
        terminalCommand: of(state.terminalCommand),
        edits: without(state.edits, taskIds),
        stackChanges: without(state.stackChanges, taskIds),
        setups: without(state.setups, taskIds),
        publishHooks: without(state.publishHooks, taskIds),
        fileShown: without(state.fileShown, taskIds),
        pulls: without(state.pulls, taskIds),
        pullNews: without(state.pullNews, taskIds),
        pullFixes: without(state.pullFixes, taskIds),
        pullResuming: withoutIds(state.pullResuming, taskIds),
        failuresFolded: withoutIds(state.failuresFolded, taskIds),
        panelFolds: foldsWithout(state.panelFolds, taskIds),
        publishing: withoutIds(state.publishing, taskIds),
        messageWriting: withoutIds(state.messageWriting, taskIds),
        checkReports: without(state.checkReports, taskIds),
        foldedTasks: withoutIds(state.foldedTasks, taskIds),
        snoozedShown: withoutIds(state.snoozedShown, taskIds),
        snoozing:
            state.snoozing !== null && sessionIds.includes(state.snoozing) ? null : state.snoozing,
        tidying: tidyingWithout(state.tidying, sessionIds, taskIds),
        browserOpen: withoutIds(state.browserOpen, taskIds),
        devicePaneOpen: withoutIds(state.devicePaneOpen, taskIds),
        devicesStarting: without(state.devicesStarting, taskIds),
    };
}

/**
 * What changes when sessions `sessionIds` go, for every one of them on screen, in any pane: its
 * pane goes, and a sub-agent of it shown goes too, and a focus it had passes to a neighbour
 * (`withoutSessions`). Once no pane is left, the centre moves to the new-task view of `project`,
 * by default the repository of the session that had the focus. Every way a session goes comes
 * through here, before anything of it is forgotten, so the centre never holds on to a session
 * that is not there.
 */
function leaving(state: State, sessionIds: number[], project?: string | null): Partial<State> {
    const left = backLeft(state.reviewing, sessionIds);
    const focused = state.selectedSessionId;
    const after = withoutSessions(state.panes, focused, sessionIds);
    if (after.panes === state.panes && after.focused === focused) {
        return left;
    }
    if (after.panes.length > 0) {
        const { subView } = state;
        const subViewGoes = subView !== null && sessionIds.includes(subView.sessionId);
        return {
            ...left,
            panes: after.panes,
            selectedSessionId: after.focused,
            ...(subViewGoes ? { subView: null } : {}),
        };
    }
    return { ...left, ...NOTHING_ON_SCREEN, draftProject: draftLeftFor(state, focused, project) };
}

/**
 * The repository of the new-task view once no session is on screen: `project` if given, else
 * the one of session `focused`, which had the focus.
 */
function draftLeftFor(
    state: State,
    focused: number | null,
    project: string | null | undefined,
): string | null {
    if (project !== undefined) {
        return project;
    }
    const session = findSession(state.projects, focused);
    // A repository that is gone by then is passed over for the first one left.
    return (session && findSessionHome(state.projects, session)?.project.name) ?? null;
}

/** The pull requests on screen with the session to go back to forgotten, if it goes. */
function backLeft(reviewing: Reviewing | null, sessionIds: number[]): Partial<State> {
    return reviewing?.back != null && sessionIds.includes(reviewing.back)
        ? { reviewing: { ...reviewing, back: null } }
        : {};
}

/**
 * What changes when a session is closed: it leaves the tree, and the centre if it was there. A
 * task it leaves with no open session folds, and so does one it leaves with snoozed ones alone.
 */
function closed(state: State, sessionId: number): Partial<State> {
    // Put back, it reads its images again; put away, they are not held for it.
    forgetImages([sessionId]);
    const projects = withoutSession(state.projects, sessionId);
    return {
        ...leaving(state, [sessionId]),
        // Asked about it, the question goes with it; asked about another, that stays.
        closing: state.closing === sessionId ? null : state.closing,
        rewinding: state.rewinding?.sessionId === sessionId ? null : state.rewinding,
        snoozing: state.snoozing === sessionId ? null : state.snoozing,
        tidying: tidyingWithout(state.tidying, [sessionId], []),
        renameAsked: state.renameAsked?.sessionId === sessionId ? null : state.renameAsked,
        projects,
        // A task left with snoozed sessions alone folds as one left with none does.
        foldedTasks: foldedWhenSnoozed(
            foldedWhenEmptied(state.foldedTasks, state.projects, projects),
            { projects: state.projects, now: state.snoozeNow },
            { projects, now: state.snoozeNow },
        ),
        // Put away, it cannot be written to; and its task can go while it is put away.
        ...withoutUnsent(state, [sessionId], []),
        ...askedForgotten(state, [sessionId]),
        planRevisions: without(state.planRevisions, [sessionId]),
        appContexts: without(state.appContexts, [sessionId]),
        scrolls: withoutPlaces(state.scrolls, [sessionId]),
        latestAsked: withoutPlaces(state.latestAsked, [sessionId]),
        openMessages: withoutPlaces(state.openMessages, [sessionId]),
        workersShown: withoutIds(state.workersShown, [sessionId]),
        turnShown: without(state.turnShown, [sessionId]),
        phoneShows: without(state.phoneShows, [sessionId]),
        actionsStarting: without(state.actionsStarting, [sessionId]),
        terminalsOpen: withoutIds(state.terminalsOpen, [sessionId]),
        // Closed, it leaves the palette's first list; the palette still finds it by its title.
        recentSessions: withoutIds(state.recentSessions, [sessionId]),
        promptWaiting: promptKept(state.promptWaiting, [sessionId]),
        dictation: droppedFor(state.dictation, [sessionId]),
        dictationNotice: noticeKept(state.dictationNotice, [sessionId]),
        dictationAsked: promptKept(state.dictationAsked, [sessionId]),
    };
}

/**
 * The tree with what a published event means for the sidebar, and a task one of whose sessions
 * the event woke from a snooze unfolded to show it.
 */
function withEventApplied(state: State, published: SessionEvent): Partial<State> {
    const projects = applySessionEvent(state.projects, published);
    const now = state.snoozeNow;
    return {
        projects,
        foldedTasks: foldedWhenSnoozed(
            state.foldedTasks,
            { projects: state.projects, now },
            { projects, now },
        ),
    };
}

/** What changes when the sessions `ids` are closed, one after the other. */
function closedAll(state: State, ids: number[]): State {
    let now = state;
    for (const id of ids) {
        now = { ...now, ...closed(now, id) };
    }
    return now;
}

/**
 * What changes when a session is deleted: it is closed, and nothing of it is kept. Closing comes
 * second, since forgetting would put back the folds as they were before a task it leaves with no
 * open session folded.
 */
function deleted(state: State, sessionId: number): Partial<State> {
    return { ...forgotten(state, [sessionId], []), ...closed(state, sessionId) };
}

/**
 * What changes when the tree is read again: a session on screen, in any pane, that is not in it
 * has gone, and so has what was not sent to a session or task it no longer lists, closed or
 * removed while this window heard nothing, a task left with no open session that way folds,
 * and the snoozes are looked at again, now: a task whose last awake session was snoozed folds,
 * and one whose session woke unfolds.
 */
function readAgain(state: State, projects: Project[]): Partial<State> {
    const gone = state.panes.filter((id) => !findSession(projects, id));
    const { sessionIds, taskIds } = goneFrom(state.projects, projects);
    const now = Date.now();
    const emptied = foldedWhenEmptied(state.foldedTasks, state.projects, projects);
    const snoozedBefore = { projects: state.projects, now: state.snoozeNow };
    return {
        projects,
        load: "ready",
        pulls: pullsOf(projects),
        newTaskDrafts: listedOnly(state.newTaskDrafts, projects),
        newTaskLinked: listedOnly(state.newTaskLinked, projects),
        newTaskIssues: listedOnly(state.newTaskIssues, projects),
        actionsOf: listedOnly(state.actionsOf, projects),
        newTaskPulls: listedOnly(state.newTaskPulls, projects),
        newChoices: placesListed(state.newChoices, projects),
        newStarted: placesListed(state.newStarted, projects),
        reviewViews: listedOnly(state.reviewViews, projects),
        reviewDrafts: draftsListed(state.reviewDrafts, projects),
        guides: draftsListed(state.guides, projects),
        guideAt: draftsListed(state.guideAt, projects),
        reviewing: reviewingListed(state.reviewing, projects),
        foldedTasks: stillListed(
            foldedWhenSnoozed(emptied, snoozedBefore, { projects, now }),
            projects,
        ),
        panelFolds: foldsListed(state.panelFolds, projects),
        snoozeNow: now,
        snoozedShown: stillListed(state.snoozedShown, projects),
        tidying: tidyingListed(state.tidying, projects),
        // Closed meanwhile, it would be asked about again as soon as it is opened again.
        closing: findSession(projects, state.closing) ? state.closing : null,
        browserOpen: stillListed(state.browserOpen, projects),
        devicePaneOpen: stillListed(state.devicePaneOpen, projects),
        devicesStarting: deviceStartsUnseen(state.devicesStarting, projects),
        ...withoutUnsent(state, sessionIds, taskIds),
        ...(gone.length > 0 ? leaving(state, gone) : {}),
    };
}

/**
 * What keeping a transcript's spot changes: its spot kept, unless its session is gone. A
 * transcript goes after its session when that is closed or forgotten, and its spot would
 * outlive it.
 */
function keptScroll(
    state: State,
    sessionId: number,
    key: string,
    spot: ScrollSpot,
): Partial<State> {
    const there = state.events[sessionId] !== undefined && findSession(state.projects, sessionId);
    return there ? { scrolls: { ...state.scrolls, [key]: spot } } : {};
}

/**
 * `open` with message `key` of the transcript at `place` shown whole if it was folded, or folded
 * if it was shown whole; a transcript left with none shown whole is dropped.
 */
export function withMessageToggled(
    open: Record<string, number[]>,
    place: string,
    key: number,
): Record<string, number[]> {
    const { [place]: shown = [], ...rest } = open;
    const now = toggledId(shown, key);
    return now.length === 0 ? rest : { ...rest, [place]: now };
}

/** `recalls` with session `sessionId`'s set to `browsing`, or dropped when that is `null`. */
function withRecall(
    recalls: Record<number, Browsing>,
    sessionId: number,
    browsing: Browsing | null,
): Record<number, Browsing> {
    return browsing === null
        ? without(recalls, [sessionId])
        : { ...recalls, [sessionId]: browsing };
}

/** Each repository's issue for its new task, with `project`'s now `link`, or none for `null`. */
function withIssue(
    links: Record<string, IssueLink>,
    project: string,
    link: IssueLink | null,
): Record<string, IssueLink> {
    if (link === null) {
        const { [project]: _gone, ...rest } = links;
        return rest;
    }
    return { ...links, [project]: link };
}

/** What is kept by repository (new-task drafts, issue links), of those still listed only. */
function listedOnly<T>(drafts: Record<string, T>, projects: Project[]): Record<string, T> {
    // The chats' draft stays: there is no project to list until the first chat is made.
    const listed = new Set([CHATS, ...projects.map((project) => project.name)]);
    const names = Object.keys(drafts);
    if (names.every((name) => listed.has(name))) {
        return drafts;
    }
    return Object.fromEntries(Object.entries(drafts).filter(([name]) => listed.has(name)));
}

/** What showing a repository's pull requests changes: they take the centre from a session. */
function reviewsShown(state: State, project: string): Partial<State> {
    // Shown over another repository's, they go back where those would have.
    const back = state.selectedSessionId ?? state.reviewing?.back ?? null;
    return { reviewing: { project, back }, ...NOTHING_ON_SCREEN };
}

/**
 * Goes back from the pull requests to the session they replaced, if it is still there, and
 * otherwise to the new-task view of their repository.
 */
async function backFromReviews(api: Api) {
    const { reviewing, projects, open } = useStore.getState();
    const back = reviewing?.back ?? null;
    if (back !== null && findSession(projects, back)) {
        // Opening a session puts the pull requests away.
        await open(api, back);
        return;
    }
    useStore.setState((state) => ({
        reviewing: null,
        draftProject: state.reviewing?.project ?? state.draftProject,
    }));
}

/** How each repository's pull requests are shown, with `project`'s changed. */
function withReviewView(
    views: Record<string, ReviewView>,
    project: string,
    change: Partial<ReviewView>,
): Record<string, ReviewView> {
    return { ...views, [project]: { ...(views[project] ?? FIRST_VIEW), ...change } };
}

/** The drafts with `key`'s edited, begun on `head` if there is none; an empty one goes. */
function withReviewDraft(
    drafts: Record<string, ReviewDraft>,
    key: string,
    head: string,
    edit: (draft: ReviewDraft) => ReviewDraft,
): Record<string, ReviewDraft> {
    const draft = edit(drafts[key] ?? emptyDraft(head));
    return withEntry(drafts, key, draftEmpty(draft) ? null : draft);
}

/** What starting a task on a pull request changes: its new-task view, with the message in it. */
function startedFromPull(state: State, project: string, link: PullLink): Partial<State> {
    const draft = state.newTaskDrafts[project] ?? NO_DRAFT;
    const before = state.newTaskPulls[project] ?? null;
    const text = withIssuePrompt(draft.text, before, link.prompt);
    return {
        newTaskDrafts: withDraft(state.newTaskDrafts, project, { text }),
        newTaskPulls: withEntry(state.newTaskPulls, project, link),
        reviewing: null,
        ...NOTHING_ON_SCREEN,
        draftProject: project,
    };
}

/** The step each guide is at, with `key`'s `by` steps on, inside its `count`; the first is not kept. */
function withGuideStep(
    at: Record<string, number>,
    key: string,
    by: number,
    count: number,
): Record<string, number> {
    const now = stepWithin((at[key] ?? 0) + by, count);
    return withEntry(at, key, now === 0 ? null : now);
}

/** The guides held with `key`'s changed by `edit`, from nothing held if it was not read. */
function withGuideHeld(
    guides: Record<string, GuideHeld>,
    key: string,
    edit: (held: GuideHeld) => GuideHeld,
): Record<string, GuideHeld> {
    return { ...guides, [key]: edit(guides[key] ?? NOTHING_HELD) };
}

/** Reads the guide kept for pull request `number`, taken only if none was written meanwhile. */
async function readGuideOf(api: Api, project: string, number: number) {
    const key = draftKey(project, number);
    const asked = useStore.getState().guides[key]?.writes ?? 0;
    let read: Pick<GuideHeld, "guide" | "problem"> | Pick<GuideHeld, "problem">;
    try {
        read = { guide: await api.projectReviewGuide(project, number), problem: null };
    } catch (error) {
        read = { problem: { reading: true, said: problemOf(error) } };
    }
    useStore.setState((state) =>
        readTaken(state.guides[key], asked)
            ? { guides: withGuideHeld(state.guides, key, (held) => ({ ...held, ...read })) }
            : {},
    );
}

/** Has a guide written for pull request `number`, unless one is being written already. */
async function writeGuideOf(api: Api, project: string, number: number) {
    const key = draftKey(project, number);
    if (useStore.getState().guides[key]?.writing) {
        return;
    }
    const done = (written: { guide: Guide } | { problem: GuideProblem }) =>
        useStore.setState((state) => ({
            guides: withGuideHeld(state.guides, key, (held) => writeDone(held, written)),
            // A guide written anew starts at its first step.
            guideAt: "guide" in written ? without(state.guideAt, [key]) : state.guideAt,
        }));
    useStore.setState((state) => ({ guides: withGuideHeld(state.guides, key, writingStarted) }));
    try {
        done({ guide: await api.projectReviewGuideWrite(project, number) });
    } catch (error) {
        done({ problem: { reading: false, said: problemOf(error) } });
    }
}

/**
 * What a `new` link changes: New task opens on its box, which takes the link's text if it held
 * nothing, and otherwise keeps what was typed with the link waiting beside it (`linkArrived`).
 * Nothing is sent, and nothing is made.
 */
function linkFilled(state: State, link: NewLink, ignored: string[]): Partial<State> {
    const home = linkHome(link);
    const at = (state.linkLanded?.at ?? 0) + 1;
    const typed = (state.newTaskDrafts[home] ?? NO_DRAFT).text;
    const { agent, model } = link;
    const { text, linked } = linkArrived(typed, { text: link.text, agent, model, ignored, at });
    return {
        newTaskDrafts: withDraft(state.newTaskDrafts, home, { text }),
        newTaskLinked: withEntry(state.newTaskLinked, home, linked),
        linkLanded: { home, at },
        ...NOTHING_ON_SCREEN,
        reviewing: null,
        draftProject: home,
    };
}

/**
 * What editing box `project`'s draft changes: the draft, and the link placed in it let go once
 * the box is emptied by hand (`linkEmptied`), so that its note does not come back over what is
 * typed next.
 */
function newTaskEdited(state: State, project: string, change: Partial<Draft>): Partial<State> {
    const drafts = withDraft(state.newTaskDrafts, project, change);
    const before = (state.newTaskDrafts[project] ?? NO_DRAFT).text;
    const after = (drafts[project] ?? NO_DRAFT).text;
    if (!linkEmptied(before, after, state.newTaskLinked[project] ?? null)) {
        return { newTaskDrafts: drafts };
    }
    return { newTaskDrafts: drafts, newTaskLinked: withEntry(state.newTaskLinked, project, null) };
}

/** What changing the words New holds for `place` changes: those of a repository are New task's. */
function newWordsEdited(state: State, place: NewPlace, change: Partial<Draft>): Partial<State> {
    return place.task === undefined
        ? newTaskEdited(state, place.home, change)
        : { newSessionDrafts: withDraft(state.newSessionDrafts, place.task, change) };
}

/** That something started at `place` was said until its box is written in again. */
function startSaid(state: State, place: NewPlace): Partial<State> {
    const key = placeKey(place);
    return state.newStarted[key]?.known === "there"
        ? { newStarted: withEntry(state.newStarted, key, null) }
        : {};
}

/**
 * What choosing `place` in New changes. The words go along, with what is chosen of the agent
 * (`goesAlong`): what was just typed first, and what stood in that place's box under it. Unless they
 * are to `stay` where they are.
 */
function newPlaceTaken(state: State, place: NewPlace, words?: "stay"): Partial<State> {
    const from = placeShown(state.phoneNew, state.projects);
    if (words === "stay" || !goesAlong(state, from, place)) {
        return { phoneNew: place };
    }
    const both = joined(wordsAt(state, from), wordsAt(state, place));
    const left = newWordsEdited(state, from, NO_DRAFT);
    return {
        phoneNew: place,
        ...left,
        ...newWordsEdited({ ...state, ...left }, place, both),
        newChoices: choicesAlong(state.newChoices, from, place),
    };
}

/** What taking the link beside box `home` changes (`linkTaken`); nothing with none there. */
function linkTakenIn(state: State, home: string, how: LinkTake): Partial<State> {
    const linked = state.newTaskLinked[home];
    if (linked === undefined) {
        return {};
    }
    const typed = (state.newTaskDrafts[home] ?? NO_DRAFT).text;
    const taken = linkTaken(typed, linked, how);
    return {
        newTaskDrafts: withDraft(state.newTaskDrafts, home, { text: taken.text }),
        newTaskLinked: withEntry(state.newTaskLinked, home, taken.linked),
    };
}

/** What putting a message into a new chat's box changes: the new-task view, for a chat. */
function chatStartedWith(state: State, message: string): Partial<State> {
    const draft = state.newTaskDrafts[CHATS] ?? NO_DRAFT;
    return {
        newTaskDrafts: withDraft(state.newTaskDrafts, CHATS, {
            text: withMessage(draft.text, message),
        }),
        ...NOTHING_ON_SCREEN,
        reviewing: null,
        draftProject: CHATS,
    };
}

/**
 * What is kept of pull requests by `draftKey` (drafts, guides, the step each guide is at), of
 * the repositories still listed only.
 */
function draftsListed<T>(drafts: Record<string, T>, projects: Project[]): Record<string, T> {
    const listed = new Set(projects.map((project) => project.name));
    const kept = (key: string) => listed.has(projectOfDraft(key));
    if (Object.keys(drafts).every(kept)) {
        return drafts;
    }
    return Object.fromEntries(Object.entries(drafts).filter(([key]) => kept(key)));
}

/** The pull requests on screen, if their repository is still listed. */
function reviewingListed(reviewing: Reviewing | null, projects: Project[]): Reviewing | null {
    const listed = projects.some((project) => project.name === reviewing?.project);
    return listed ? reviewing : null;
}

/** What to show when `target` is about to be removed, if the session on screen goes with it. */
function leftForRemoval(state: State, target: RemoveTarget): Partial<State> {
    const project = state.projects.find((candidate) => candidate.name === target.project);
    const tasks = (project?.tasks ?? []).filter(
        (task) => target.task === null || task.name === target.task,
    );
    const sessionIds = tasks.flatMap((task) => task.sessions.map((session) => session.id));
    // A repository on its way out is no place for a new task: the first other one is.
    const other = state.projects.find((candidate) => candidate.name !== target.project);
    const elsewhere = target.task === null ? (other?.name ?? null) : target.project;
    // Its pull requests on screen go with it, as a session of it would.
    const reviewsGo = target.task === null && state.reviewing?.project === target.project;
    return {
        ...leaving(state, sessionIds, elsewhere),
        ...(reviewsGo ? { reviewing: null, draftProject: elsewhere } : {}),
    };
}

/** What the window says of what in Swarmed's configuration could not be understood. */
export function configProblemsSaid(problems: string[]): string {
    return `Swarmed works with what it understood of its configuration. It could not understand this: ${problems.join(" ")}`;
}

/** Has the core keep something it checks first; what is wrong with it, or nothing once `taken`. */
async function kept<T>(save: () => Promise<T>, taken: (kept: T) => void) {
    try {
        taken(await save());
        return null;
    } catch (error) {
        return String(error);
    }
}

/**
 * Puts a picked element's token where it goes: into the box of a session on screen, in any
 * pane, at its caret, which the box does once it is shown in place of its terminal; into
 * another session's draft, at its end.
 */
function placedPick(
    state: Pick<State, "panes" | "terminalsOpen" | "drafts" | "editDraft">,
    set: (change: Partial<State>) => void,
    sessionId: number,
    token: string,
) {
    if (state.panes.includes(sessionId)) {
        const terminalsOpen = withoutIds(state.terminalsOpen, [sessionId]);
        set({ terminalsOpen, pickWaiting: { sessionId, text: token } });
        return;
    }
    const text = state.drafts[sessionId]?.text ?? "";
    state.editDraft(sessionId, { text: withElementToken(text, text.length, token).value });
}

/** The text of what waits for `sessionId` (a command, a quote), which `forget` then drops. */
function taken(
    waiting: { sessionId: number; text: string } | null,
    sessionId: number,
    forget: () => void,
) {
    if (waiting === null || waiting.sessionId !== sessionId) {
        return null;
    }
    forget();
    return waiting.text;
}

/**
 * What waits for a box, a prompt or a run of voice input, unless that box is the box of one of
 * `sessionIds`, which go.
 */
function promptKept<T extends { into: PromptBox }>(
    waiting: T | null,
    sessionIds: number[],
): T | null {
    return typeof waiting?.into === "number" && sessionIds.includes(waiting.into) ? null : waiting;
}

/** The text of `target`'s message box. */
function boxText(state: State, target: DictationTarget): string {
    const drafts = "session" in target ? state.drafts[target.session] : undefined;
    const draft = "newTask" in target ? state.newTaskDrafts[target.newTask] : drafts;
    return (draft ?? NO_DRAFT).text;
}

/**
 * Keeps what changed of voice input, and asks the app for what it needs: a run started, which
 * takes the notice of the last away, or stopped. A run the app would not start, or stop, is
 * said under its box and ended here, as it never will be by the app.
 */
function dictationChanged(api: Api, change: DictationChange) {
    if (change.dictation !== useStore.getState().dictation) {
        const notice = change.start ? { dictationNotice: null } : {};
        useStore.setState({ dictation: change.dictation, ...notice });
    }
    const failed = (error: unknown) => {
        dictationHeardBy(api, { kind: "failed", reason: problemOf(error) });
        dictationHeardBy(api, { kind: "ended" });
    };
    if (change.start) {
        api.dictationStart().catch(failed);
    }
    if (change.stop) {
        api.dictationStop().catch(() => dictationHeardBy(api, { kind: "ended" }));
    }
}

/**
 * Takes in what a run of voice input says (`heard`): its words written into its box's draft,
 * with what the run makes of them in the same change, so the box sees both at once; what it
 * could not do said; and a run asked for while it ended started.
 */
function dictationHeardBy(api: Api, event: DictationEvent) {
    const state = useStore.getState();
    const { run } = state.dictation;
    const said = dictationHeard(state.dictation, event, run ? boxText(state, run.target) : "");
    useStore.setState((now) => ({
        dictation: said.dictation,
        ...(said.notice === null ? {} : { dictationNotice: said.notice }),
        ...(said.text === null ? {} : boxWritten(now, said.text.target, said.text.value)),
    }));
    if (said.start !== null) {
        state.dictate(api, said.start);
    }
}

/** What writing `text` into `target`'s message box changes: its draft, as typing does. */
function boxWritten(state: State, target: DictationTarget, text: string): Partial<State> {
    return "session" in target
        ? { drafts: withDraft(state.drafts, target.session, { text }) }
        : { newTaskDrafts: withDraft(state.newTaskDrafts, target.newTask, { text }) };
}

/**
 * Lets go of what holding the key to talk started: an ask no box took yet, and the run it
 * started, which stops.
 */
function dictationLetGo(api: Api) {
    if (useStore.getState().dictationAsked?.byHold === true) {
        useStore.setState({ dictationAsked: null });
    }
    dictationChanged(api, letGo(useStore.getState().dictation));
}

/** The state with the caret of `target`'s box noted; the same state where nothing changes. */
function caretNotedIn(state: State, target: DictationTarget, at: number): State | Partial<State> {
    const dictation = caretNoted(state.dictation, target, at);
    return dictation === state.dictation ? state : { dictation };
}

/** The run asked for box `into`, forgotten once taken; `null` if none was asked for it. */
function dictationAskTaken(into: PromptBox): { byHold: boolean } | null {
    const waiting = useStore.getState().dictationAsked;
    if (waiting === null || waiting.into !== into) {
        return null;
    }
    useStore.setState({ dictationAsked: null });
    return { byHold: waiting.byHold };
}

/**
 * What asking the message box on screen for a run of voice input changes: the ask waits for
 * that box, and a session's box takes its terminal's place, as for a prompt. Nothing with no
 * box on screen.
 */
function dictationAskPut(state: State, byHold: boolean): Partial<State> {
    const into = promptBox(state);
    if (into === null) {
        return {};
    }
    const terminalsOpen =
        into === "new-task" ? state.terminalsOpen : withoutIds(state.terminalsOpen, [into]);
    return { terminalsOpen, dictationAsked: { into, byHold } };
}

/** What opening or closing the search changes: with `words`, they are what it searches for. */
function searchShown(open: boolean, words: string | undefined): Partial<State> {
    return words === undefined ? { searchOpen: open } : { searchOpen: open, searchWords: words };
}

/** The prompt waiting for box `into`, forgotten once taken; `null` if none waits for it. */
function promptTaken(
    waiting: State["promptWaiting"],
    into: PromptBox,
    forget: () => void,
): string | null {
    if (waiting === null || waiting.into !== into) {
        return null;
    }
    forget();
    return waiting.text;
}

/**
 * What putting prompt `text` into the box on screen changes: it waits for that box, and a
 * session's box takes its terminal's place, as a quote's does. Nothing with no box on screen.
 */
function promptPut(state: State, text: string): Partial<State> {
    const into = promptBox(state);
    if (into === null) {
        return {};
    }
    const terminalsOpen =
        into === "new-task" ? state.terminalsOpen : withoutIds(state.terminalsOpen, [into]);
    return { terminalsOpen, promptWaiting: { into, text } };
}

/**
 * The folded tasks once session `sessionId` is opened: its task unfolds to show its row. Not
 * for the session that has the focus already: its task is folded because the user folded it.
 */
function foldedOnOpening(state: State, sessionId: number): number[] {
    return state.selectedSessionId === sessionId
        ? state.foldedTasks
        : unfoldedFor(state.foldedTasks, state.projects, sessionId);
}

/**
 * The Snoozed folds open once session `sessionId` is opened: its task's, if it is snoozed, to
 * show its row. Not for the session that has the focus already, as for its task's fold.
 */
function snoozedOnOpening(state: State, sessionId: number): number[] {
    return state.selectedSessionId === sessionId
        ? state.snoozedShown
        : snoozedShownFor(state.snoozedShown, state.projects, sessionId, state.snoozeNow);
}

/**
 * What changes when the snoozes are looked at again, now: a session whose time came wakes, and
 * its task unfolds to show it.
 */
function wokenNow(state: State): Partial<State> {
    const now = Date.now();
    const { projects } = state;
    const before = { projects, now: state.snoozeNow };
    return {
        snoozeNow: now,
        foldedTasks: foldedWhenSnoozed(state.foldedTasks, before, { projects, now }),
    };
}

/**
 * The palette of `target` open, and what hid its row unfolded; a repository unfolded for it
 * stays so, as one the user unfolded does.
 */
function highlightingIn(state: State, target: HighlightTarget | null): Partial<State> {
    if (target === null) {
        return { highlighting: null };
    }
    const { folded, foldedTasks, doneShown } = state;
    const folds = foldsShowing({ folded, foldedTasks, doneShown }, state.projects, target);
    if (folds.folded !== folded) {
        writeStored(FOLDED, JSON.stringify(folds.folded));
    }
    return { ...folds, highlighting: target };
}

/** The Done groups unfolded so that the session on screen has its row in view. */
function doneInView(state: State): Partial<State> {
    const id = state.selectedSessionId;
    return id === null ? {} : { doneShown: doneShownFor(state.doneShown, state.projects, id) };
}

/**
 * Puts a task away and reads the tree again; what went wrong on the way is said. The session
 * on screen keeps its row in view: the Done group it went into unfolds.
 */
async function putTaskAway(
    api: Api,
    { project, task, closeWorkers }: { project: string; task: string; closeWorkers: boolean },
    store: Pick<State, "refresh" | "report"> & { keepInView(): void },
) {
    const passedOver = await api.taskDone(project, task, closeWorkers);
    await store.refresh(api);
    store.keepInView();
    if (passedOver.length > 0) {
        store.report(`Put away, though not everything went as set up: ${passedOver.join("; ")}`);
    }
}

/** The latest read of each repository's actions asked for (`readActions`), by its name. */
const actionReads = new Map<string, number>();

/**
 * Reads repository `project`'s actions into `actionsOf`, unless another read of them was asked
 * for meanwhile, whose answer is the one kept. A read that fails leaves what was read before,
 * or none, so that nothing waits for it.
 */
async function actionsRead(api: Api, project: string): Promise<void> {
    const asked = (actionReads.get(project) ?? 0) + 1;
    actionReads.set(project, asked);
    const keep = (actions: (known: Action[] | undefined) => Action[]) => {
        if (actionReads.get(project) === asked) {
            useStore.setState((state) => ({
                actionsOf: { ...state.actionsOf, [project]: actions(state.actionsOf[project]) },
            }));
        }
    };
    try {
        const offered = await api.actions(project);
        keep(() => offered);
    } catch (error) {
        useStore.getState().report(error);
        keep((known) => known ?? []);
    }
}

/** How many sessions opened last are kept, for the palette to list. */
export const RECENT_SESSIONS = 10;

/** The sessions opened last, with `sessionId` first now, `RECENT_SESSIONS` at most. */
function withRecent(recent: number[], sessionId: number): number[] {
    if (recent[0] === sessionId) {
        return recent;
    }
    return [sessionId, ...recent.filter((id) => id !== sessionId)].slice(0, RECENT_SESSIONS);
}

/**
 * What opening session `sessionId` into `panes` changes: it has the focus, and its row is in
 * view, a folded task, its Done group and its Snoozed fold unfolding to show it. A session takes
 * the centre back from a repository's pull requests. A sub-agent shown stays only in a pane
 * that stays, and not in the session opened, which shows itself again. It is the one opened
 * last.
 */
function openedIn(state: State, sessionId: number, panes: number[]): Partial<State> {
    return {
        selectedSessionId: sessionId,
        recentSessions: withRecent(state.recentSessions, sessionId),
        panes,
        subView: subViewKept(state.subView, panes, sessionId),
        reviewing: null,
        foldedTasks: foldedOnOpening(state, sessionId),
        doneShown: doneShownFor(state.doneShown, state.projects, sessionId),
        snoozedShown: snoozedOnOpening(state, sessionId),
    };
}

/**
 * What taking session `sessionId` out of the split changes: its pane goes, and a focus it had
 * passes to a neighbour. Nothing, for a session in no pane or in the last one.
 */
function takenOut(state: State, sessionId: number): Partial<State> {
    if (state.panes.length < 2 || !state.panes.includes(sessionId)) {
        return {};
    }
    const after = withoutSessions(state.panes, state.selectedSessionId, [sessionId]);
    return {
        panes: after.panes,
        selectedSessionId: after.focused,
        subView: subViewKept(state.subView, after.panes),
    };
}

/** The sessions whose terminal is shown, with `sessionId`'s too; the same list if it was. */
function withTerminal(terminalsOpen: number[], sessionId: number): number[] {
    return terminalsOpen.includes(sessionId) ? terminalsOpen : [...terminalsOpen, sessionId];
}

/**
 * How many side chats were opened. Only ever goes up, so that a chat opened again after one was
 * closed never takes an answer to a question asked in that one.
 */
let sidesOpened = 0;

/** Asks `question` in session `sessionId`'s side chat, opened if it is not (`askSide`). */
async function sideAsk(api: Api, sessionId: number, question: string) {
    const { openSide } = useStore.getState();
    openSide(sessionId);
    const before = useStore.getState().sideChats;
    const asked = sideAsked(before, sessionId, question);
    const chat = before[sessionId];
    if (asked === before || !chat) {
        return;
    }
    useStore.setState({ sideChats: asked });
    const { opened, turns } = chat;
    const taken = (change: (chats: SideChats) => SideChats) =>
        useStore.setState((state) => ({ sideChats: change(state.sideChats) }));
    try {
        const earlier = sideTurnsSaid(turns);
        const said = await api.sessionSideQuestion(sessionId, earlier, question.trim());
        taken((chats) => sideAnswered(chats, sessionId, opened, said));
    } catch (error) {
        taken((chats) => sideRefused(chats, sessionId, opened, problemOf(error)));
    }
}

/** Keeps session `sessionId`'s side chat as a fork and opens it, once (`keepSide`). */
async function sideKeep(api: Api, sessionId: number) {
    const { sideChats, refresh, open, closeSide, report } = useStore.getState();
    const chat = sideChats[sessionId];
    if (!(chat && sideKeepable(chat))) {
        return;
    }
    const { opened } = chat;
    const keeping = (now: boolean) =>
        useStore.setState((state) => ({
            sideChats: sideKeeping(state.sideChats, sessionId, opened, now),
        }));
    keeping(true);
    try {
        const fork = await api.sessionSideKeep(sessionId, sideTurnsSaid(chat.turns));
        await refresh(api);
        await open(api, fork.id);
        // Only the chat that was kept: one opened again meanwhile is not the user's to lose.
        if (useStore.getState().sideChats[sessionId]?.opened === opened) {
            closeSide(api, sessionId);
        }
    } catch (error) {
        keeping(false);
        report(error);
    }
}

/**
 * How many renames were asked for. Only ever goes up, so that a title never takes a count it
 * has seen for a new request, even once `renameAsked` was cleared for a session that went.
 */
let renamesAsked = 0;

/**
 * Shows session `sessionId` in its pane as the user opened it there: marks it read, if its
 * conversation is what they see (`readInPane`), and reads its history (`historyRead`).
 */
async function shown(api: Api, sessionId: number) {
    readInPane(api, sessionId);
    await historyRead(api, sessionId);
}

/** Reads session `sessionId`'s history, unless that was read already or is being read. */
async function historyRead(api: Api, sessionId: number) {
    if (useStore.getState().events[sessionId] || loading.has(sessionId)) {
        return;
    }
    try {
        const { events, upto } = await readHistory(api, sessionId);
        useStore.setState((state) => ({
            events: { ...state.events, [sessionId]: events },
            historyUpto: { ...state.historyUpto, [sessionId]: upto },
            subAgents: { ...state.subAgents, [sessionId]: subAgentsIn(events) },
            halfAnswers: answersWaiting(state.halfAnswers, sessionId, events),
            lostAnswers: without(state.lostAnswers, [sessionId]),
            answersGoing: goingAfterRead(state.answersGoing, sessionId, events),
        }));
    } catch (error) {
        useStore.getState().report(error);
    }
}

/** A read of what a session waits on that is under way. */
interface AskedRead {
    done: Promise<void>;
    /** What was heard of the session since the read began, which its answer may not hold. */
    heard: SessionEvent[];
    /** Whether events were dropped since, so that `heard` is not all there was. */
    lagged: boolean;
}

const askedReads = new Map<number, AskedRead>();

/** Reads what session `sessionId` waits on, once however many ask, unless that is known. */
function askedFollowed(api: Api, sessionId: number): Promise<void> {
    if (useStore.getState().asked[sessionId]) {
        return Promise.resolve();
    }
    const under = askedReads.get(sessionId);
    if (under) {
        return under.done;
    }
    const read: AskedRead = { done: Promise.resolve(), heard: [], lagged: false };
    askedReads.set(sessionId, read);
    read.done = askedTaken(api, sessionId, read).finally(() => {
        // Gone meanwhile, the session may be back and being read anew.
        if (askedReads.get(sessionId) === read) {
            askedReads.delete(sessionId);
        }
    });
    return read.done;
}

/** Reads what session `sessionId` waits on and keeps it, unless the session went meanwhile. */
async function askedTaken(api: Api, sessionId: number, read: AskedRead) {
    let asked: SessionHistory | null = null;
    while (asked === null) {
        read.heard = [];
        read.lagged = false;
        const answer = await api.sessionEvents(sessionId, true);
        asked = read.lagged ? null : read.heard.reduce(askedAfter, answer as SessionHistory | null);
    }
    if (askedReads.get(sessionId) !== read) {
        return;
    }
    const known = asked;
    useStore.setState((state) => ({
        asked: { ...state.asked, [sessionId]: known },
        halfAnswers: answersWaiting(state.halfAnswers, sessionId, known.events),
        lostAnswers: without(state.lostAnswers, [sessionId]),
        answersGoing: goingAfterRead(state.answersGoing, sessionId, known.events),
    }));
}

/** Forgets what sessions wait on: a session `ids` names is gone. */
function askedForgotten(state: State, ids: number[]): Pick<State, "asked"> {
    for (const id of ids) {
        askedReads.delete(id);
    }
    return { asked: without(state.asked, ids) };
}

/** What showing one session at a time (`one`) changes: the focused one stays, any other leaves. */
function onePaneShown(state: State, one: boolean): Partial<State> {
    if (!one) {
        return { onePane: false };
    }
    const { panes, focused } = focusedAlone({
        panes: state.panes,
        focused: state.selectedSessionId,
    });
    return {
        onePane: true,
        panes,
        selectedSessionId: focused,
        subView: subViewKept(state.subView, panes),
    };
}

/** What focusing the pane of session `sessionId` changes: nothing, if it is in no pane. */
function paneFocused(state: State, sessionId: number): Partial<State> {
    return state.panes.includes(sessionId) ? { selectedSessionId: sessionId } : {};
}

/**
 * Turns split view over as `toggleSplit` says, and shows session `next` if it was put beside
 * the focused one.
 */
async function splitTurned(api: Api, next: number | null) {
    const { panes: before, selectedSessionId } = useStore.getState();
    const panes = splitToggled(before, selectedSessionId, next);
    if (panes === before) {
        return;
    }
    useStore.setState((state) => ({ panes, subView: subViewKept(state.subView, panes) }));
    if (next !== null && panes.includes(next)) {
        await shown(api, next);
    }
}

/**
 * Places session `sessionId` after the pane of `caller` as `placeBeside` says, and reads its
 * history. The user did not open it: it is marked read only if the window is being looked at
 * (`readIfSeen`), as an answer in a pane is.
 */
async function placedBeside(api: Api, caller: number, sessionId: number) {
    const { projects, panes, windowed, windowOf, onePane } = useStore.getState();
    // A session's own window holds that session alone, and one in a window is not put in a pane.
    const placeable = windowOf === null && !onePane && !windowed.includes(sessionId);
    const known = placeable && findSession(projects, sessionId) !== undefined;
    const placed = known ? besideCaller(panes, caller, sessionId) : panes;
    if (placed === panes) {
        return;
    }
    useStore.setState({ panes: placed });
    await historyRead(api, sessionId);
    readIfSeen(api);
}

/**
 * Opens session `sessionId` into the panes `placing` makes of them, and shows it there, unless
 * it is shown elsewhere (`shownElsewhere`).
 */
async function openedWith(
    api: Api,
    sessionId: number,
    placing: (panes: number[], focused: number | null, id: number) => number[],
) {
    if (shownElsewhere(api, useStore.getState(), sessionId)) {
        return;
    }
    useStore.setState((state) => {
        const place = state.onePane ? opened : placing;
        return openedIn(state, sessionId, place(state.panes, state.selectedSessionId, sessionId));
    });
    await shown(api, sessionId);
}

/** Docks the session of this window back as `dockBack` says; nothing in the main window. */
async function dockedBack(api: Api) {
    const { windowOf, drafts, report } = useStore.getState();
    if (windowOf !== null) {
        await api.sessionWindowDock(windowOf, drafts[windowOf] ?? null, true).catch(report);
    }
}

/**
 * Shows session `sessionId` where it is instead of opening it here, if it is elsewhere: from
 * the main window, a session in a window of its own has its window brought forward; from a
 * session's own window, any other session is shown where it is, its window or the main one,
 * as a clicked notice is. Whether it was.
 */
function shownElsewhere(api: Api, state: State, sessionId: number): boolean {
    const { windowOf, windowed, report } = state;
    if (windowOf !== null && windowOf !== sessionId) {
        api.sessionShow(sessionId).catch(report);
        return true;
    }
    if (windowOf === null && windowed.includes(sessionId)) {
        void windowForward(api, sessionId);
        return true;
    }
    return false;
}

/**
 * Brings session `sessionId`'s own window forward. One that is no longer there, gone before the
 * main window heard of it, is never opened again from here: the session opens in a pane.
 */
async function windowForward(api: Api, sessionId: number) {
    try {
        if (await api.sessionWindowForward(sessionId)) {
            return;
        }
    } catch (error) {
        useStore.getState().report(error);
        return;
    }
    useStore.setState((state) => ({ windowed: windowClosed(state.windowed, sessionId) }));
    await useStore.getState().open(api, sessionId);
}

/**
 * What popping session `sessionId` out of the main window changes there (`poppedOut`): its pane
 * goes, a focus it had passes to a neighbour, and it is listed as windowed. Once no pane is left,
 * the centre moves to the new-task view of its repository, as when a session goes. Its draft is
 * taken out, to go with it.
 */
function poppedOutHere(state: State, sessionId: number): Partial<State> {
    const placed = poppedOut(state.panes, state.selectedSessionId, state.windowed, sessionId);
    const drafts = without(state.drafts, [sessionId]);
    if (placed.panes.length > 0) {
        const subView = subViewKept(state.subView, placed.panes);
        const { panes, focused, windowed } = placed;
        return { panes, selectedSessionId: focused, windowed, subView, drafts };
    }
    const draftProject = draftLeftFor(state, sessionId, undefined);
    return { ...NOTHING_ON_SCREEN, windowed: placed.windowed, drafts, draftProject };
}

/**
 * Pops session `sessionId` out as `popOut` says, its draft handed over to its window. Its draft
 * stays here if its window was there already, which takes none; if the window cannot open, the
 * session is back on screen here with its draft in its box, and the reason is said.
 */
async function poppedOutOf(api: Api, sessionId: number) {
    const before = useStore.getState();
    if (before.windowOf !== null || !findSession(before.projects, sessionId)) {
        return;
    }
    const draft = before.drafts[sessionId] ?? null;
    useStore.setState((state) => poppedOutHere(state, sessionId));
    try {
        const opened = await api.sessionWindowOpen(sessionId, draft);
        if (!opened && draft !== null) {
            useStore.getState().putDraftBack(sessionId, draft);
        }
    } catch (error) {
        useStore.setState((state) => ({ windowed: windowClosed(state.windowed, sessionId) }));
        if (draft !== null) {
            useStore.getState().putDraftBack(sessionId, draft);
        }
        await useStore.getState().open(api, sessionId);
        useStore.getState().report(error);
    }
}

/**
 * Closes the own windows of the windowed sessions the tree read now no longer has: closed,
 * deleted, or their task or repository removed or put away here, which the core tells no other
 * window of this process. Each is no longer windowed, and nothing of it is handed back.
 */
function windowsOfGone(api: Api, state: State) {
    const gone = state.windowed.filter((id) => !findSession(state.projects, id));
    if (gone.length === 0) {
        return;
    }
    useStore.setState({ windowed: state.windowed.filter((id) => !gone.includes(id)) });
    for (const id of gone) {
        api.sessionWindowDock(id, null, false).catch(state.report);
    }
}

/**
 * Tells the sessions' own windows that this one saved the configuration, so that they read it
 * again: the core publishes nothing for a save of its own process's.
 */
function toldWindows(api: Api) {
    api.configurationSaved().catch(() => {});
}

/**
 * What the main window does once session `session`'s own window went: it is no longer
 * windowed, the draft its window handed back goes into its box, unless something was written
 * there meanwhile, and it opens here if it was docked back (`open`). Nothing of a session that
 * went with its window.
 */
async function windowWent(api: Api, { session, open }: WindowClosed) {
    useStore.setState((state) => ({ windowed: windowClosed(state.windowed, session) }));
    const draft = await api.sessionWindowDraft(session).catch(() => null);
    const store = useStore.getState();
    if (!findSession(store.projects, session)) {
        return;
    }
    if (draft !== null) {
        store.putDraftBack(session, draft);
    }
    if (open) {
        await store.open(api, session);
    }
}

/** Opens the existing composer only for a plan that still awaits the user's decision. */
function planProposed(state: State, id: number, requestId: string): Partial<State> {
    const revision = { requestId };
    return revisionPending(state.events[id], revision)
        ? {
              planRevisions: withEntry(state.planRevisions, id, revision),
              terminalsOpen: withoutIds(state.terminalsOpen, [id]),
          }
        : {};
}

/** Replaces or clears an intent, refusing to restore one after its request has gone. */
function planRevisionSet(state: State, id: number, revision: PlanRevision | null): Partial<State> {
    const kept = revisionPending(state.events[id], revision ?? undefined) ? revision : null;
    return { planRevisions: withEntry(state.planRevisions, id, kept) };
}

export const useStore = create<State>((set, get) => ({
    projects: [],
    load: "loading",
    selectedSessionId: null,
    panes: [],
    arrangement: readArrangement(),
    windowed: [],
    windowOf: null,
    draftProject: null,
    drafts: {},
    planRevisions: {},
    proposePlanChanges: (sessionId, requestId) =>
        set((state) => planProposed(state, sessionId, requestId)),
    setPlanRevision: (sessionId, revision) =>
        set((state) => planRevisionSet(state, sessionId, revision)),
    halfAnswers: {},
    holdAnswer: (sessionId, requestId, asking) =>
        set((state) => ({
            halfAnswers: answerHeld(state.halfAnswers, sessionId, requestId, asking),
        })),
    answersGoing: {},
    answerGoes: (sessionId, requestId, pressed) =>
        set(({ answersGoing }) => ({
            answersGoing: {
                ...answersGoing,
                [sessionId]: { ...answersGoing[sessionId], [requestId]: { pressed, is: "sent" } },
            },
        })),
    answerStands: (sessionId, requestId, is) =>
        set((state) => ({
            answersGoing: goingStands(state.answersGoing, sessionId, requestId, is),
        })),
    lostAnswers: {},
    answerLost: (api, sessionId, requestId) => {
        set(({ lostAnswers }) => ({
            lostAnswers: {
                ...lostAnswers,
                [sessionId]: [...(lostAnswers[sessionId] ?? []), requestId],
            },
        }));
        doubted(api, sessionId);
    },
    doubtSession: (api, sessionId) => doubted(api, sessionId),
    compactKeeps: {},
    editCompactKeep: (sessionId, text) =>
        set((state) => ({ compactKeeps: withText(state.compactKeeps, sessionId, text) })),
    editDraft: (sessionId, change) =>
        set((state) => ({ drafts: withDraft(state.drafts, sessionId, change) })),
    putDraftBack: (sessionId, unsent) =>
        set((state) => {
            const now = state.drafts[sessionId] ?? NO_DRAFT;
            return { drafts: withDraft(state.drafts, sessionId, putBack(now, unsent)) };
        }),
    recalls: {},
    noteRecall: (sessionId, browsing) =>
        set((state) => ({ recalls: withRecall(state.recalls, sessionId, browsing) })),
    sideChats: {},
    openSide: (sessionId) =>
        set((state) => ({ sideChats: sideOpened(state.sideChats, sessionId, ++sidesOpened) })),
    editSideDraft: (sessionId, draft) =>
        set((state) => ({ sideChats: sideDrafted(state.sideChats, sessionId, draft) })),
    askSide: (api, sessionId, question) => sideAsk(api, sessionId, question),
    keepSide: (api, sessionId) => sideKeep(api, sessionId),
    closeSide: (api, sessionId) => {
        const asking = get().sideChats[sessionId]?.asking != null;
        set((state) => ({ sideChats: without(state.sideChats, [sessionId]) }));
        if (asking) {
            api.sessionSideStop(sessionId).catch(get().report);
        }
    },
    appContexts: {},
    keepAppContext: (sessionId, toolUseId, context) =>
        set((state) => ({
            appContexts: contextsWith(state.appContexts, sessionId, toolUseId, context),
        })),
    takeAppContexts: (sessionId) => {
        const { taken, rest } = contextsTaken(get().appContexts, sessionId);
        set({ appContexts: rest });
        return taken;
    },
    putAppContextsBack: (sessionId, contexts) =>
        set((state) => ({ appContexts: contextsBack(state.appContexts, sessionId, contexts) })),
    appsAllowed: [],
    allowApps: (key) => set((state) => ({ appsAllowed: withAllowed(state.appsAllowed, key) })),
    scrolls: {},
    keepScroll: (sessionId, key, spot) => set((state) => keptScroll(state, sessionId, key, spot)),
    latestAsked: {},
    askLatest: (place) =>
        set((state) => ({
            latestAsked: { ...state.latestAsked, [place]: (state.latestAsked[place] ?? 0) + 1 },
        })),
    workersShown: [],
    toggleWorkersShown: (sessionId) =>
        set((state) => ({ workersShown: toggledId(state.workersShown, sessionId) })),
    openMessages: {},
    toggleMessage: (place, key) =>
        set((state) => ({ openMessages: withMessageToggled(state.openMessages, place, key) })),
    newTaskDrafts: {},
    editNewTaskDraft: (project, change) => set((state) => newTaskEdited(state, project, change)),
    newTaskIssues: {},
    linkIssue: (project, link) =>
        set((state) => ({ newTaskIssues: withIssue(state.newTaskIssues, project, link) })),
    startFromIssue: (project, issue, source) =>
        set((state) => {
            const link = issueLink(issue, source);
            const draft = state.newTaskDrafts[project] ?? NO_DRAFT;
            const before = state.newTaskIssues[project] ?? null;
            const text = withIssuePrompt(draft.text, before, link.prompt);
            return {
                newTaskDrafts: withDraft(state.newTaskDrafts, project, { text }),
                newTaskIssues: withIssue(state.newTaskIssues, project, link),
                issuesOf: null,
                reviewing: null,
                ...NOTHING_ON_SCREEN,
                draftProject: project,
            };
        }),
    newTaskLinked: {},
    linkLanded: null,
    takeLink: (home, how) => set((state) => linkTakenIn(state, home, how)),
    linkAsk: null,
    askAboutLink: (ask) => set({ linkAsk: ask }),
    linkHeld: null,
    dismissHeldLink: () => set({ linkHeld: null }),
    linkMoved: false,
    noteUserInput: () => set({ linkMoved: false }),
    issuesOf: null,
    showIssues: (target) => set({ issuesOf: target }),
    memoriesOf: null,
    showMemories: (project) => set({ memoriesOf: project }),
    outsideOf: null,
    showOutside: (scope) => set({ outsideOf: scope }),
    reviewing: null,
    showReviews: (project) => set((state) => reviewsShown(state, project)),
    reviewBack: (api) => backFromReviews(api),
    reviewViews: {},
    setReviewView: (project, change) =>
        set((state) => ({ reviewViews: withReviewView(state.reviewViews, project, change) })),
    reviewDrafts: {},
    editReviewDraft: (key, head, edit) =>
        set((state) => ({ reviewDrafts: withReviewDraft(state.reviewDrafts, key, head, edit) })),
    clearReviewDraft: (key) =>
        set((state) => ({ reviewDrafts: without(state.reviewDrafts, [key]) })),
    guides: {},
    readGuide: (api, project, number) => readGuideOf(api, project, number),
    writeGuide: (api, project, number) => writeGuideOf(api, project, number),
    guideAt: {},
    stepGuide: (key, by, count) =>
        set((state) => ({ guideAt: withGuideStep(state.guideAt, key, by, count) })),
    startChatWith: (message) => set((state) => chatStartedWith(state, message)),
    newTaskPulls: {},
    linkPull: (project, link) =>
        set((state) => ({ newTaskPulls: withEntry(state.newTaskPulls, project, link) })),
    startFromPull: (project, link) => set((state) => startedFromPull(state, project, link)),
    events: {},
    historyUpto: {},
    asked: {},
    subAgents: {},
    subView: null,
    openSub: async (api, sessionId, id) => {
        await get().open(api, sessionId);
        set({ subView: { sessionId, id } });
    },
    closeSub: () => set({ subView: null }),
    edits: {},
    stackChanges: {},
    noteStackChange: (taskId, change) =>
        set((state) => ({ stackChanges: withEntry(state.stackChanges, taskId, change) })),
    commitDrafts: {},
    editCommitDraft: (taskId, message) =>
        set((state) => ({ commitDrafts: withCommitDraft(state.commitDrafts, taskId, message) })),
    publish: (api, target, act, pastHook) => published(api, target, act, pastHook),
    publishHooks: {},
    readPublishHooks: (api, target) => readPublishHooksOf(api, target),
    noteUnpublished: (taskId, left, asked) =>
        changeHooks(taskId, (hooks) => withoutDone(hooks, left, asked)),
    fileShown: {},
    showFile: (taskId, path) =>
        set((state) => ({ fileShown: withEntry(state.fileShown, taskId, path) })),
    turnShown: {},
    showTurn: (sessionId, message) =>
        set((state) => ({ turnShown: withEntry(state.turnShown, sessionId, message) })),
    phoneShows: {},
    showOnPhone: (sessionId, change) =>
        set(({ phoneShows }) => {
            const shown = phoneShows[sessionId] ?? CONVERSATION_SHOWN;
            return { phoneShows: { ...phoneShows, [sessionId]: { ...shown, ...change } } };
        }),
    turnBegan: {},
    turnTokens: {},
    backgroundHeard: 0,
    accountUsages: null,
    hookLines: {},
    forgetHookLine: (key) => set((state) => ({ hookLines: without(state.hookLines, [key]) })),
    setups: {},
    cleaning: null,
    readCleaning: async (api) => {
        const run = await api.cleanupRun();
        set((state) => ({ cleaning: laterRun(state.cleaning, run) }));
    },
    cleanUp: (api, ask) => cleanUpFollowed(api, ask),
    readSetupLog: (api, target, began) => readSetupLogOf(api, target, began),
    creating: {},
    noteCreating: (project, name) =>
        set((state) => ({ creating: withEntry(state.creating, project, name) })),
    problem: null,
    usageDismissed: readUsageDismissed(),
    dismissUsage: (account, dismissed) =>
        set({ usageDismissed: keepDismissal(get().usageDismissed, account, dismissed) }),
    settings: null,
    panelOpen: readFlag(PANEL_OPEN, true),
    togglePanel: () => {
        const panelOpen = !get().panelOpen;
        writeFlag(PANEL_OPEN, panelOpen);
        set({ panelOpen });
    },
    browserOpen: readIds(BROWSER_OPEN),
    toggleBrowser: (task, open) => {
        const browserOpen = paneOpenFor(get().browserOpen, task, open);
        // A pick asked for goes with the pane: it would start by itself when one next opens.
        const pickAsked = stillAsked(get().pickAsked, browserOpen.includes(task));
        set({ browserOpen, pickAsked });
    },
    browserAsked: null,
    askBrowser: (asked) =>
        set({ browserOpen: openedBy(asked, get().browserOpen), browserAsked: asked }),
    devicePaneOpen: readIds(DEVICE_PANE_OPEN),
    toggleDevicePane: (task, open) =>
        set({ devicePaneOpen: paneOpenFor(get().devicePaneOpen, task, open) }),
    devicesStarting: {},
    openDevice: (api, taskId, platform) => reporting(() => openedDevice(api, taskId, platform)),
    stopDevice: (api, taskId, platform) => reporting(() => stoppedDevice(api, taskId, platform)),
    changeSettings: (api, change) =>
        reporting(async () => {
            const current = get().settings ?? (await api.settings());
            const settings = { ...current, ...change };
            // Shown at once; the app only has to remember it.
            set({ settings });
            await api.setSettings(settings);
            toldWindows(api);
            // The core tells of no setting changed from here.
            void phoneRead(api);
        }),
    terminalConfig: null,
    saveTerminalConfig: (api, text) =>
        kept(
            () => api.terminalConfigSave(text),
            (terminalConfig) => {
                set({ terminalConfig });
                toldWindows(api);
            },
        ),
    saveBranchPrefix: (api, prefix) =>
        kept(
            async () => {
                const current = get().settings ?? (await api.settings());
                await api.setSettings({ ...current, branch_prefix: prefix });
                // Read back: the core keeps it without the slashes at its ends.
                return api.settings();
            },
            (settings) => {
                set({ settings });
                toldWindows(api);
            },
        ),
    customLayout: null,
    layoutRead: false,
    look: null,
    saveCustomLayout: (api, text) =>
        kept(
            () => api.customLayoutSave(text),
            (customLayout) => {
                set({ customLayout });
                toldWindows(api);
            },
        ),
    stylesheet: null,
    saveStylesheet: (api, text) =>
        kept(
            () => takeStylesheet(() => api.stylesheetSave(text)),
            () => toldWindows(api),
        ),
    acceptStylesheet: (api, text) =>
        kept(
            () => takeStylesheet(() => api.stylesheetAccept(text)),
            () => toldWindows(api),
        ),
    useStylesheet: (api, on) =>
        reporting(async () => {
            await get().changeSettings(api, { user_stylesheet: on });
            // At once, not at the core's next look at the settings file.
            await takeStylesheet(() => api.stylesheet());
            toldWindows(api);
        }),
    leaveStylesheetOut: (api, leftOut) =>
        reporting(async () => {
            await takeStylesheet(() => api.stylesheetLeftOut(leftOut));
            toldWindows(api);
        }),
    stylesheetAside: NOTHING_PUT_ASIDE,
    putStylesheetAside: (aside) =>
        set((state) => ({ stylesheetAside: { ...state.stylesheetAside, ...aside } })),
    folded: readIds(FOLDED),
    toggleFolded: (projectId) => {
        const folded = toggledId(get().folded, projectId);
        writeStored(FOLDED, JSON.stringify(folded));
        set({ folded });
    },
    foldedTasks: readIds(FOLDED_TASKS),
    toggleTaskFolded: (taskId) =>
        set((state) => ({ foldedTasks: toggledId(state.foldedTasks, taskId) })),
    doneShown: [],
    toggleDoneShown: (projectId) =>
        set((state) => ({ doneShown: toggledId(state.doneShown, projectId) })),
    snoozeNow: Date.now(),
    wakeDue: () => set(wokenNow),
    snoozedShown: [],
    toggleSnoozedShown: (taskId) =>
        set((state) => ({ snoozedShown: toggledId(state.snoozedShown, taskId) })),
    snoozing: null,
    askToSnooze: (sessionId) => set({ snoozing: sessionId }),
    tidying: null,
    askToTidy: (tidying) => set({ tidying }),
    // A member task goes with its group's task, which takes every member (`groups.ts`).
    putAway: (api, project, task, closeWorkers) =>
        putTaskAway(
            api,
            { ...throughGroupTask(get().projects, project, task), closeWorkers },
            {
                ...get(),
                keepInView: () => set(doneInView),
            },
        ),
    bringBack: async (api, project, task) => {
        const place = throughGroupTask(get().projects, project, task);
        const { late } = await andLate(api, api.taskUndone(place.project, place.task));
        await get().refresh(api);
        return late;
    },
    statusOpen: readFlag(STATUS_OPEN, true),
    statusInSplit: readFlag(STATUS_IN_SPLIT, false),
    toggleStatus: () => set(statusToggled),
    terminalsOpen: [],
    toggleTerminal: (sessionId) =>
        set((state) => ({ terminalsOpen: toggledId(state.terminalsOpen, sessionId) })),
    quoteWaiting: null,
    quoteReply: (sessionId, words) =>
        set((state) => ({
            terminalsOpen: withoutIds(state.terminalsOpen, [sessionId]),
            quoteWaiting: { sessionId, text: words },
        })),
    takeQuote: (sessionId) =>
        taken(get().quoteWaiting, sessionId, () => set({ quoteWaiting: null })),
    promptWaiting: null,
    putPrompt: (text) => set((state) => promptPut(state, text)),
    takePrompt: (into) =>
        promptTaken(get().promptWaiting, into, () => set({ promptWaiting: null })),
    dictationAvailable: null,
    dictation: NO_DICTATION,
    dictationNotice: null,
    dictationAsked: null,
    dictate: (api, ask) => {
        const state = get();
        dictationChanged(api, asked(state.dictation, ask, boxText(state, ask.target)));
    },
    stopDictation: (api, target, drop) =>
        dictationChanged(api, stopped(get().dictation, target, drop)),
    letGoOfDictation: (api) => dictationLetGo(api),
    hearDictation: (api, event) => dictationHeardBy(api, event),
    noteDictationCaret: (target, at) => set((state) => caretNotedIn(state, target, at)),
    dismissDictationNotice: () => set({ dictationNotice: null }),
    askToDictate: (byHold) => set((state) => dictationAskPut(state, byHold)),
    takeDictationAsk: (into) => dictationAskTaken(into),
    picking: null,
    notePicking: (picking) => set({ picking }),
    pickAsked: false,
    askToPick: (asked) => set({ pickAsked: asked }),
    pickWaiting: null,
    placePick: (sessionId, token) => placedPick(get(), set, sessionId, token),
    takePick: (sessionId) => taken(get().pickWaiting, sessionId, () => set({ pickWaiting: null })),
    terminalCommand: null,
    runInTerminal: (sessionId, text) => {
        get().leaveClaudeTerminal(sessionId);
        set((state) => ({
            terminalsOpen: withTerminal(state.terminalsOpen, sessionId),
            terminalCommand: { sessionId, text },
        }));
    },
    claudeTerminals: {},
    openClaudeTerminal: (sessionId, command) =>
        set((state) => ({
            terminalsOpen: withTerminal(state.terminalsOpen, sessionId),
            claudeTerminals: { ...state.claudeTerminals, [sessionId]: command },
        })),
    leaveClaudeTerminal: (sessionId) =>
        set((state) => {
            const { [sessionId]: _left, ...others } = state.claudeTerminals;
            return { claudeTerminals: others };
        }),
    takeTerminalCommand: (sessionId) =>
        taken(get().terminalCommand, sessionId, () => set({ terminalCommand: null })),
    actionsStarting: {},
    startAction: (api, sessionId, action) => startedAction(api, sessionId, action),
    actionsChanged: 0,
    noteActionsChanged: () => set((state) => ({ actionsChanged: state.actionsChanged + 1 })),
    secretsChanged: 0,
    noteSecretsChanged: () => set((state) => ({ secretsChanged: state.secretsChanged + 1 })),
    browserSitesChanged: 0,
    noteBrowserSitesChanged: () =>
        set((state) => ({ browserSitesChanged: state.browserSitesChanged + 1 })),
    pairedDevicesChanged: 0,
    notePairedDevicesChanged: () =>
        set((state) => ({ pairedDevicesChanged: state.pairedDevicesChanged + 1 })),
    remoteAccessChanged: 0,
    noteRemoteAccessChanged: () =>
        set((state) => ({ remoteAccessChanged: state.remoteAccessChanged + 1 })),
    phone: null,
    actionsOf: {},
    readActions: (api, project) => actionsRead(api, project),
    renameAsked: null,
    askToRename: (sessionId) => {
        renamesAsked += 1;
        set({ renameAsked: { sessionId, count: renamesAsked } });
    },
    settingsOpen: false,
    settingsTab: "appearance",
    settingsParts: {},
    showSettings: (open, tab, part) =>
        set((state) => ({
            settingsOpen: open,
            settingsTab: tab ?? state.settingsTab,
            settingsParts: partsWith(state.settingsParts, tab, part),
        })),
    titleDrafts: {},
    editTitle: (sessionId, draft) =>
        set((state) => ({ titleDrafts: withEntry(state.titleDrafts, sessionId, draft) })),
    rename: (api, sessionId, title) => reporting(() => saveTitle(api, sessionId, title)),
    removing: null,
    // A member task goes only with its group task, which is asked about wherever the asking
    // starts: its row, its setup's card or a comparison.
    askToRemove: (target) =>
        set((state) => ({ removing: target && removalTarget(state.projects, target) })),
    removals: {},
    removalBegun: (key, said) => set((state) => ({ removals: { ...state.removals, [key]: said } })),
    removalEnded: (key) => set((state) => ({ removals: without(state.removals, [key]) })),
    leaveForRemoval: (target) => set((state) => leftForRemoval(state, target)),
    markRead: (api, sessionId) => {
        if (!findSession(get().projects, sessionId)?.unread) {
            return;
        }
        const now = Math.floor(Date.now() / 1000);
        set((state) => ({ projects: withRead(state.projects, sessionId, now) }));
        void markedRead(api, sessionId);
    },
    agentsVersion: 0,
    agentsChanged: () => set((state) => ({ agentsVersion: state.agentsVersion + 1 })),
    queues: {},
    queuesHeard: {},
    setQueue: (sessionId, messages) =>
        set((state) => ({
            queues: { ...state.queues, [sessionId]: messages },
            queuesHeard: oneMoreHeard(state.queuesHeard, sessionId),
            queueEdits: editsQueued(state.queueEdits, sessionId, messages),
        })),
    queueAnswer: async (sessionId, answer) => {
        const asked = changesHeard(get().queuesHeard, sessionId);
        const messages = await answer;
        set((state) => {
            const said = { sessionId, messages, asked };
            const queues = queuesAnswered(state.queues, state.queuesHeard, said);
            const queueEdits = editsQueued(state.queueEdits, sessionId, queues[sessionId]);
            return { queues, queueEdits };
        });
    },
    readQueue: (api, sessionId) => {
        queuesUnread.add(sessionId);
        queuesRead(api);
    },
    queueEdits: {},
    openQueueEdit: (sessionId, message, draft) =>
        set((state) => ({
            queueEdits: withQueueEdit(state.queueEdits, sessionId, message, {
                draft,
                opened: draft,
            }),
        })),
    editQueued: (sessionId, message, draft) =>
        set((state) => ({
            queueEdits: queueEditChanged(state.queueEdits, sessionId, message, draft),
        })),
    delegating: null,
    askToDelegate: (target) => set({ delegating: target }),
    environmentsOf: null,
    askForEnvironments: (project) => set({ environmentsOf: project }),
    noting: null,
    askForNote: (target) => set({ noting: target }),
    highlighting: null,
    askToHighlight: (target) => set((state) => highlightingIn(state, target)),
    reviews: {},
    comment: (taskId, comment) =>
        set((state) => ({
            reviews: {
                ...state.reviews,
                [taskId]: withComment(state.reviews[taskId] ?? [], comment),
            },
        })),
    clearReview: (taskId) => set((state) => ({ reviews: without(state.reviews, [taskId]) })),
    takeReview: (taskId) => {
        const comments = get().reviews[taskId] ?? [];
        get().clearReview(taskId);
        return comments;
    },
    putReviewBack: (taskId, comments) =>
        set((state) => ({ reviews: reviewsWithBack(state, taskId, comments) })),
    pulls: {},
    loadPull: async (api, project, task, taskId) => {
        const pull = await api.taskPull(project, task).catch(() => undefined);
        if (pull !== undefined) {
            set((state) => ({ pulls: { ...state.pulls, [taskId]: pull } }));
        }
    },
    pullNews: {},
    pullFixes: {},
    readPullFixes: (api, project, task, taskId) =>
        takePullFixes(
            taskId,
            api.taskPullFixes(project, task).catch(() => null),
        ),
    pullResuming: [],
    resumePullFixes: (api, project, task, taskId) =>
        reporting(async () => {
            set((state) => ({ pullResuming: [...state.pullResuming, taskId] }));
            try {
                await takePullFixes(taskId, api.taskPullResume(project, task));
            } finally {
                set((state) => ({ pullResuming: withoutIds(state.pullResuming, [taskId]) }));
            }
        }),
    failuresFolded: [],
    toggleFailuresFolded: (taskId) =>
        set((state) => ({ failuresFolded: toggledId(state.failuresFolded, taskId) })),
    panelFolds: readStoredPanelFolds(),
    togglePanelPart: (part, id) =>
        set((state) => ({ panelFolds: partToggled(state.panelFolds, part, id) })),
    publishing: [],
    notePublishing: (taskId, underWay) =>
        set((state) => ({ publishing: withId(state.publishing, taskId, underWay) })),
    messageWriting: [],
    noteMessageWriting: (taskId, underWay) =>
        set((state) => ({ messageWriting: withId(state.messageWriting, taskId, underWay) })),
    checkReports: {},
    readCheckReports: (api, project, task, taskId, pull) =>
        readCheckReports(api, project, task, taskId, pull),
    draftFailure: async (api, project, task, sessionId) => {
        const message = await api.taskPullFailure(project, task, sessionId);
        set((state) => {
            const typed = state.drafts[sessionId]?.text ?? "";
            const text = withMessage(typed, message);
            return { drafts: withDraft(state.drafts, sessionId, { text }) };
        });
    },
    worktreeMoved: (taskId) =>
        set((state) => ({ edits: { ...state.edits, [taskId]: (state.edits[taskId] ?? 0) + 1 } })),
    cloudDiffOf: null,
    showCloudDiff: (id) => set({ cloudDiffOf: id }),
    comparing: null,
    compare: (comparison) => set({ comparing: comparison }),
    templates: [],
    setTemplates: (templates) => set({ templates }),
    schedules: null,
    readSchedules: (api, answer) => takeSchedules(answer ?? api.schedules()),
    schedulesOpen: false,
    showSchedules: (open) => set({ schedulesOpen: open }),
    scheduling: null,
    askToSchedule: (ask) => set({ scheduling: ask }),
    watches: null,
    readWatches: (api, answer) => takeWatches(answer ?? api.watches()),
    watching: null,
    askToWatch: (ask) => set({ watching: ask }),
    searchOpen: false,
    searchWords: "",
    showSearch: (open, words) => set(searchShown(open, words)),
    setSearchWords: (words) => set({ searchWords: words }),
    paletteOpen: false,
    showPalette: (open) => set({ paletteOpen: open }),
    recentSessions: [],
    inboxOpen: false,
    showInbox: (open) => set({ inboxOpen: open }),
    gameOpen: false,
    setGameOpen: (open) => set({ gameOpen: open }),
    banner: null,
    showBanner: (banner) => set({ banner }),
    uiNewer: false,
    choosingPhotos: false,
    version: null,
    update: { state: "unknown" },
    rewinding: null,
    askToRewind: (rewinding) => set({ rewinding }),
    closing: null,
    // Asked for in the sheet for a session, the question takes its place in one step: Back would
    // close whatever were drawn between the two.
    askToClose: (sessionId) => set({ closing: sessionId, tidying: null }),
    deleting: null,
    askToDelete: (session) => set({ deleting: session }),
    refresh: (api) => readTree(api, set),
    open: (api, sessionId) => openedWith(api, sessionId, opened),
    followAsked: askedFollowed,
    openBeside: (api, sessionId) => openedWith(api, sessionId, besideFocused),
    focusPane: (sessionId) => set((state) => paneFocused(state, sessionId)),
    toggleSplit: (api, next) => splitTurned(api, next),
    arrange: (arrangement) => {
        writeStored(ARRANGEMENT, arrangement);
        set({ arrangement });
    },
    onePane: false,
    showOnePane: (one) => set((state) => onePaneShown(state, one)),
    link: LINK_UP,
    retryLink: () => linkShown?.retry(),
    fullWindow: readFlag(FULL_WINDOW, false),
    showFullWindow: (fullWindow) => {
        writeFlag(FULL_WINDOW, fullWindow);
        set({ fullWindow });
    },
    phoneTab: null,
    showPhoneTab: (phoneTab) => set({ phoneTab }),
    phoneNew: null,
    showPhoneNew: (place, words) =>
        set((state) => ({
            ...newPlaceTaken(state, placeShown(place, state.projects), words),
            ...NOTHING_ON_SCREEN,
            reviewing: null,
            phoneTab: NEW_TAB,
        })),
    newChoices: {},
    chooseNew: (place, change) =>
        set((state) => ({ newChoices: withChoices(state.newChoices, place, change) })),
    newSessionDrafts: {},
    editNewWords: (place, change) =>
        set((state) => ({
            ...newWordsEdited(state, place, change),
            ...startSaid(state, place),
        })),
    newStarted: {},
    noteStarted: (place, started) =>
        set((state) => ({ newStarted: withEntry(state.newStarted, placeKey(place), started) })),
    phoneSearch: { shown: null, going: null },
    setPhoneSearch: (change) =>
        set(({ phoneSearch }) => ({ phoneSearch: { ...phoneSearch, ...change } })),
    nextArrangement: () => {
        const { arrangement, panes, arrange } = get();
        if (panes.length > 1) {
            arrange(arrangementAfter(arrangement, panes.length));
        }
    },
    stepPane: (by) =>
        set((state) => ({
            selectedSessionId: paneStepped(state.panes, state.selectedSessionId, by),
        })),
    takeOutOfSplit: (sessionId) => set((state) => takenOut(state, sessionId)),
    placeBeside: (api, caller, sessionId) => placedBeside(api, caller, sessionId),
    popOut: (api, sessionId) => poppedOutOf(api, sessionId),
    dockBack: (api) => dockedBack(api),
    startNew: (project) =>
        set({ ...NOTHING_ON_SCREEN, reviewing: null, draftProject: project ?? null }),
    apply: (published) => {
        heardPullNews(published);
        // A queue is not something that was said: it is kept beside the transcript, not in it.
        if (published.event.type === "queue") {
            return get().setQueue(published.session_id, published.event.messages);
        }
        // Nor is a running count of tokens: it stands beside the activity line, many times a
        // second while an answer comes in.
        if (runningCount(published) !== null) {
            return set((state) => ({ turnTokens: withTurnTokens(state.turnTokens, published) }));
        }
        const reading = loading.get(published.session_id);
        if (reading) {
            heardWhileReading(reading, published.event);
        }
        askedReads.get(published.session_id)?.heard.push(published);
        set((state) => ({
            ...withEventApplied(state, published),
            ...withHeard(state, published),
            asked: withAsked(state.asked, published),
            planRevisions: revisionsAfter(
                state.planRevisions,
                state.events[published.session_id],
                published,
            ),
            halfAnswers: answersAfter(
                state.halfAnswers,
                askedRead(state, published.session_id),
                published,
            ),
            answersGoing: answersAfter(
                state.answersGoing,
                askedRead(state, published.session_id),
                published,
            ),
            edits: countEdit(state, published),
            turnTokens: withTurnTokens(state.turnTokens, published),
        }));
    },
    setAgent: (api, sessionId, agent) =>
        reporting(async () => {
            const session = await api.sessionSetAgent(sessionId, agent);
            set((state) => ({ projects: withSession(state.projects, session) }));
        }),
    configure: (api, sessionId, settings) =>
        reporting(async () => {
            const session = await api.sessionConfigure(sessionId, settings);
            set((state) => ({ projects: withSession(state.projects, session) }));
        }),
    close: async (api, sessionId, withWorkers) => {
        const gone = await api.sessionClose(sessionId, withWorkers);
        set((state) => closedAll(state, gone));
        // The task now counts one more closed session.
        await get().refresh(api);
    },
    deleteSession: (api, sessionId) =>
        reporting(async () => {
            await api.sessionDelete(sessionId);
            set((state) => ({ ...deleted(state, sessionId), deleting: null }));
            await get().refresh(api);
        }),
    forgetTasks: (taskIds) =>
        set((state) => {
            const tasks = state.projects.flatMap((project) => project.tasks);
            const gone = tasks.filter((task) => taskIds.includes(task.id));
            const sessionIds = gone.flatMap((task) => task.sessions.map((session) => session.id));
            return forgotten(state, sessionIds, taskIds);
        }),
    report: (problem) => set((state) => reported(state, problem)),
    dismissProblem: () => set({ problem: null }),
}));

// Folding, opening a session and a task going all change which tasks are folded; the panes, an
// agent asking and a task going, which tasks show their browser and their Android emulator.
// Whichever it was, what is left is remembered on this machine from here.
useStore.subscribe((state, before) => {
    if (state.foldedTasks !== before.foldedTasks) {
        writeStored(FOLDED_TASKS, JSON.stringify(state.foldedTasks));
    }
    if (state.panelFolds !== before.panelFolds) {
        writeStored(PANEL_FOLDS, JSON.stringify(state.panelFolds));
    }
    if (state.browserOpen !== before.browserOpen) {
        writeStored(BROWSER_OPEN, JSON.stringify(state.browserOpen));
    }
    if (state.devicePaneOpen !== before.devicePaneOpen) {
        writeStored(DEVICE_PANE_OPEN, JSON.stringify(state.devicePaneOpen));
    }
});

// Whichever part of the look the host said last: nothing is drawn from the kept one any more.
useStore.subscribe((state) => {
    if (state.look !== null && hostSaidLook(state)) {
        useStore.setState({ look: null });
    }
});

// However a title comes, by an event or with the tree: left behind, a page would wait for its draft.
useStore.subscribe((state, before) => {
    if (state.projects === before.projects) {
        return;
    }
    const saved = titlesSaved(state);
    if (saved.length > 0) {
        useStore.setState({ titleDrafts: without(state.titleDrafts, saved) });
    }
});

/** The window the app is shown in. There is none where the store runs without one, as in tests. */
const inView = typeof window === "undefined" ? null : window;

/** What of the configuration a window reads, at the start and whenever any of it changed. */
const CONFIGURATION = [
    "settings",
    "problems",
    "layout",
    "stylesheet",
    "terminal",
    "templates",
] as const;

/** What a window reads as it connects, and never again by itself (`firstReads.ts`). */
type OnceRead = FirstReads<(typeof CONFIGURATION)[number] | "version">;

/**
 * The reads of one window that are made once. One for each time it connects: React does so twice
 * in development, and what became of a read of the first is nothing to the second.
 *
 * What is the same as before is kept as it was: a file written anywhere has all of the
 * configuration read again, and a terminal is built anew for one that only looks new.
 */
function onceRead(api: Api): OnceRead {
    return new FirstReads(
        {
            settings: () => readSettings(api),
            problems: () => readProblems(api),
            layout: async () => {
                const layout = await api.customLayout();
                useStore.setState((state) => ({
                    customLayout: unlessSame(state.customLayout, layout),
                    layoutRead: true,
                }));
            },
            // Read whenever a file changed: a change of `style.css` on disk is asked about, never
            // applied by reading it (`stylesheet.rs`).
            stylesheet: () => takeStylesheet(() => api.stylesheet()),
            terminal: async () => {
                const config = await api.terminalConfig();
                useStore.setState((state) => ({
                    terminalConfig: unlessSame(state.terminalConfig, config),
                }));
            },
            templates: async () => {
                const templates = await api.templates();
                useStore.setState((state) => ({
                    templates: unlessSame(state.templates, templates),
                }));
            },
            version: async () => useStore.setState({ version: await api.version() }),
        },
        (why) => useStore.getState().report(why),
    );
}

async function readSettings(api: Api) {
    // Whether voice input can listen is read once, with the settings it is shown by, so a
    // message box draws its microphone from the first and it never comes in later.
    const known = useStore.getState().dictationAvailable;
    const [settings, dictationAvailable] = await Promise.all([
        api.settings(),
        known ?? api.dictationAvailable().catch(() => false),
    ]);
    useStore.setState((state) => ({
        settings: unlessSame(state.settings, settings),
        dictationAvailable,
    }));
}

/** What of the configuration could not be understood is said, never in the way: the rest is in use. */
async function readProblems(api: Api) {
    const said = configProblemsSaid(await api.configProblems());
    const problems = said === configProblemsSaid([]) ? "" : said;
    // The same problems are said once: dismissed, they stay so until they change.
    if (problems !== "" && problems !== problemsSaid) {
        useStore.getState().report(problems);
    }
    problemsSaid = problems;
}

/** Every answer about the user's stylesheet, taken in the order asked (`answersInOrder`). */
const stylesheetAnswers = answersInOrder();

/** Every list of schedules, read or answered to a change, taken in the order asked. */
const scheduleAnswers = answersInOrder();

/**
 * The answers about each task's sending of its pull request news by itself, by the task's id,
 * each task's taken in the order asked: a read asked before a Resume, or before news moved,
 * may answer after it.
 */
const pullFixesAnswers = new Map<number, ReturnType<typeof answersInOrder>>();

/** Keeps how sending task `taskId`'s news stands, unless an answer asked later was kept first. */
async function takePullFixes(taskId: number, answer: Promise<PullFixes | null>) {
    const order = pullFixesAnswers.get(taskId) ?? answersInOrder();
    pullFixesAnswers.set(taskId, order);
    const read = order.ask();
    const fixes = await answer;
    if (order.takes(read)) {
        useStore.setState((state) => ({ pullFixes: { ...state.pullFixes, [taskId]: fixes } }));
    }
}

/**
 * Asks the core what a task's failed checks reported, if `pull` shows a failure not asked about
 * at its head commit, and keeps the answer only if nothing was asked for the task since.
 */
async function readCheckReports(
    api: Api,
    project: string,
    task: string,
    taskId: number,
    pull: Pull,
) {
    const kept = useStore.getState().checkReports[taskId];
    if (!reportsToAsk(pull, kept)) {
        return;
    }
    const asked = reportsAsked(pull, kept);
    const keep = (reports: CheckReports) =>
        useStore.setState((state) => ({
            checkReports: { ...state.checkReports, [taskId]: reports },
        }));
    keep(asked);
    const checks = await api.taskPullCheckSummaries(project, task).catch(() => null);
    if (answerBelongs(useStore.getState().checkReports[taskId], asked)) {
        keep(reportsRead(asked, checks));
    }
}

/** Keeps the schedules `answer` gives, unless an answer asked for later was kept before it. */
async function takeSchedules(answer: Promise<Schedule[]>) {
    const read = scheduleAnswers.ask();
    const schedules = await answer;
    if (scheduleAnswers.takes(read)) {
        useStore.setState((state) => ({ schedules: unlessSame(state.schedules, schedules) }));
    }
}

/** Every list of watches, read or answered to a change, taken in the order asked. */
const watchAnswers = answersInOrder();

/** Keeps the watches `answer` gives, unless an answer asked for later was kept before it. */
async function takeWatches(answer: Promise<Watch[]>) {
    const read = watchAnswers.ask();
    const watches = await answer;
    if (watchAnswers.takes(read)) {
        useStore.setState((state) => ({ watches: unlessSame(state.watches, watches) }));
    }
}

/**
 * Asks the core about the user's stylesheet, by reading, saving or accepting it, and keeps the
 * answer only if none asked for later was kept before it: a read begun before an acceptance
 * must not put back the stylesheet it replaced.
 */
async function takeStylesheet(asked: () => Promise<Stylesheet>) {
    const read = stylesheetAnswers.ask();
    const stylesheet = await asked();
    if (stylesheetAnswers.takes(read)) {
        useStore.setState((state) => ({ stylesheet: unlessSame(state.stylesheet, stylesheet) }));
    }
}

/** The problems with the configuration last said, so that reading it again does not repeat them. */
let problemsSaid = "";

/**
 * A session was deleted, from another window or by a session that started it: nothing of it is
 * left, so it is forgotten here and the tree read again. Whether the event was that.
 */
function heardOfDeletion(api: Api, event: SessionEvent): boolean {
    if (event.event.type !== "deleted") {
        return false;
    }
    useStore.setState((state) => deleted(state, event.session_id));
    void useStore.getState().refresh(api);
    return true;
}

/**
 * A session was closed, from another window or by the session that started it: it leaves the
 * tree at once, and the centre if it was there, without waiting for the tree to be read again.
 * The event is still applied, and the tree read again for the task's count of closed sessions.
 */
function heardOfClosing(event: SessionEvent) {
    if (event.event.type === "closed") {
        useStore.setState((state) => closed(state, event.session_id));
    }
}

/** The problem line with `line` said too, under what it says already. */
function saidToo(problem: string | null, line: string): string {
    return problem ? `${problem}\n${line}` : line;
}

/**
 * A task put away long enough was removed by itself: what the window keeps of it is forgotten,
 * as when the user removes one, before the `tree_changed` after it reads the tree again (and
 * the centre leaves it, if one of its sessions is there). The problem line says so, under
 * whatever it says, so that several removed in one look all show.
 */
function heardOfRemoval(removed: Removed) {
    const { projects, forgetTasks } = useStore.getState();
    forgetTasks(removedIds(projects, removed));
    useStore.setState((state) => ({ problem: saidToo(state.problem, removedSaid(removed)) }));
}

/** A clean-up asked for: of which kind, what was listed and shown, and what was ticked. */
export interface CleanupAsk {
    kind: CleanupKind;
    /** The kind's items as the dialog listed them. */
    items: CleanupItem[];
    /** The keys of those ticked. */
    keys: string[];
    /** Those of the keys shown as losing work. */
    atRisk: string[];
}

/** A task's device, as `startsAwaited` names it. */
function deviceKey(taskId: number, platform: DevicePlatform): string {
    return `${taskId}:${platform}`;
}

/**
 * The starts of the tasks' devices asked from this window whose answer is awaited, by
 * `deviceKey`, each with whether it was stopped from here meanwhile. Nothing is drawn from it:
 * what is drawn is `devicesStarting`. Each goes as its answer comes.
 */
const startsAwaited = new Map<string, { stopped: boolean }>();

/** Stops a task's device as `stopDevice` says: a start from here awaited for it is told so. */
async function stoppedDevice(api: Api, taskId: number, platform: DevicePlatform) {
    const awaited = startsAwaited.get(deviceKey(taskId, platform));
    if (awaited) {
        awaited.stopped = true;
    }
    await api.deviceStop(taskId, platform);
}

/**
 * Starts a task's device as `openDevice` says: under way from the press, so that it is drawn
 * booting before the core writes it down, until a tree read shows it or the start ends. Stopped
 * from here while it was made, the core refuses the start: that refusal is the user's own doing,
 * so it is not said.
 */
async function openedDevice(api: Api, taskId: number, platform: DevicePlatform) {
    const key = deviceKey(taskId, platform);
    if (startsAwaited.has(key)) {
        return;
    }
    const awaited = { stopped: false };
    startsAwaited.set(key, awaited);
    useStore.setState((state) => ({
        devicesStarting: withDeviceStart(state.devicesStarting, state.projects, taskId, platform),
    }));
    try {
        await api.deviceOpen(taskId, platform);
    } catch (error) {
        if (!awaited.stopped) {
            throw error;
        }
    } finally {
        startsAwaited.delete(key);
        useStore.setState((state) => ({
            devicesStarting: withoutDeviceStart(state.devicesStarting, taskId, platform),
        }));
    }
}

/**
 * Starts a background action for a session as `startAction` says: marked as being started
 * until its press comes back, a quick failure said, what it printed never.
 */
async function startedAction(api: Api, sessionId: number, action: Action) {
    const { name } = action;
    useStore.setState((state) => ({
        actionsStarting: startingWith(state.actionsStarting, sessionId, name),
    }));
    try {
        const run = await api.actionRun(sessionId, name);
        const said = runSaid(action, run, wordsFor(styleOf(useStore.getState())));
        if (said !== null) {
            useStore.getState().report(said);
        }
    } catch (error) {
        useStore.getState().report(error);
    } finally {
        useStore.setState((state) => ({
            actionsStarting: startingWithout(state.actionsStarting, sessionId, name),
        }));
    }
}

/**
 * Runs a clean-up as `cleanUp` says. A refusal is told as the core's own word on how its
 * clean-up stands where that says more, such as one already under way (`refusedRun`).
 */
async function cleanUpFollowed(api: Api, ask: CleanupAsk) {
    const asked = Date.now();
    try {
        const cleaned = await api.cleanupClean(ask.kind, ask.keys, ask.atRisk);
        const removed = removedTasks(ask.kind, ask.items, cleaned);
        if (removed.length > 0) {
            const { projects, forgetTasks, refresh } = useStore.getState();
            forgetTasks(removed.flatMap((one) => removedIds(projects, one)));
            void refresh(api);
        }
    } catch (error) {
        const why = String(error).replace(/^Error: /, "");
        const now = await api.cleanupRun().catch(() => null);
        const run = refusedRun(ask.kind, asked, why, now);
        useStore.setState((state) => ({ cleaning: laterRun(state.cleaning, run) }));
    }
}

/**
 * Counts `published` for each task whose pull request news it is (`pullFixes.ts`), if it is
 * any: its card asks again how sending by itself stands. Nothing changes for anything else.
 */
function heardPullNews(published: SessionEvent) {
    const { pullNews, projects, pulls } = useStore.getState();
    const counted = pullNewsHeard(pullNews, projects, pulls, published);
    if (counted !== pullNews) {
        useStore.setState({ pullNews: counted });
    }
}

/**
 * Something that belongs to no session, which comes with session id 0: repositories, tasks,
 * sessions or cloud tasks put in another order, here or in another window, or changed by
 * another Swarmed process such as the command line, and the tree is read again; the account's
 * usage, which every session shows; a configuration file changed on disk, and the
 * configuration is read again, or the schedules or the watches alone when they changed, one ran
 * or one looked; a task put away long enough removed by itself, forgotten and said
 * (`heardOfRemoval`); how a task's setup, or its `commit` or `push` hook, goes (`heardOfSetup`,
 * `heardOfPublishHook`); how a clean-up goes (`cleaning`); or a schedule or a watch that paused
 * by itself, and said. Nothing else is done with it. Whether the event was that.
 */
function heardApart(api: Api, once: OnceRead, event: SessionEvent): boolean {
    if (event.session_id !== 0) {
        return false;
    }
    const heard = event.event;
    if (heard.type === "reordered" || heard.type === "tree_changed") {
        void useStore.getState().refresh(api);
    } else if (heard.type === "account_usage") {
        // Claude Code's own event, from before there were other readers: it names no agent,
        // only the account, and none for the main one.
        const key = usageKey(CLAUDE, heard.account ?? null);
        useStore.setState((state) => ({
            accountUsages: { ...state.accountUsages, [key]: heard.usage },
        }));
    } else if (heard.type === "agent_usage") {
        // Other agents have no accounts yet: their figures are their main account's.
        const key = usageKey(heard.agent, null);
        useStore.setState((state) => ({
            accountUsages: { ...state.accountUsages, [key]: heard.usage },
        }));
    } else if (heard.type === "pull_read") {
        const { task_id, pull } = heard;
        useStore.setState((state) => ({ pulls: { ...state.pulls, [task_id]: pull } }));
        heardPullNews(event);
    } else if (heard.type === "setup") {
        heardOfSetup(api, heard.progress);
    } else if (heard.type === "publish_hook") {
        heardOfPublishHook(api, heard.progress);
    } else if (heard.type === "cleanup") {
        useStore.setState((state) => ({ cleaning: laterRun(state.cleaning, heard.run) }));
    } else if (heard.type === "config_changed") {
        heardOfChange(api, once, heard.kind);
    } else if (heard.type === "task_removed") {
        heardOfRemoval(heard);
    } else if (heard.type === "schedule_paused" || heard.type === "watch_paused") {
        heardOfPause(heard);
    }
    return true;
}

/** A schedule or a watch paused by itself: said beside the problems, with why. */
function heardOfPause(heard: Extract<AgentEvent, { type: "schedule_paused" | "watch_paused" }>) {
    const words = wordsFor(styleOf(useStore.getState()));
    const why = whyPaused(heard.kind, heard.why, words);
    const said = pausedSaid(heard.type === "watch_paused" ? "watch" : "schedule", why);
    useStore.setState((state) => ({ problem: saidToo(state.problem, said) }));
}

/**
 * The configuration changed: the schedules alone, read again, for a change of them or a run,
 * here or in another Swarmed (`schedule`), the watches alone for theirs or a look (`watch`),
 * a repository's secrets' names alone for a secret kept or removed (`secret`), the lists of
 * sites alone for a site allowed or refused (`browser_sites`), the paired devices alone for one
 * paired or revoked (`paired_devices`), how remote access stands alone for its server started,
 * stopped or refused (`remote_access`), and the agents alone for an
 * account's list of Claude Code's models read again (`models`), so that every menu of models
 * lists it; anything else, the configuration and the actions. How the phone app's way in stands is
 * read again with the paired devices, with remote access and with the configuration.
 */
function heardOfChange(api: Api, once: OnceRead, kind: string) {
    if (kind === "models") {
        useStore.getState().agentsChanged();
        return;
    }
    if (kind === "schedule") {
        readSchedulesIfShown(api);
        return;
    }
    if (kind === "watch") {
        readWatchesIfShown(api);
        return;
    }
    if (kind === "secret") {
        useStore.getState().noteSecretsChanged();
        return;
    }
    if (kind === "browser_sites") {
        useStore.getState().noteBrowserSitesChanged();
        return;
    }
    if (kind === "paired_devices") {
        useStore.getState().notePairedDevicesChanged();
        void phoneRead(api);
        return;
    }
    if (kind === "remote_access") {
        useStore.getState().noteRemoteAccessChanged();
        void phoneRead(api);
        return;
    }
    once.begin(CONFIGURATION);
    void phoneRead(api);
    useStore.getState().noteActionsChanged();
}

/** How often how the phone app stands was asked for: only the answer to the last one counts. */
let phoneReads = 0;

/**
 * Reads how the phone app's way in stands, in the one window that can show it: the Mac's main one.
 * A read that fails is not said: whoever has no phone app is to hear nothing of one.
 */
async function phoneRead(api: Api) {
    if (api.remote !== undefined || useStore.getState().windowOf !== null) {
        return;
    }
    phoneReads += 1;
    const read = phoneReads;
    const phone = await api.phoneStatus().catch(() => null);
    if (phone !== null && read === phoneReads) {
        useStore.setState((state) => ({ phone: unlessSame(state.phone, phone) }));
    }
}

/**
 * Reads the schedules again if they were read before: until the list is first opened, which
 * reads them, nothing shows them.
 */
function readSchedulesIfShown(api: Api) {
    if (useStore.getState().schedules !== null) {
        void reporting(() => useStore.getState().readSchedules(api));
    }
}

/**
 * Reads the watches again if they were read before: until the list is first opened, which reads
 * them, nothing shows them.
 */
function readWatchesIfShown(api: Api) {
    if (useStore.getState().watches !== null) {
        void reporting(() => useStore.getState().readWatches(api));
    }
}

/**
 * What the problem line says of a schedule or a watch, `what`, that paused by itself, for `why`
 * as the user's style words it.
 */
function pausedSaid(what: "schedule" | "watch", why: string): string {
    return `A ${what} was paused: ${why.replace(/\.$/, "")}.`;
}

/** Reads the end of a task's setup log into the store. Not reading it costs nothing. */
async function readSetupLogOf(
    api: Api,
    { project, task, taskId }: TaskTarget,
    began: number | null,
) {
    try {
        const log = await api.taskSetupLog(project, task);
        useStore.setState((state) => ({
            setups: { ...state.setups, [taskId]: readFrom(state.setups[taskId], log, began) },
        }));
    } catch {
        // What it printed shows once it is heard of again.
    }
}

/**
 * Keeps what a task's setup said of itself. When a run begins, and once it has ended, the tree
 * is read again: the task is being set up, or is set up now or failed, and its first message
 * may have gone.
 */
function heardOfSetup(api: Api, progress: SetupProgress) {
    const before = useStore.getState().setups[progress.task_id];
    useStore.setState((state) => ({
        setups: { ...state.setups, [progress.task_id]: heard(before, progress) },
    }));
    // A run the tree does not know of yet, such as one asked for from the panel.
    const begun = before?.began !== progress.began;
    if (begun || progress.ended !== null) {
        void useStore.getState().refresh(api);
    }
}

/** Changes what is kept of a task's hooks; nothing is drawn anew if that is nothing. */
function changeHooks(taskId: number, change: (hooks: TaskHooks) => TaskHooks) {
    useStore.setState((state) => {
        const before = state.publishHooks[taskId] ?? NO_HOOKS;
        const after = change(before);
        return after === before
            ? state
            : { publishHooks: { ...state.publishHooks, [taskId]: after } };
    });
}

/**
 * How often events were dropped (`reloaded`). What a task's hooks came to in an answer asked for
 * before that may since have ended unheard, so such an answer is not taken but asked for again.
 */
const dropped = { times: 0 };

/**
 * Asks for a task's runs, and takes the answer, which can be older than what was heard since
 * (`hooksAnswered`). Not hearing it is an answer too, and costs nothing: the next report shows.
 * Its task can have gone meanwhile, with everything kept of it: then nothing is kept again.
 */
async function readPublishHooksOf(api: Api, target: TaskTarget): Promise<void> {
    const { project, task, taskId } = target;
    const before = dropped.times;
    const known = (useStore.getState().publishHooks[taskId] ?? NO_HOOKS).runs.map((run) => run.id);
    const told = await api.taskHookRuns(project, task).catch(() => null);
    if (taskTarget(useStore.getState().projects, taskId) === null) {
        return;
    }
    if (before !== dropped.times) {
        return readPublishHooksOf(api, target);
    }
    changeHooks(taskId, (hooks) =>
        told === null ? { ...hooks, asked: "answered" } : hooksAnswered(hooks, known, told),
    );
}

/** Where task `taskId` is, for asking the core about it; `null` for one not in the tree. */
function taskTarget(projects: Project[], taskId: number): TaskTarget | null {
    for (const { name, tasks } of projects) {
        const task = tasks.find((one) => one.id === taskId);
        if (task) {
            return { project: name, task: task.name, taskId };
        }
    }
    return null;
}

/**
 * Keeps what a task's `commit` or `push` hook said of itself. The core says no change of the tree
 * for one, so the tree, whose mark in the sidebar it is, is read again as a run begins, gets its
 * place and ends. If something it printed was not heard, the core is asked for it.
 */
function heardOfPublishHook(api: Api, told: HookRun) {
    const { publishHooks, projects, refresh } = useStore.getState();
    const before = (publishHooks[told.task_id] ?? NO_HOOKS).runs;
    changeHooks(told.task_id, (hooks) => hookHeard(hooks, told));
    const target = missesOutput(before, told) ? taskTarget(projects, told.task_id) : null;
    if (target !== null) {
        void readPublishHooksOf(api, target);
    }
    if (movedOn(before, told)) {
        void refresh(api);
    }
}

/** What committing or pushing came to, as `publish` says it; the run that held it is kept. */
async function publishedOnce(
    api: Api,
    { project, task, taskId }: TaskTarget,
    act: PublishHook,
    pastHook: boolean,
) {
    const message = useStore.getState().commitDrafts[taskId] ?? "";
    const came =
        act === "commit"
            ? await api.taskCommit(project, task, message, pastHook)
            : await api.taskPush(project, task, pastHook);
    if (came.outcome === "held") {
        const { run } = came;
        // Its task can have been removed, which stopped the hook.
        if (taskTarget(useStore.getState().projects, taskId) !== null) {
            changeHooks(taskId, (hooks) => hookHeard(hooks, run));
        }
        return;
    }
    useStore.setState((state) => ({
        // What was typed while the hook ran is the next commit's.
        commitDrafts:
            act === "commit" && state.commitDrafts[taskId] === message
                ? without(state.commitDrafts, [taskId])
                : state.commitDrafts,
    }));
    if (pastHook) {
        changeHooks(taskId, wentPast);
    }
    await useStore.getState().loadPull(api, project, task, taskId);
}

/**
 * Commits or pushes a task's work as `publish` says, marked as under way until that is over.
 * However it went, what is left to publish is read again: the hook may have changed files.
 */
async function published(api: Api, target: TaskTarget, act: PublishHook, pastHook: boolean) {
    const { taskId } = target;
    const { notePublishing } = useStore.getState();
    notePublishing(taskId, true);
    try {
        await publishedOnce(api, target, act, pastHook);
    } catch (error) {
        useStore.getState().report(error);
    } finally {
        notePublishing(taskId, false);
        useStore.getState().worktreeMoved(taskId);
    }
}

/**
 * Reads the account's usage, unless an event has said what it is meanwhile: what was read can
 * be older than what that said.
 */
function readAccountUsage(api: Api) {
    void reporting(async () => {
        const usages = usagesByKey(await api.accountUsages());
        // Each account can be overtaken independently while this read is under way.
        useStore.setState((state) => ({ accountUsages: { ...usages, ...state.accountUsages } }));
    });
}

/**
 * Reads the tree again for an event that changes what it holds: one from a session it does
 * not know, which an agent started, the closing of one by an agent or another window, or a
 * command such as `/model` having set something of a session's.
 */
function readTreeIfChanged(api: Api, event: SessionEvent) {
    const unknown = !findSession(useStore.getState().projects, event.session_id);
    const changes = event.event.type === "closed" || event.event.type === "command_answered";
    if (unknown || changes) {
        void useStore.getState().refresh(api);
    }
}

/** An agent changed Swarmed's configuration from a session: what was read of it is out of date. */
function heardOfConfiguration(api: Api, once: OnceRead, event: SessionEvent) {
    if (event.event.type === "config_changed") {
        heardOfChange(api, once, event.event.kind);
    }
}

/**
 * An agent asked to show a session it started beside its own (`beside`), published on the
 * caller's id and never stored: it is no part of any conversation. The tree is read first, as
 * the new session may not be in it yet, and then the session is placed after the caller's pane
 * if there is room (`placeBeside`). Whether the event was that.
 */
function heardOfBeside(api: Api, published: SessionEvent): boolean {
    const { event } = published;
    if (event.type !== "beside") {
        return false;
    }
    void (async () => {
        await useStore.getState().refresh(api);
        await useStore.getState().placeBeside(api, published.session_id, event.session_id);
    })();
    return true;
}

/** The parts the settings' tabs are at, `tab` now at `part` where both are named. */
function partsWith(
    parts: State["settingsParts"],
    tab: SettingsTab | undefined,
    part: string | undefined,
): State["settingsParts"] {
    return tab === undefined || part === undefined ? parts : { ...parts, [tab]: part };
}

/**
 * Shows what one of Swarmed's own items in the menu bar stands for (`menu.rs`), or in the menu
 * bar icon's menu (`tray.rs`), which brings the window forward first: New task as ⌘N shows it,
 * and the inbox as ⌘I opens it, left open if it already is.
 */
export function menuChosen(item: string) {
    const { showBanner, showSettings, startNew, showInbox } = useStore.getState();
    if (item === "about" || item === "shortcuts") {
        showBanner(item);
    } else if (item === "settings") {
        showSettings(true);
    } else if (item === "new-task") {
        startNew();
    } else if (item === "inbox") {
        showInbox(true);
    }
}

/**
 * What a hook's or an installer's output is kept under: the repository and the task it was
 * printed for, or for an agent being installed, no repository and the agent's id.
 */
export function hookKey(project: string, task: string): string {
    return `${project}/${task}`;
}

/**
 * Opens the session a clicked notice is about. One of no session's (id 0), such as a task
 * removed by itself, opens nothing: the app has brought the window forward already.
 */
function openNoticed(api: Api, sessionId: number) {
    if (sessionId !== 0) {
        void useStore.getState().open(api, sessionId);
    }
}

/** The keyboard as a link meets it: whether the user is busy with it, and taking it away. */
export interface LinkKeyboard {
    /** Whether nothing has the keyboard but an empty text box, or nothing at all (`focusIsIdle`). */
    idle(): boolean;
    /** Takes the keyboard from whatever has it, so that no box keeps it under what a link brings. */
    release(): void;
}

/** The window's keyboard; with no document, as in a test, always idle. */
const WINDOW_KEYBOARD: LinkKeyboard = {
    idle: () =>
        typeof document === "undefined" || focusIsIdle(document.activeElement, document.body),
    release: () => {
        if (typeof document === "undefined") {
            return;
        }
        const active = document.activeElement;
        if (active instanceof HTMLElement) {
            active.blur();
        }
    },
};

/**
 * Opens what the `swarmed://` links handed to the app name, the oldest first, in the main
 * window alone: the tree is read again first, as a link may name what this window has not
 * heard of yet. A link only opens and fills: one refused is said, a place asked about waits in
 * a dialog, and a draft waits in New task's box for the user to read and send (`links.ts`).
 * While the user is busy, one that would change the screen is held instead (`linkWhen`).
 */
export async function drainLinks(api: Api, keyboard: LinkKeyboard = WINDOW_KEYBOARD) {
    await reporting(async () => {
        const waiting = await api.linksWaiting();
        if (waiting.length === 0) {
            return;
        }
        await useStore.getState().refresh(api);
        for (const opened of waiting) {
            if (linkWhen(opened, keyboard.idle()) === "hold") {
                useStore.setState({ linkHeld: opened });
            } else {
                linkOpened(api, opened, keyboard);
            }
        }
    });
}

/** Opens the link held while the user was busy, exactly as it would have opened as it came. */
export function showHeldLink(api: Api, keyboard: LinkKeyboard = WINDOW_KEYBOARD) {
    const held = useStore.getState().linkHeld;
    if (held !== null) {
        useStore.setState({ linkHeld: null });
        linkOpened(api, held, keyboard);
    }
}

/**
 * Opens what one link names, or says why it opens nothing. What has the keyboard lets it go
 * first, and nothing that appears takes it (`linkMoved`): a link never gives the keyboard to
 * anything. A link held before it goes, the newer having opened.
 */
function linkOpened(api: Api, opened: LinkOpened, keyboard: LinkKeyboard) {
    const { target, refused } = opened;
    const { report, projects, open, startNew } = useStore.getState();
    if (refused !== null) {
        report(`Could not open the link: ${refused}`);
        return;
    }
    if (target === null) {
        return;
    }
    keyboard.release();
    useStore.setState({ linkHeld: null, linkMoved: true });
    if (target.kind === "new_task") {
        useStore.setState((state) => linkFilled(state, target, opened.ignored));
        return;
    }
    const step = linkStep(target, projects, Date.now());
    if (step.kind === "ask") {
        useStore.setState({ linkAsk: step.ask });
    } else if (step.step.kind === "open") {
        open(api, step.step.sessionId).catch(report);
    } else {
        startNew(step.step.project);
    }
}

/**
 * After dropped events nothing on screen can be trusted: the transcripts are forgotten, and
 * what shows is read again, the history of every pane among it.
 */
function reloaded(api: Api) {
    const { panes, refresh } = useStore.getState();
    for (const read of askedReads.values()) {
        read.lagged = true;
    }
    for (const read of loading.values()) {
        read.missedEvent = true;
    }
    // A turn's end may be among what was missed, and with it the end of its running count.
    // The messages shown whole are kept by the places of their events, which can differ in the
    // list read again: they fold again. The rows themselves, and where the reader was among them,
    // go by numbers that do not (`rowNumbers`).
    useStore.setState({
        events: {},
        historyUpto: {},
        asked: {},
        planRevisions: {},
        openMessages: {},
        accountUsages: null,
        turnTokens: {},
    });
    // The end of a hook may be among it too: each card asks again, and shows what it has until
    // it is answered.
    dropped.times += 1;
    useStore.setState((state) => ({
        publishHooks: Object.fromEntries(
            Object.entries(state.publishHooks).map(([id, hooks]) => [id, hooksDoubted(hooks)]),
        ),
    }));
    readAccountUsage(api);
    readSchedulesIfShown(api);
    readWatchesIfShown(api);
    void refresh(api);
    for (const sessionId of panes) {
        void shown(api, sessionId);
        queuesUnread.add(sessionId);
    }
    unsentLookedAt(api);
}

/** See `State.doubtSession`: for one session what `reloaded` does for all of them. */
function doubted(api: Api, sessionId: number) {
    const [asked, history] = [askedReads.get(sessionId), loading.get(sessionId)];
    if (asked) {
        asked.lagged = true;
    }
    if (history) {
        history.missedEvent = true;
    }
    useStore.setState((state) => ({
        events: without(state.events, [sessionId]),
        historyUpto: without(state.historyUpto, [sessionId]),
        asked: without(state.asked, [sessionId]),
    }));
    // A card reads what it asks by itself (`useAsked`).
    const { link, panes } = useStore.getState();
    if (link.up && panes.includes(sessionId)) {
        void historyRead(api, sessionId);
    }
}

/**
 * Reads again, after dropped events, what says whether a half-given answer still has its request
 * and an edited message its place in the queue, wherever the session is: what became of either
 * was not heard, and one no longer on screen would otherwise be kept for good.
 */
function unsentLookedAt(api: Api) {
    const { halfAnswers, queueEdits } = useStore.getState();
    for (const id of Object.keys(halfAnswers).map(Number)) {
        answersLookedAt(api, id);
    }
    for (const id of Object.keys(queueEdits).map(Number)) {
        queuesUnread.add(id);
    }
    queuesRead(api);
}

/** The sessions whose queue is to be read, as events were dropped or the link was down. */
const queuesUnread = new Set<number>();

/** Reads the queues that are still to be read, each kept among them if the link fails it. */
function queuesRead(api: Api) {
    const { queueAnswer, report } = useStore.getState();
    for (const id of queuesUnread) {
        queuesUnread.delete(id);
        queueAnswer(id, api.sessionQueue(id)).catch((error: unknown) => {
            if (error instanceof LinkError) {
                queuesUnread.add(id);
            }
            report(error);
        });
    }
}

/**
 * Reads session `id`'s transcript if it holds a half-given answer and is not read, as after a
 * read that failed: without it, nothing tells whether the answer's request still waits.
 */
function answersLookedAt(api: Api, id: number) {
    if (useStore.getState().halfAnswers[id] !== undefined) {
        void historyRead(api, id);
    }
}

/**
 * What reporting `problem` changes: nothing where the line about the link (`phone/LinkLine.tsx`)
 * says it already, that something could not be read. That what someone pressed was not sent, or may
 * be done or not, it does not say.
 */
function reported(state: State, problem: unknown): Partial<State> {
    const pressed = problem instanceof NotSent || problem instanceof AnswerLost;
    const unread = problem instanceof LinkError && !pressed;
    return state.onePane && !state.link.up && unread ? {} : { problem: String(problem) };
}

/**
 * Reports why something could not be done that nobody pressed anything for: a link that is down is
 * no word to them, and it is done again by itself.
 */
export function reportUnasked(problem: unknown) {
    if (!(problem instanceof LinkError)) {
        useStore.getState().report(problem);
    }
}

/** Tells the Mac that session `sessionId` was read; again once the link is back (`readOnceUp`). */
async function markedRead(api: Api, sessionId: number) {
    await api.sessionMarkRead(sessionId).catch(reportUnasked);
}

/**
 * Keeps `state.link` in step with the link of a window elsewhere, and reads what could not be read
 * meanwhile once it is up. Returns what stops that.
 */
function linkFollowed(api: Api, once: OnceRead): () => void {
    if (!api.remote) {
        return () => undefined;
    }
    const followed = new LinkShown(
        api.remote,
        {
            last: () => treeReads.asked,
            begin: () => void useStore.getState().refresh(api),
        },
        useStore.getState().link,
        (link) => useStore.setState({ link }),
    );
    linkShown = followed;
    const unwatch = useStore.subscribe((state, before) => {
        if (state.link.up && !before.link.up) {
            readOnceUp(api, once);
        }
    });
    return () => {
        unwatch();
        followed.stop();
        if (linkShown === followed) {
            linkShown = null;
        }
    };
}

/**
 * Reads what is on screen and was not read as the link came up, or failed to be since: all else
 * was read again as the link was made (`reloaded`). What someone saw while it was down is read now.
 *
 * So is what of the reads made once failed (`firstReads.ts`): a window would else stay without its
 * theme, its wording or the kept prompts for as long as it is open.
 */
function readOnceUp(api: Api, once: OnceRead) {
    once.linkCameUp();
    for (const sessionId of useStore.getState().panes) {
        void historyRead(api, sessionId);
    }
    unsentLookedAt(api);
    readIfSeen(api);
}

/**
 * Marks every session on screen, in any pane, read, if the window is being looked at: an answer
 * there is read as it arrives, and otherwise when the window is.
 */
function readIfSeen(api: Api) {
    // A window put away in the Dock can still hold the focus; nobody reads it there.
    const seen = inView?.document.hasFocus() && inView.document.visibilityState === "visible";
    if (!seen) {
        return;
    }
    for (const sessionId of useStore.getState().panes) {
        readInPane(api, sessionId);
    }
}

/**
 * Marks session `sessionId`, which is in a pane, read, unless its conversation is out of sight
 * there: the phone screens show what its task changed in the place of that, or a file, a view or an
 * app over it (`phoneShows`), and nobody has seen an answer then. It is read as the conversation is
 * back.
 */
function readInPane(api: Api, sessionId: number) {
    const { onePane, phoneShows, markRead } = useStore.getState();
    const { tab, file, view } = phoneShows[sessionId] ?? CONVERSATION_SHOWN;
    if (!onePane || (tab === "talk" && file === null && view === null)) {
        markRead(api, sessionId);
    }
}

/**
 * Shows what the page before this one had on screen, from before the tree is read, so that
 * nothing else shows first. A session that is gone leaves with the first tree read, as any
 * session on screen does, and says nothing: their transcripts are read only after it.
 */
function openedAgain() {
    const kept = takeOnScreen();
    if (kept.tab !== null) {
        useStore.setState({ phoneTab: kept.tab });
    }
    // Kept by a full window with several side by side, they may open on the phone screens.
    const { panes, focused } = useStore.getState().onePane ? focusedAlone(kept) : kept;
    if (panes.length > 0) {
        useStore.setState({ panes, selectedSessionId: focused });
    }
}

/**
 * Loads the tree and keeps it in step with the sessions, in the main window: it also hears the
 * menu bar, the links handed to the app and the sessions' own windows going. The sessions on
 * screen before the page was loaded again are opened first (`reloadPage`). Returns what stops
 * that again.
 */
export function connect(api: Api): () => void {
    openedAgain();
    const stop = connected(api, onceRead(api));
    void phoneRead(api);
    void reporting(async () => {
        const read = await api.sessionWindows();
        // Along with any popped out while this was read.
        useStore.setState((state) => ({
            windowed: [...state.windowed, ...read.filter((id) => !state.windowed.includes(id))],
        }));
    });
    const subscriptions = [
        api.onMenu(menuChosen),
        api.onSessionWindowClosed((closed) => void windowWent(api, closed)),
        api.onLinkWaiting(() => void drainLinks(api)),
    ];
    // A link that started the app, or came while the window loaded, waits for it.
    void drainLinks(api);
    const unwatch = useStore.subscribe((state, before) => {
        if (state.projects !== before.projects && state.load === "ready") {
            windowsOfGone(api, state);
        }
        if (before.load !== "ready" && state.load === "ready") {
            for (const sessionId of state.panes) {
                void historyRead(api, sessionId);
            }
            // Read as the window is looked at, as an answer is: nobody may see it load again.
            readIfSeen(api);
        }
        if (state.phoneShows !== before.phoneShows || state.onePane !== before.onePane) {
            // A conversation may be in sight again, with an answer that came meanwhile.
            readIfSeen(api);
        }
    });
    return () => {
        unwatch();
        stop();
        unsubscribed(subscriptions);
    };
}

/**
 * Loads the tree and keeps it in step with the sessions in session `sessionId`'s own window,
 * whose panes hold it alone: it takes the draft handed over with the session, hands its draft
 * back when the user closes the window, and closes the window once the session leaves its
 * panes, which it does only by going, in whichever way (`leaving`). Returns what stops that.
 */
export function connectWindow(api: Api, sessionId: number): () => void {
    useStore.setState({ windowOf: sessionId, panes: [sessionId], selectedSessionId: sessionId });
    const once = onceRead(api);
    const stop = connected(api, once);
    void historyRead(api, sessionId);
    void (async () => {
        const draft = await api.sessionWindowDraft(sessionId).catch(() => null);
        if (draft !== null) {
            useStore.getState().putDraftBack(sessionId, draft);
        }
    })();
    const docked = (draft: Draft | null) =>
        api.sessionWindowDock(sessionId, draft, false).catch(useStore.getState().report);
    const subscriptions = [
        api.onWindowCloseAsked(() => void docked(useStore.getState().drafts[sessionId] ?? null)),
        // What the main window saved: read as it reads what it saved, never the files as they are.
        api.onConfigurationSaved(() => once.begin(CONFIGURATION)),
    ];
    const unwatch = useStore.subscribe((state, before) => {
        if (before.panes.includes(sessionId) && !state.panes.includes(sessionId)) {
            // Gone: nothing of it is handed back.
            void docked(null);
        } else if (before.load !== "ready" && state.load === "ready") {
            // Its row is in the tree only now: read as the window is looked at, as an answer is.
            readIfSeen(api);
        }
    });
    return () => {
        unwatch();
        stop();
        unsubscribed(subscriptions);
    };
}

/** Stops what `subscriptions` listen to, once each has started. */
function unsubscribed(subscriptions: Promise<() => void>[]) {
    for (const subscription of subscriptions) {
        void subscription.then((unsubscribe) => unsubscribe());
    }
}

/**
 * Loads the tree and keeps it in step with the sessions, in any window. Returns what stops that
 * again.
 */
function connected(api: Api, once: OnceRead): () => void {
    const { refresh, apply } = useStore.getState();
    const unlinked = linkFollowed(api, once);
    void refresh(api);
    problemsSaid = "";
    once.begin(CONFIGURATION);
    once.begin(["version"]);
    void reporting(async () => useStore.setState({ update: await api.updateState() }));
    readAccountUsage(api);
    // A run of voice input this window started before it was loaded again has no box here to
    // write into, and nobody sees it listen: it stops. The app stops only this window's own.
    void api.dictationStop().catch(() => undefined);
    // Nor has a pairing of the phone app a dialog any more: its code is not to stay good.
    if (api.remote === undefined) {
        void api.phonePairingEnd(null).catch(() => undefined);
    }
    // Fresh closures on every call: React mounts twice in development, and an `Api` that tells
    // listeners apart by identity would let the first mount's cleanup remove the second's.
    const reload = () => reloaded(api);
    const seenRead = () => readIfSeen(api);
    inView?.addEventListener("focus", seenRead);
    const subscriptions = [
        api.onSessionEvent((event) => {
            // `beside` before `apply`, so that it never enters a transcript.
            if (
                heardApart(api, once, event) ||
                heardOfDeletion(api, event) ||
                heardOfBeside(api, event)
            ) {
                return;
            }
            readTreeIfChanged(api, event);
            heardOfClosing(event);
            apply(event);
            const turnBegan = turnsBegan(useStore.getState().turnBegan, event, Date.now());
            if (turnBegan !== useStore.getState().turnBegan) {
                useStore.setState({ turnBegan });
            }
            heardOfConfiguration(api, once, event);
            answersLookedAt(api, event.session_id);
            if (movesBackground(event.event)) {
                useStore.setState((state) => ({ backgroundHeard: state.backgroundHeard + 1 }));
            }
            seenRead();
        }),
        api.onNoticeOpened((sessionId) => openNoticed(api, sessionId)),
        api.onEventsLagged(() => reload()),
        api.onHookOutput((output) =>
            useStore.setState((state) => ({
                hookLines: {
                    ...state.hookLines,
                    [hookKey(output.project, output.task)]: output.line,
                },
            })),
        ),
        api.onUpdateState((update) => useStore.setState({ update })),
        api.onDictation((event) => useStore.getState().hearDictation(api, event)),
    ];
    return () => {
        unlinked();
        inView?.removeEventListener("focus", seenRead);
        unsubscribed(subscriptions);
    };
}
