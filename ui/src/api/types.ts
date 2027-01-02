// The shapes swarmed-core serialises. Field names are the core's, so they stay snake_case.

export type Supervision = "ask" | "auto" | "bypass" | "plan";
export type SessionStatus = "idle" | "working" | "waiting" | "errored";
export type SetupStatus = "pending" | "ok" | "failed";

export interface Session {
    id: number;
    task_id: number;
    /** The id of the agent that runs the session. */
    agent: string;
    title: string;
    agent_session_id: string | null;
    model: string | null;
    supervision: Supervision;
    /** How hard the model thinks; `null` is the agent's default. */
    effort: Effort | null;
    status: SessionStatus;
    /** Whether its agent finished a turn, or stopped with an error, that nobody has looked at. */
    unread: boolean;
    /**
     * The session this one works for, if any: the one whose agent started it, or one the user
     * chose, in any task of the same repository.
     */
    parent: number | null;
    /**
     * Whether another session's agent started it in its own worktree, not the user: its first
     * message is that agent's words, and its turns are reported to that session.
     */
    spawned: boolean;
    /** What the session is for, by the name of its role, such as `planner`; `null` for none. */
    role: string | null;
    /** Whether the agent is asked for its fast mode, where it has one. */
    fast: boolean;
    /** The mark an agent or the user put on it, if any. */
    mark: Mark | null;
    /**
     * Whether the message it was made with waits for its task's setup: it goes once that
     * finishes well, or when the user starts it anyway.
     */
    waits_for_setup: boolean;
    /** Whether the user pinned it above its siblings that are not. A closed session keeps its pin. */
    pinned: boolean;
    /**
     * When it goes on by itself, the usage limit that stopped it reset, in seconds since 1970:
     * a message is sent to it then. `null` for not.
     */
    continue_at: number | null;
    /**
     * What its agent has running in the background now, sub-agents and commands apart. Not a
     * status: the session stays idle, and takes a message.
     */
    background: BackgroundCount;
    /**
     * The colour the user highlighted it in, where it is; `null` for none. Writing to it
     * leaves it, and so does closing it; a fork starts without one.
     */
    highlight: MarkColour | null;
    /**
     * Until when the user snoozed it, in seconds since 1970: out of the sidebar's list and the
     * inbox until then, its agent not stopped. `null` for not snoozed. Writing to it, a
     * permission request or a question, an error and closing it take it off; a turn that ends
     * well does not, and a fork starts without one.
     */
    snoozed_until: number | null;
    /**
     * Whether it is an interactive helper: Claude Code with its own screen, in a terminal of
     * its own that the user watches and answers, started by another session's agent for a
     * tool Claude Code offers only there. It has no transcript to show and takes no messages.
     */
    interactive: boolean;
    /**
     * When it was last active, in seconds since 1970: when its latest event was stored, or when
     * it was made if it has none.
     */
    active_at: number;
    /**
     * When its status or unread flag last changed, in seconds since 1970: how long it has
     * waited, failed or held an answer. `null` when not known, for a session an older Swarmed
     * made (`sinceWhen` falls back on `active_at`).
     */
    status_since: number | null;
    /**
     * The account its agent runs on, by name (`accounts.rs`); `null` for the main account, the
     * agent's own sign-in. Kept once the session has begun: its conversation is in that
     * account's directory.
     */
    account: string | null;
    /**
     * How full its context gets before Claude Code compacts it by itself, in tokens, passed as
     * `--autocompact` as its agent starts; `null` is Auto, the window Claude Code picks for the
     * model and account, which can be the model's whole window (its context reports say near
     * what it compacts). Claude Code's alone: other agents keep `null`.
     */
    compact_window: number | null;
    /**
     * The architect's session that has what this one waits for, to decide it in the user's place
     * (`deciding.ts`); `null` where it is the user's. It says something only while the session
     * waits.
     */
    waits_on: number | null;
}

/**
 * A session that works for another, directly or through others, as the core lists those under
 * one (`Descendant`).
 */
export interface Descendant {
    session: Session;
    /** How far below: 1 for one that works for it, 2 for one that works for such a one. */
    depth: number;
    closed: boolean;
}

/** How many things a session's agent has running in the background now, by kind. */
export interface BackgroundCount {
    /** Sub-agents at work. */
    agents: number;
    /**
     * Everything else left running: commands, shells an agent left open, and background
     * actions' runs.
     */
    commands: number;
}

/** The colours a mark or a highlight can have. Each theme draws its own. */
export type MarkColour = "green" | "blue" | "yellow" | "red" | "purple";

export const MARK_COLOURS: MarkColour[] = ["green", "blue", "yellow", "red", "purple"];

/** A colour and a few words on a session that say how its work stands. */
export interface Mark {
    colour: MarkColour;
    /** A few words beside the colour; may be empty. */
    label: string;
}

export interface Task {
    id: number;
    project_id: number;
    name: string;
    branch: string;
    base_ref: string;
    worktree_path: string;
    slot: number;
    setup: SetupStatus;
    /** Why its last setup did not finish well, in words; `null` once one did, or before any ended. */
    setup_reason: string | null;
    /** How its setup stands while it is not over; `null` once it is, well or not. */
    setting_up: SettingUp | null;
    /** Its `commit` or `push` hook while one runs, or waits for a place, in this Swarmed. */
    publish_hook: HookMark | null;
    archived: boolean;
    sessions: Session[];
    /** Ids of the sessions whose agent is running. */
    running: number[];
    /** Where the task's stack is opened by default: what its project says, or what it printed. */
    url: string | null;
    /** Every address the stack can be opened at, `url` first. */
    urls: string[];
    /** Whether the user keeps a note on the task. */
    has_note: boolean;
    /**
     * On a member task, the id of its group task: the task made in a group, whose folder holds
     * this worktree beside its siblings'. `null` for any other task.
     */
    group_task: number | null;
    /** How many closed sessions the task has, which can be listed and reopened. */
    closed: number;
    /** The environment of its project the task was set up in, if any. */
    environment: string | null;
    /**
     * The account its sessions on that account's agent run on, by name; `null` for the main
     * account. Set when the task is made, never changed.
     */
    account: string | null;
    /** How far along what the task keeps running is; `null` if its project starts nothing. */
    stack: StackState | null;
    /** Whether the user pinned it above its repository's tasks that are not. */
    pinned: boolean;
    /** The pull request of the branch its worktree is on, as the core last read it; `null` for none. */
    pull: Pull | null;
    /** When it was put away, in seconds since 1970; `null` while it is not. */
    done_at: number | null;
    /** Why it was put away, while it is. */
    done_why: DoneWhy | null;
    /** The number of the repository's GitHub issue it was started for; `null` for none. */
    issue: number | null;
    /** The Linear or Jira issue it was started for, by its key; `null` for none. */
    tracker_issue: TrackerIssue | null;
    /** Whether the task's own Chrome runs, here or in another Swarmed. */
    browser: boolean;
    /**
     * The task's devices that run, booted or booting, here or in another Swarmed, as written
     * down: none for a task archived.
     */
    devices: DeviceMark[];
    /** The colour the user highlighted it in, where it is; `null` for none. */
    highlight: MarkColour | null;
}

/** Why a task was put away: by the user, or by their rule for merged or idle tasks. */
export type DoneWhy = "hand" | "merged" | "idle";

/**
 * Where a task's setup is: making the worktree ready (a snapshot put in place), waiting for a
 * place among the repository's setups (`max_setups`), its `setup` hook, keeping a snapshot of
 * what it made, starting its stack.
 */
export type SetupStep = "preparing" | "waiting" | "hook" | "keeping" | "stack";

/** How a task's setup stands while it is not over. */
export type SettingUp =
    /** This Swarmed sets it up. `began` is in milliseconds since 1970. */
    | { state: "here"; step: SetupStep; began: number; latest: string | null }
    /** Another Swarmed on the same data sets it up. */
    | { state: "elsewhere" }
    /** It never finished, and nothing sets it up: the Swarmed that did ended first. */
    | { state: "interrupted" };

/** Why a setup was stopped. */
export type SetupStop = "removed" | "asked" | "user";

/** How a setup ended. */
export type SetupEnd =
    | { outcome: "done" }
    | { outcome: "failed"; reason: string }
    | { outcome: "stopped"; why: SetupStop; reason: string };

/** What a task's setup has come to, as it goes. */
export interface SetupProgress {
    task_id: number;
    step: SetupStep;
    /** When this setup began, in milliseconds since 1970: it tells one run from the next. */
    began: number;
    /** What it printed since the last report, each line ending in a newline. */
    output: string;
    /** Where in its log `output` starts and ends, in bytes. */
    from: number;
    to: number;
    /** How it ended, on its last report. */
    ended: SetupEnd | null;
}

/** The end of a task's setup log, from the start of a line. */
export interface SetupLog {
    text: string;
    /** Where in the log `text` ends, in bytes: what is published from there on comes after it. */
    end: number;
}

/** What a repository's own command stands before: a commit in a task's worktree, or a push from it. */
export type PublishHook = "commit" | "push";

/**
 * Why a hook was stopped before it ended: by the user, because whatever waited for it went (such
 * as an agent's command that was killed), for its task's removal, or because Swarmed quit.
 */
export type HookStop = "user" | "gone" | "removed" | "asked";

/** How a hook stands: waiting for a place (`max_hooks`), running, or over, one way or another. */
export type HookState =
    | { state: "waiting" }
    | { state: "running" }
    | { state: "passed" }
    | { state: "failed"; reason: string }
    | { state: "stopped"; why: HookStop; reason: string };

/**
 * One run of a task's `commit` or `push` hook. In a `publish_hook` event `output` is only what is
 * new since the report before; anywhere else it is the latest part of all it printed.
 */
export type HookRun = {
    /** Its number, which stops it. A later run has a higher one. */
    id: number;
    task_id: number;
    hook: PublishHook;
    /** The session whose agent commits or pushes; `null` when the user does. */
    session: number | null;
    /** When it began to wait or, once it runs, to run, in milliseconds since 1970. */
    began: number;
    /** How long it took from then on, in milliseconds, once it is over. */
    took: number | null;
    /** What it printed, as plain text, each line ending in a newline. */
    output: string;
    /** Where in all it printed `output` starts and ends, in bytes. */
    from: number;
    to: number;
} & HookState;

/** A hook under way, as the sidebar marks its task. */
export interface HookMark {
    hook: PublishHook;
    /** Whether it waits for a place, instead of running. */
    waiting: boolean;
    /** When it began to, in milliseconds since 1970. */
    began: number;
}

/** What asking for a commit or a push came to: done, or held by its hook, which did not pass. */
export type Published = { outcome: "done" } | { outcome: "held"; run: HookRun };

/** A task just started from a prompt, and its first session, whose prompt waits for the setup. */
export interface TaskStarted {
    task: Omit<
        Task,
        | "sessions"
        | "running"
        | "url"
        | "urls"
        | "has_note"
        | "closed"
        | "stack"
        | "setting_up"
        | "publish_hook"
    >;
    session: Session;
}

/** How a task is started from a prompt. */
export interface TaskStart {
    /** An existing branch to check out instead of making one. */
    branch: string | null;
    environment: EnvironmentChoice;
    /** The task's account; its first session takes it when it is for its agent. */
    account: AccountChoice;
    setup: SessionSetup;
    /** The first session's title, if a model named the task. */
    title: string | null;
    prompt: string;
    files: string[];
    /** The sessions the prompt mentions, by id: each one the new session could read. */
    sessions: number[];
    /** The pull requests and issues of the repository the prompt mentions, by number: each read first. */
    github: number[];
    /** Images pasted into the prompt, each in base64: the session's own once it is made. */
    images: string[];
    /** The number of the repository's GitHub issue the task is for, which it records. */
    issue: number | null;
    /** The Linear or Jira issue the task is for, by its key, which it records. */
    tracker_issue: TrackerIssue | null;
    /**
     * The number of the repository's pull request to work on: the task is made on its branch,
     * or for a fork's on a copy of its head. Never with `branch`.
     */
    pull: number | null;
}

/**
 * Where a repository's issues are (`IssueSource` in `issues/source.rs`): GitHub, as with none
 * set, a Linear team, or a Jira project or JQL filter, exactly one of the two, on a Jira site
 * by its hostname (`acme.atlassian.net`).
 */
export type IssueSource =
    | { kind: "github" }
    | { kind: "linear"; team: string }
    | { kind: "jira"; site: string; project: string | null; jql: string | null };

/** The trackers beside GitHub an issue can come from. */
export type Tracker = "linear" | "jira";

/** A Linear or Jira issue, by its key, such as `ENG-123`. */
export interface TrackerIssue {
    tracker: Tracker;
    key: string;
}

/** Which issue to read: GitHub's by its number, a tracker's by its key. */
export type IssueRef = number | string;

/**
 * Whether Swarmed is signed in to a tracker's MCP server, and as whom: `who` is the user's name
 * there, `null` while signed out. The sign-in itself stays in the macOS Keychain.
 */
export interface TrackerSignIn {
    tracker: Tracker;
    who: string | null;
}

/** A sign-in begun: the address to open in the browser, and what to wait on it by. */
export interface SignInStart {
    id: string;
    url: string;
}

/** A Jira site the user's Atlassian sign-in reaches, to pick a source's site from. */
export interface JiraSite {
    id: string;
    name: string;
    /** Its address, such as `https://acme.atlassian.net`, whose hostname a source keeps. */
    url: string;
}

/** Whose issues a list holds: everyone's, or those assigned to, opened by or mentioning the user. */
export type IssueWho = "anyone" | "assigned" | "authored" | "mentioned";

/** Whether an issue is open; one done or cancelled on Linear or Jira is closed. */
export type IssueState = "open" | "closed";

/** Which of a repository's issues to list. */
export interface IssueFilter {
    who: IssueWho;
    state: IssueState;
    /** Words to look for, in GitHub's search syntax on GitHub, plain words elsewhere; empty for none. */
    search: string;
    /** How many at most, up to 200. */
    limit: number;
}

/** One of a repository's issues, as a list shows it. Anyone can write one: nothing in it is run. */
export interface Issue {
    /** GitHub's number; for a tracker's issue, its key's number, which `key` is known by. */
    number: number;
    /** A Linear or Jira issue's key, such as `ENG-123`, which it is known by; `null` on GitHub. */
    key: string | null;
    title: string;
    state: IssueState;
    /** Where it is on GitHub, Linear or Jira. */
    url: string;
    /** The names of its labels. */
    labels: string[];
    /** The logins of the people it is assigned to. */
    assignees: string[];
    /** The login of whoever opened it; empty for an account that is gone. */
    author: string;
    /** When it last changed, as GitHub writes it. */
    updated_at: string;
    /**
     * Whether it is assigned to the user; false while `gh` does not say who they are, and for a
     * tracker's issue, true only in a list of those assigned to the user.
     */
    assigned_to_me: boolean;
    /** Whether the user opened it, told as `assigned_to_me` is, in a list of those they opened. */
    opened_by_me: boolean;
    /** How many comments it has; `null` when uncounted, as a tracker's are, never shown as 0. */
    comment_count: number | null;
}

/** One comment on an issue. */
export interface IssueComment {
    /** The login of whoever wrote it; empty for an account that is gone. */
    author: string;
    /** What it says, in Markdown; empty for one GitHub hides. */
    body: string;
    created_at: string;
    /** Why GitHub hides it, such as `spam` or `off topic`, if it does; its words are left out. */
    hidden: string | null;
}

/** An issue read whole: what it says, and its comments, oldest first. */
export interface IssueDetail extends Issue {
    created_at: string;
    /** What it says, in Markdown. */
    body: string;
    comments: IssueComment[];
}

/** A repository's issues, the latest changed first, or why none could be listed. */
export interface IssueList {
    issues: Issue[];
    /** Where they were asked for: the repository's issue source. */
    source: IssueSource;
    /** The tracker to sign in to, when not being signed in is why the list is empty. */
    sign_in: Tracker | null;
    /** Why there are none to show: no `gh`, not on GitHub, not signed in, in plain words. */
    unavailable: string | null;
    /** How many issues the filter picks in all, which may be more than are listed; `null` when unread. */
    total: number | null;
}

/**
 * What Claude Code keeps in its auto-memory for a repository, as the core reads its folder: the
 * index first, then the newest changed first. Read only: an agent's own files are its own and
 * the user's.
 */
export interface Memories {
    /** The folder Claude Code keeps them in, shared by every worktree of the repository. */
    folder: string;
    /**
     * Whether the folder is worked out from where Claude Code usually keeps it, since no session
     * of the repository has shown `/memory` yet to say where it is.
     */
    guessed: boolean;
    memories: Memory[];
}

/** One memory, as the list shows it: its file, and the name and description its head gives. */
export interface Memory {
    /** Its file's name in the folder, such as `MEMORY.md`: what `memory` reads it by. */
    file: string;
    /** The name its frontmatter gives; the file's name without `.md` when it gives none. */
    name: string;
    /** The line its frontmatter gives of what it is about; empty when it gives none. */
    description: string;
}

/**
 * A page of the conversations started outside Swarmed that no session holds, for taking one in:
 * a repository's, or every one of Claude Code's on this machine (`outside.rs`).
 */
export interface OutsideSessions {
    /** Newest changed first. */
    sessions: OutsideSession[];
    /** The agents that could not be asked, each in words. */
    problems: string[];
    /** Where the next page goes on from, which `outsideSessions` takes as `before`; `null` once there are no older ones. */
    older: Older | null;
}

/** Where a listing of conversations goes on from: the last of Claude Code's that a page read. */
export interface Older {
    /** When its transcript last changed, in Unix seconds. */
    changed_at: number;
    /** Claude Code's id for it. */
    id: string;
}

/**
 * A conversation started outside Swarmed that no session holds, and where it goes if it is taken
 * in. What the agent cannot tell is `null`.
 */
export interface OutsideSession {
    /** The agent that holds it, by its id. */
    agent: string;
    /** The agent's own id for the conversation. */
    id: string;
    title: string | null;
    /** The first message the user typed in it. */
    first_message: string | null;
    /** When it last changed, in Unix seconds. */
    changed_at: number | null;
    /** How many messages it holds. */
    messages: number | null;
    /**
     * Whether it is open elsewhere now, such as in a terminal: a move is refused while it is, a
     * copy goes on all the same.
     */
    open_elsewhere: boolean | null;
    /** The folder it ran in, as the agent says it. */
    folder: string;
    /** Where it goes when it is taken in. */
    goes: Goes;
}

/**
 * Where a conversation started outside Swarmed goes when it is taken in, by the folder it ran
 * in: `task`, moved into the task whose worktree it ran in; `in_task`, a copy in the task whose
 * worktree holds the folder; `new_task`, a copy in a new task of the repository; `new_repository`,
 * the same in a repository Swarmed does not have, added first from its main worktree; `chat`, a
 * copy in a new chat, for a folder in no repository.
 */
export type Goes =
    | { kind: "task"; project: string; task: string }
    | { kind: "in_task"; project: string; task: string }
    | { kind: "new_task"; project: string }
    | { kind: "new_repository"; repository: string }
    | { kind: "chat" };

/**
 * What a conversation taken in as a copy into a new task takes of the folder it ran in, beside
 * its commit: its uncommitted changes, tracked and untracked, or nothing of them.
 */
export type Changes = "copied" | "left_out";

/** Which of a repository's pull requests to list for reviewing. */
export type ReviewListKind = "requested" | "mine" | "open";

/** Where a pull request stands, as GitHub says. */
export type PullState = Pull["state"];

/** One of a repository's pull requests, as a review list shows it. Anyone can write one. */
export interface ReviewListEntry {
    number: number;
    title: string;
    /** The login of whoever opened it; empty for an account that is gone. */
    author: string;
    /** Its branch. */
    head: string;
    /** The branch it goes into. */
    base: string;
    draft: boolean;
    /** What its reviewers decided: `approved`, `changes_requested`, `review_required`, or `null`. */
    review: string | null;
    /** When it last changed, as GitHub writes it. */
    updated_at: string;
    /** How many of its checks came out each way, cancelled runs left out; `null` when they
     * could not be counted (`ReviewList.checks_unread`). */
    checks: CheckCounts | null;
}

/** A repository's pull requests for one list, or why none could be listed. */
export interface ReviewList {
    pulls: ReviewListEntry[];
    /** Why there are none to show: no `gh`, not on GitHub, no sign-in, in `gh`'s words. */
    unavailable: string | null;
    /** Why the pull requests' checks could not be counted though they were listed, in `gh`'s words. */
    checks_unread: string | null;
}

/** How many of a pull request's checks came out each way, as GitHub counts them for a list. */
export interface CheckCounts {
    passed: number;
    failed: number;
    running: number;
    skipped: number;
}

/** The side of a diff a line is on: as the file was (`left`), or as it is (`right`). */
export type DiffSide = "left" | "right";

/** Whether the user marked a file as read on GitHub, and whether it changed since. */
export type FileViewed = "viewed" | "unviewed" | "dismissed";

/** One file of a pull request, with the user's Viewed mark on GitHub. */
export interface ReviewFile {
    path: string;
    additions: number;
    deletions: number;
    viewed: FileViewed;
}

/** One comment of a thread on a pull request's lines. */
export interface ThreadComment {
    /** Its id on GitHub, which a reply names. */
    id: number;
    /** The login of whoever wrote it; empty for an account that is gone. */
    author: string;
    /** What it says, in Markdown. Anyone could write it. */
    body: string;
    created_at: string;
}

/** A thread of comments on a pull request's lines, or on a whole file. */
export interface ReviewThread {
    /** Its node id on GitHub. */
    id: string;
    path: string;
    /** The line it is on, in the diff as it is now; `null` for a thread on the whole file. */
    line: number | null;
    /** The first line of a thread on several, if it is on several. */
    start_line: number | null;
    side: DiffSide;
    /** The line it was made on, in the diff it was made on. */
    original_line: number | null;
    /** Whether the line it was made on has changed since. */
    outdated: boolean;
    resolved: boolean;
    /** Whether the user may answer it. */
    can_reply: boolean;
    /** Oldest first. */
    comments: ThreadComment[];
}

/** A review or a comment on a pull request's conversation. */
export interface ConversationItem {
    author: string;
    body: string;
    created_at: string;
    /** A review's verdict, such as `approved`, `changes_requested` or `commented`; `null` for a comment. */
    verdict: string | null;
}

/** One commit of a pull request. */
export interface PullCommit {
    oid: string;
    headline: string;
    author: string;
}

/** A pull request read whole for reviewing: what it says, its files, its threads and its diff. */
export interface PullUnderReview {
    number: number;
    title: string;
    /** What it says, in Markdown. Anyone could write it. */
    body: string;
    author: string;
    url: string;
    state: PullState;
    draft: boolean;
    /** Whether it comes from another repository, a fork, whose branch is not here. */
    fork: boolean;
    /** Its node id on GitHub. */
    node_id: string;
    /** Its branch. */
    head: string;
    /** The commit its branch was on when it was read: what a review is made on. */
    head_oid: string;
    /** The branch it goes into. */
    base: string;
    review: string | null;
    commits: PullCommit[];
    /** Its reviews and comments, oldest first. */
    conversation: ConversationItem[];
    files: ReviewFile[];
    threads: ReviewThread[];
    /** Every file's diff in one text, as `gh pr diff` prints it. */
    diff: string;
    /** Why GitHub would not give the diff, in `gh`'s words, if it would not. */
    diff_refused: string | null;
    /** What was left out past the first 100 files or threads, if anything was. */
    cut: string | null;
}

/** What a review says of a pull request as a whole. */
export type Verdict = "comment" | "approve" | "request_changes";

/** A comment on one line of a pull request's diff, as a review sends it. */
export interface LineComment {
    path: string;
    line: number;
    side: DiffSide;
    body: string;
}

/** A review to send: on the head the user read, with its verdict, summary and comments. */
export interface ReviewToSend {
    head_oid: string;
    verdict: Verdict;
    summary: string;
    comments: LineComment[];
}

/** What sending a review came to: sent, or held back since the head moved from the one read. */
export type ReviewSent = { kind: "sent"; url: string } | { kind: "head_moved"; now: string };

/** What working on a pull request starts from: its branch, and a task already on it, if any. */
export interface ReviewWork {
    head: string;
    fork: boolean;
    /** The name of a task whose worktree is on `head` now; `null` for none. */
    task: string | null;
}

/**
 * A guided reading of a pull request, written by an agent from its diff and its own text, with
 * no tools and no worktree, checked by the core and kept with the head it was written on. What
 * the writer wrote (titles, whys) came from text anyone could write: it is drawn as plain text
 * or `UntrustedMarkdown`, never in a view or a frame.
 */
export interface Guide {
    number: number;
    /** The commit the pull request's branch was on when it was written. */
    head: string;
    /** When it was written, as the store writes times. */
    written_at: string;
    writer: GuideWriter;
    /** The stops, in the order to read them. */
    stops: GuideStop[];
    /** The changes that need no decision, grouped by kind. */
    mechanical: MechanicalGroup[];
    /** Files the writer read that no stop or group names, in diff order. */
    not_covered: string[];
    /** Files that did not fit under the limit, which the writer saw only the names of. */
    unread: string[];
    /** What was cut from what the writer was given, said; `null` if nothing was. */
    cut: string | null;
}

/** The agent, and its model, a guide was written by. */
export interface GuideWriter {
    agent: string;
    /** `null` for the agent's own default. */
    model: string | null;
}

/** One stop of a guide: what to look at, why, and where. */
export interface GuideStop {
    title: string;
    /** What to look at and why, in Markdown. */
    why: string;
    /** Whether it needs a decision only a maintainer can make. */
    look_closely: boolean;
    places: GuidePlace[];
}

/** A file a stop points at, and the lines in it; `null` lines for the whole file's diff. */
export interface GuidePlace {
    path: string;
    lines: LineRange | null;
}

/** Lines `from` to `to`, both counted, on the new side of a diff. */
export interface LineRange {
    from: number;
    to: number;
}

/** Changes of one mechanical kind, and their files. */
export interface MechanicalGroup {
    kind: MechanicalKind;
    files: string[];
}

/** What kind of change needs no decision. */
export type MechanicalKind =
    "rename" | "formatting" | "generated" | "lockfile" | "snapshot" | "other";

/**
 * A stack whose command runs is "starting" until something answers at its address: it may
 * still be installing or building what it serves.
 */
export type StackState = "stopped" | "starting" | "running";

/**
 * A button of the user's own: it sends a prompt to the agent, or runs a command in the terminal
 * or in the background.
 */
export interface Action {
    /** What the button says. */
    name: string;
    /** A sign shown before the name, such as an emoji; may be empty. */
    icon: string;
    /** Sent to the agent of the session on screen; empty for one that runs a command. */
    prompt: string;
    /** Typed into the session's terminal, or run out of sight; empty for one that sends a prompt. */
    command: string;
    /**
     * Whether the command runs out of sight, with nothing typed into the terminal
     * (`actionRun`). Only a command can; always `false` for a prompt.
     */
    background: boolean;
    /** Whether it belongs to one repository and not to all. */
    of_project: boolean;
}

/** A background action's run as it stands, once started or soon after (`actionRun`). */
export interface ActionRun {
    /** How it is stopped and its output read. */
    id: number;
    state: BackgroundState;
    /** What it exited with, once it ended; `null` while it runs, and when a signal ended it. */
    code: number | null;
}

/** A prompt kept to be sent again. `{{something}}` in its text marks a place to fill in. */
export interface Template {
    name: string;
    /** What New task's chip says in place of `/name`: a few words. Empty for none. */
    label: string;
    text: string;
}

/** A day of the week, as a schedule names it. */
export type Weekday = "mon" | "tue" | "wed" | "thu" | "fri" | "sat" | "sun";

/** When a schedule sends its prompt. Times of day are local, `HH:MM`. */
export type ScheduleRule =
    /** Once, at `at`, in seconds since 1970. */
    | { kind: "once"; at: number }
    /** First at `from`, in seconds since 1970, then every `hours` (1 to 168). */
    | { kind: "every"; hours: number; from: number }
    | { kind: "daily"; time: string }
    | { kind: "weekdays"; days: Weekday[]; time: string };

/** Where a schedule sends its prompt. */
export type ScheduleTarget =
    | { kind: "session"; session_id: number }
    /** A new session of the task each run, started as `start` says. */
    | { kind: "new_session"; task_id: number; start: SessionSetup }
    /**
     * A new task of the repository, for a schedule that runs once only, set up as `task` says;
     * always there when read, and left out when sent for a task set up as the repository's
     * default.
     */
    | { kind: "new_task"; project_id: number; start: SessionSetup; task?: TaskSetup };

/**
 * What a new task a schedule starts is set up with beyond its first session's setup, as New
 * task sets one up (`TaskSetup` in `schedules.rs`).
 */
export interface TaskSetup {
    /**
     * Its name, as New task gives it on an existing branch or a pull request; `null` for one
     * named at the run.
     */
    name: string | null;
    /** An existing branch to check out instead of making one. */
    branch: string | null;
    environment: EnvironmentChoice;
    /**
     * The account it runs on; left out for the repository's default, as the core keeps one that
     * chooses none, and as one kept before there were accounts reads.
     */
    account?: AccountChoice;
    /** The number of the repository's issue the task is for. */
    issue: number | null;
    /**
     * The Linear or Jira issue the task is for, by its key. Left out when it is for none, as the
     * core writes it so that older Swarmeds read the schedule, and as one kept before reads.
     */
    tracker_issue?: TrackerIssue | null;
    /** The number of the repository's pull request it works on. Never with `branch`. */
    pull: number | null;
    /** The files its first message points the agent at. */
    files: string[];
    /** The sessions its first message mentions, by id. */
    sessions: number[];
    /** The pull requests and issues its first message mentions, by number: read at the run. */
    github: number[];
    /** Images pasted into its first message, by the names the schedule keeps them under. */
    images: string[];
}

/** A schedule as it is made or changed: a prompt, a time, and where it goes. */
export interface NewSchedule {
    prompt: string;
    rule: ScheduleRule;
    target: ScheduleTarget;
    /**
     * Pasted images to keep until a new task's run, each in base64: added to its
     * `target.task.images`. Only for a new task.
     */
    images?: string[];
}

/**
 * Why a schedule or a watch is paused, as a kind (`schedules/kinds.rs`); `other` for a kind a
 * newer Swarmed knows. `at_limit` is a watch's only.
 */
export type PausedKind =
    | "by_you"
    | "session_closed"
    | "session_gone"
    | "task_removed"
    | "repository_gone"
    | "start_failed"
    | "at_limit"
    | "other";

/**
 * How a run of a schedule or a watch went, as a kind; `other` for a kind a newer Swarmed knows.
 * `no_room` and `passed_over` are a watch's only. How late it went is in the words alone.
 */
export type RunKind =
    | "sent"
    | "queued"
    | "started_session"
    | "started_task"
    | "skipped"
    | "failed"
    | "missed"
    | "not_sent"
    | "no_room"
    | "passed_over"
    | "other";

/**
 * Where a schedule or a watch goes, in parts, as they are when it is read; each `null` where
 * there is none or it is gone. A chat has a `task` (its name) and no `repository`.
 */
export interface TargetParts {
    /** The session's title; `null` for one with no title yet, which is said by its number. */
    session_title: string | null;
    repository: string | null;
    /** The task, or a chat by its name; `null` for a new task. */
    task: string | null;
}

/** A schedule as the core keeps it (`schedules.rs`). */
export interface Schedule extends NewSchedule {
    id: number;
    /** Where it goes, in words: "Fix login (demo / one)". */
    where: string;
    /** Where it goes, in parts. */
    target_parts: TargetParts;
    /** When it runs next, in seconds since 1970; `null` while paused, or a one-off that went. */
    next_at: number | null;
    /** Why it is paused, in words; `null` while it runs. */
    paused: string | null;
    /** Why it is paused, as a kind; `null` while it runs. */
    paused_kind: PausedKind | null;
    /** When it last came due or ran, in seconds since 1970, whether or not it went. */
    last_at: number | null;
    /** How the last run went, in words: "Sent", "Skipped: …", "Failed: …". */
    last: string | null;
    /** How the last run went, as a kind; `null` before its first. */
    last_kind: RunKind | null;
    /** The session the last run went to or started. */
    last_session: number | null;
    /** How many runs it missed, while no Swarmed ran or the previous run was still busy. */
    missed: number;
    created_at: number;
}

/** What marks a message a schedule sent: which, when it was due, and whether it went late. */
export interface Scheduled {
    schedule: number;
    /** When it was due, in seconds since 1970. */
    due: number;
    late: boolean;
}

/** What a watch looks for on GitHub, in its repository (`watches.rs`). */
export type WatchFor =
    /** Workflow runs that failed, on `branch` and of `workflow` if they say. */
    | { kind: "failed_runs"; branch?: string | null; workflow?: string | null }
    /** Issues opened, with `label` if it says. */
    | { kind: "issues"; label?: string | null }
    /** Pull requests opened, leaving out the user's own with `not_mine`. */
    | { kind: "pulls"; not_mine?: boolean };

/** What a watch saw on GitHub; `other` for a kind a newer Swarmed knows. */
export type WatchedKind = "run" | "issue" | "pull" | "other";

/**
 * What marks a message a watch sent: the watch, what it saw by its number or run id, where that
 * is, and its title, which anyone on GitHub wrote: drawn as plain text only, never as Markdown.
 */
export interface Watched {
    watch: number;
    kind: WatchedKind;
    number: number;
    url: string;
    title: string;
}

/** A watch as it is made or changed: its repository, what it looks for, a prompt and where. */
export interface NewWatch {
    project_id: number;
    looks_for: WatchFor;
    /** The prompt as the user wrote it, with places to fill in such as `{{issue.title}}`. */
    prompt: string;
    /** Where, within its repository. */
    target: ScheduleTarget;
    /** How many runs it may start in any hour, 1 to 20. */
    per_hour: number;
}

/** One run a watch started, or tried to. */
export interface WatchRun {
    at: number;
    kind: WatchedKind;
    number: number;
    /** What GitHub calls it: plain text only. */
    title: string;
    url: string;
    /** How it went, in words: "Sent", "Started task issue-12", "Failed: …". */
    went: string;
    /** How it went, as a kind. */
    went_kind: RunKind;
    session_id: number | null;
    task_id: number | null;
}

/** A watch as the core keeps it. */
export interface Watch extends NewWatch {
    id: number;
    /** Its repository's name. */
    project: string;
    /** Where it goes, in words: "A new task in storefront". */
    where: string;
    /** Where it goes, in parts. */
    target_parts: TargetParts;
    /** Why it is paused, in words; `null` while it looks. */
    paused: string | null;
    /** Why it is paused, as a kind; `null` while it looks. */
    paused_kind: PausedKind | null;
    /** When it last looked, in seconds since 1970; `null` before its first look. */
    looked_at: number | null;
    /** How its last look went, in words: "Took stock: …", "Nothing new", "Could not look: …". */
    look: string | null;
    /** The runs it started, the latest first, a few at most. */
    started: WatchRun[];
    created_at: number;
}

/** How many turns ended, and how many of them said what they cost. */
export interface Coverage {
    turns: number;
    /** Those whose agent said what they cost, nothing included. */
    priced: number;
}

/**
 * What the agents report their work has cost, in US dollars at API prices. The sums leave out
 * turns whose agent said no cost, which `coverage` counts.
 */
export interface Costs {
    today: number;
    /** The last seven days, today included. */
    week: number;
    total: number;
    /** The most expensive tasks, the most expensive first. */
    tasks: { project: string; task: string; usd: number }[];
    /** The last days on which something was spent, the newest first. */
    days: { day: string; usd: number }[];
    /** How many turns `today`, `week` and `total` cover, of how many. */
    coverage: { today: Coverage; week: Coverage; total: Coverage };
}

/** What a task's setup produced, kept for new tasks of its environment to start from. */
export interface Snapshot {
    /** The environment whose tasks start from it; `null` for tasks without one. */
    environment: string | null;
    /** The task it was taken from. */
    task: string;
    /** When it was taken, in seconds since 1970. */
    taken_at: number;
    /** How many files and folders git ignores were kept, counted at the top of each. */
    entries: number;
    /**
     * Whether the files its environment's dependencies are pinned in have changed on the base
     * branch since: the next task started from the base takes its place.
     */
    behind: boolean;
}

/** The turns of one day on one model of one agent in one task, added up. */
export interface TurnStats {
    /** The day, as `YYYY-MM-DD` in local time. */
    day: string;
    project: string;
    task: string;
    agent: string;
    model: string;
    turns: number;
    /** How many of the turns failed or were interrupted. */
    failed: number;
    /** In US dollars at API prices, as the agents report it: the sum over the `priced` turns. */
    usd: number;
    /** How many of the turns said what they cost; the others' agents said none. */
    priced: number;
    /** How long the turns took in all, as far as that was measured. */
    duration_ms: number;
}

/** One session in which the words searched for were said. */
export interface SearchHit {
    session_id: number;
    title: string;
    project: string;
    task: string;
    /** Whether the session was closed, and has to be reopened to be read. */
    closed: boolean;
    /** The newest place the words were said, with a little of what stands around them. */
    snippet: string;
    /** Whether the user said it, not the agent. */
    by_user: boolean;
    /** How many of the session's messages hold the words. */
    matches: number;
}

/** What kind of place a find found: a repository, a task or a chat, or a session. */
export type FoundKind = "project" | "task" | "session";

/**
 * A repository, task or session found by what it is called: its name or title, a branch its
 * worktree was on, its pull request's number or title, or its issue's number.
 */
export interface Found {
    kind: FoundKind;
    /** The repository it is, or is in. */
    project: string;
    /** Whether that is the home of the chats, not a repository. */
    chats: boolean;
    /** The task it is, or is in; `null` for a repository. */
    task: string | null;
    /** The session it is; `null` for a repository or a task. */
    session_id: number | null;
    /** The session's title, else the task's name, else the repository's name. */
    title: string;
    /**
     * The first of the task's branches, its own then those its worktree was seen on, that a word
     * stands in, else its own; `null` for a repository or a chat, which has no branch.
     */
    branch: string | null;
    /** The number of the task's pull request, as last read. */
    pull: number | null;
    /** Its title. */
    pull_title: string | null;
    /** The number of the GitHub issue the task was started for. */
    issue: number | null;
    /** Whether the task, or the session's task, is put away. */
    put_away: boolean;
    /** Whether the session is closed, and has to be reopened to be gone to. */
    closed: boolean;
}

/**
 * What a `swarmed://` link opens, as the core resolved it (`links.rs`): a repository's New
 * task, a task, a session, or New task with a draft filled in. Each says what the window needs
 * to ask before it opens anything: a put-away task, a closed session.
 */
export type LinkTarget =
    | { kind: "repository"; project: string }
    | { kind: "task"; project: string; task: string; put_away: boolean }
    | { kind: "session"; session_id: number; project: string; task: string; closed: boolean }
    | {
          kind: "new_task";
          /** `null` for a chat. */
          project: string | null;
          /** The draft, as plain text the core cleaned: never sent by the link. */
          text: string;
          /** The agent to preselect, by its id; one not set up is left out by the core. */
          agent: string | null;
          /** The model to preselect, by its value. */
          model: string | null;
      };

/** A link handed to the app, resolved: what it opens, or why it opens nothing. */
export interface LinkOpened {
    /** `null` when it was refused. */
    target: LinkTarget | null;
    /** Why it opens nothing, in words; `null` when it opens something. */
    refused: string | null;
    /** The names of the parameters it had that were left out, such as `mode`. */
    ignored: string[];
}

/** What of a task's work has not left its worktree yet. */
export interface Unpublished {
    /** How many files are changed, added or removed and not committed. */
    changed: number;
    /** How many commits are not on the branch's upstream, or its base if never pushed. */
    unpushed: number;
    /** Whether the branch has been pushed before. */
    pushed_before: boolean;
    /**
     * The branch the worktree is on: the task's own unless something switched it, and null
     * when it is on no branch at all. The figures above are that branch's.
     */
    branch: string | null;
    /**
     * Every branch the worktree has been seen on that is still there, the task's own first.
     * More than one means something switched it.
     */
    branches: string[];
    /** Whether a rebase is under way, which leaves the worktree on no branch until it is over. */
    rebasing: boolean;
}

/** A title and a description to start a pull request from. */
export interface PullDraft {
    title: string;
    body: string;
}

/** One check on a pull request: a CI job, or a status another service reported. */
export interface Check {
    name: string;
    /** The workflow it is a job of, if it is one: "E2E" for its job "shard 3". */
    workflow: string | null;
    outcome: "passed" | "failed" | "running" | "skipped";
    /** Where its details are, if it said. */
    url: string | null;
    /**
     * Whether a rule of the repository requires it to pass before a merge, as read when the
     * pull request was last read on demand (`gh pr checks --required`); `null` while that was
     * not read, which says nothing either way.
     */
    required: boolean | null;
    /**
     * What a failed one reported, in one line of plain text, from its check run: only in what
     * `taskPullCheckSummaries` answers, never in a pull request as read. Whoever runs CI on the
     * repository writes it: drawn as text only, never as Markdown or HTML.
     */
    summary?: string;
}

/** The pull request of a task's branch, as the GitHub CLI reports it. */
export interface Pull {
    number: number;
    title: string;
    url: string;
    state: "open" | "merged" | "closed";
    draft: boolean;
    /** What its reviewers decided, such as `approved`; `null` if no review is asked for. */
    review: string | null;
    checks: Check[];
    /** Whether its branch conflicts with its base, as GitHub last worked it out. */
    conflicts: boolean;
    /** Its head commit, which a merge names so that only what was read is merged. */
    head: string;
    /** The branch it goes into. */
    base: string;
    /** The method GitHub merges it with once its requirements are met, while auto-merge is on. */
    auto_merge: MergeMethod | null;
    /**
     * Whether GitHub would merge it now: `clean`, `unstable` (checks no rule requires did not
     * pass), `has_hooks`, `blocked` (a requirement is not met), `behind`, `dirty` or `draft`;
     * `null` while GitHub has not worked it out.
     */
    merge_state: string | null;
    /** When it was merged, as GitHub writes it (`2026-11-20T10:00:00Z`), if it was. */
    merged_at: string | null;
}

/** What became of linking a new pull request from one sibling's description. */
export type LinkOutcome = "linked" | "already" | "failed";

/**
 * One open pull request of a member task's siblings, after the new one was linked from its
 * description (`task_pull_link_siblings`): linked now, linked already, or failed, with `gh`'s
 * words in `why`.
 */
export interface SiblingLink {
    /** The sibling's repository. */
    repository: string;
    number: number;
    url: string;
    outcome: LinkOutcome;
    /** What `gh` said, for `failed`; `null` otherwise. */
    why: string | null;
}

/** How a pull request's commits go into its base. */
export type MergeMethod = "merge" | "squash" | "rebase";

/**
 * When, and past what, a pull request is merged: now unless a check failed, now although
 * checks failed, now past the repository's requirements as its admin, or by GitHub's own
 * auto-merge once they are met.
 */
export type MergeWhen = "now" | "force" | "bypass" | "auto";

/** What a repository allows for merging, and what the user may do there. */
export interface MergeRules {
    /** The methods it allows, in the order GitHub lists them. */
    methods: MergeMethod[];
    /** The method a merge starts on: the last used there, the user's own default, or the first. */
    method: MergeMethod | null;
    /** Whether it allows auto-merge. */
    auto_merge: boolean;
    /** Whether the user administers it, which lets them merge past its requirements. */
    admin: boolean;
}

/** What came of a merge: merged, taken by a merge queue, auto-merge on or off, or not known yet. */
export type MergeOutcome = "merged" | "queued" | "auto_merge" | "auto_merge_off" | "asked";

/** What came of a merge, and the pull request as read after it. */
export interface MergeReport {
    outcome: MergeOutcome;
    pull: Pull | null;
}

/** Someone who can be asked to review a pull request. */
export interface Reviewer {
    /** Their GitHub login, which asking names. */
    login: string;
    /** The name they gave GitHub, if they gave one. */
    name: string | null;
    /** Whether GitHub suggests them for this pull request. */
    suggested: boolean;
    /** Whether they are asked already, and have not reviewed since. */
    requested: boolean;
}

/** Who can be asked to review a pull request. */
export interface ReviewerList {
    /** GitHub's suggestions first, then the people the repository can assign, each once. */
    people: Reviewer[];
    /** Whether the repository can assign more people than were read: only the first hundred are. */
    cut: boolean;
}

/**
 * What changed on a task's pull request: who reviewed or commented, never what they wrote.
 * `fixes_paused` once its news went to the agent by itself `per_hour` times in an hour, and
 * stops going until resumed; or, with `without_you` (left out when false), that often without a
 * message from the user while the agent is asked to push its fixes, and stops until they write
 * in the task or resume it. `fixes_resumed` once it goes on; `fix_not_sent` when news due could
 * not be delivered to the session, `why` in Swarmed's words, and nothing was counted.
 */
export type PullChange =
    | { kind: "checks_failed"; checks: string[] }
    | { kind: "checks_passed" }
    | { kind: "changes_requested"; by: string[] }
    | { kind: "approved"; by: string[] }
    | { kind: "reviewed"; by: string[] }
    | { kind: "commented"; by: string[] }
    | { kind: "conflicts" }
    | { kind: "merged" }
    | { kind: "closed" }
    | { kind: "fixes_paused"; per_hour: number; without_you?: boolean }
    | { kind: "fixes_resumed" }
    | { kind: "fix_not_sent"; why: string };

/**
 * What a message Swarmed sent by itself with a pull request's news held: how many failed
 * checks, whether a conflict with the base, how many review comments. Only counts: GitHub's
 * text went to the agent alone.
 */
export interface PullFix {
    number: number;
    url: string;
    checks: number;
    conflicts: boolean;
    remarks: number;
}

/** How sending a task's pull request news by itself stands. */
export interface PullFixes {
    /** Whether it paused at the cap, until the user resumes it, or writes if `without_you`. */
    paused: boolean;
    per_hour: number;
    sent_last_hour: number;
    /** When it last sent, in seconds since 1970; `null` if it has not. */
    last_sent_at: number | null;
    /**
     * Whether it paused because it sent that often without a message from the user, with the
     * agent asked to push its fixes, and not that often in an hour. Left out when false.
     */
    without_you?: boolean;
}

/**
 * Which environment a new task is set up in: the project's default one (or its own setup when
 * it has none), the project's own setup, or the one of this name.
 */
export type EnvironmentChoice = "default" | "own" | { named: string };

/**
 * Which account a new task runs on: the repository's default one (the main account when it has
 * none), the main account, Claude Code's own sign-in, or the one of this name (`accounts.rs`).
 */
export type AccountChoice = "default" | "main" | { named: string };

/**
 * A sign-in of an agent's other than its own, such as a work subscription of Claude Code's. Never
 * a credential: the user signs it in with `sign_in`, then `/login`.
 */
export interface Account {
    name: string;
    /** The agent it is for: only Claude Code for now. */
    agent: string;
    /** The directory the agent is started with, Claude Code's `CLAUDE_CONFIG_DIR`. */
    dir: string;
    /** What the user runs in a terminal to sign it in, followed by `/login` there. */
    sign_in: string;
}

/**
 * One way of setting a project's tasks up on this machine. Whatever is left empty is as the
 * project's own configuration has it.
 */
export interface Environment {
    /** Runs once after a task's worktree is created, and has to finish. */
    setup: string;
    /** Started once setup is done and left running: a dev server and the like. */
    start: string;
    /** Runs when the stack is stopped, before what `start` left running is ended. */
    stop: string;
    /** Runs before a task's worktree is removed. */
    teardown: string;
    /** Where a task's running stack is reached in a browser. */
    open_url: string;
    /** Base ports by name: a task gets its own number for each as `{{port.<name>}}`. */
    ports: Record<string, number>;
    /** Variables for the hooks and for the agents working in the task. */
    env: Record<string, string>;
    /**
     * How many of the project's stacks may run for one of this environment's tasks to start its
     * own. Left out, the project's own `max_stacks`.
     */
    max_stacks?: number;
    /**
     * How many of the project's tasks may run their setup at once for one of this environment's
     * tasks to run its own; 0 is no limit. Left out, the project's own `max_setups`.
     */
    max_setups?: number;
    /** Runs before a commit in a task's worktree. Left out, the project's own `commit` hook. */
    commit?: string;
    /** Runs before a push from a task's worktree. Left out, the project's own `push` hook. */
    push?: string;
    /**
     * How many of the project's `commit` and `push` hooks may run at once for one of this
     * environment's tasks to run its own; 0 is no limit. Left out, the project's own `max_hooks`.
     */
    max_hooks?: number;
    /**
     * The tracked files its dependencies are pinned in: once one changes on the base branch, the
     * next task started from it keeps a newer snapshot. Left out, the project's `snapshot_keys`.
     */
    snapshot_keys?: string[];
}

/** One file or folder in a folder of a task's worktree. */
export interface FileEntry {
    name: string;
    /** Whether it is a folder that can be listed in turn. */
    dir: boolean;
}

/** What one folder of a task's worktree holds: folders first, then files. */
export interface FileListing {
    entries: FileEntry[];
    /** How many more there are than are listed. */
    more: number;
}

/** One file a task has changed since its branch left its base. */
export interface FileChange {
    /** The path, relative to the worktree. */
    path: string;
    kind: "added" | "modified" | "deleted";
    /** Lines added and removed; `null` for a binary or very large file. */
    added: number | null;
    removed: number | null;
}

/** One file's changes as a unified diff. */
export interface FileDiff {
    text: string;
    /** Whether the diff was too long and its end is missing. */
    truncated: boolean;
    /** Whether git ignores the file now: a comment on one of its lines goes without the line's text. */
    ignored: boolean;
}

/** Which version of a changed file: as it was, or as it is. */
export type VersionSide = "old" | "new";

/** One version of a changed file, as the core reads it. */
export type FileVersion =
    /** None on that side: the file was added (old side) or deleted (new side). */
    | { kind: "absent" }
    /** An image, as a `data:` address the core checked (PNG, JPEG, GIF, WebP or SVG). */
    | { kind: "image"; address: string; bytes: number }
    /**
     * Text, cut at a size as diffs are. `opens` when the system's viewer can show it: a file's
     * contents with an image's or a PDF's name.
     */
    | { kind: "text"; text: string; truncated: boolean; bytes: number; opens: boolean }
    /**
     * Anything else, said in words: "a TIFF image", "a binary file", "a link"… `opens` as for
     * text: a link's name may be an image's, but it is no file's contents.
     */
    | { kind: "other"; what: string; bytes: number; opens: boolean };

/** One file of a task's worktree as it is, read to be shown in the window. */
export interface TaskFile {
    /** Its contents: text cut as a diff is, an image, or what it is in words. */
    version: FileVersion;
    /**
     * Whether git ignores it, such as `.env`, or cannot say: a comment on one of its lines goes
     * to the agent without the line's text.
     */
    ignored: boolean;
}

/**
 * One turn of a session whose checkpoints are kept: a message sent to its agent, and what came
 * of it. The core keeps the latest 50 of each session.
 */
export interface Turn {
    /** The message that began it, counting from 0 every message sent into the session. */
    message: number;
    /** The start of that message. */
    words: string;
    /** When the message went, in milliseconds since 1970. */
    at_ms: number;
    /** Whether its end was recorded; without one, its changes are counted up to now. */
    ended: boolean;
    /** The titles of the task's other sessions at work while it was: their changes are in it too. */
    beside: string[];
}

/**
 * Who wrote the lines the task's diff adds to one file, as the task's checkpoints tell it
 * (`task_line_authors`): the turns named, and the added lines in runs of one author.
 */
export interface LineAuthors {
    /** The turns the runs name, each once, in the order they began. */
    turns: AuthorTurn[];
    /** The lines the task's diff adds, in runs of one author, by their numbers in the file now. */
    runs: AuthorRun[];
}

/** A turn that wrote some of a file's added lines. */
export interface AuthorTurn {
    session: number;
    /**
     * The session's place among all the task's sessions, oldest first, from 0: what a colour is
     * picked by, so one session has one colour in every file.
     */
    place: number;
    /** The session's title now. */
    title: string;
    /** The message that began the turn, as `Turn.message` counts. */
    message: number;
    /** The turn's first words, as `Turn.words`. */
    words: string;
}

/** Added lines one after another with one author: from `from` to `to`, both 1-based and in. */
export interface AuthorRun {
    from: number;
    to: number;
    by: LineAuthor;
}

/** One turn, by its session and the message that began it. */
export interface TurnRef {
    session: number;
    message: number;
}

/** Who wrote a line. */
export type LineAuthor =
    /** Written during these turns; more than one when several sessions were at work at once. */
    | { kind: "turns"; turns: TurnRef[] }
    /** Between turns: the user's editor or terminal, a hook, a `git pull`. */
    | { kind: "outside" }
    /** Before the oldest checkpoint kept, or before the task had any. */
    | { kind: "earlier" };

/** A file git does not track that was too large to keep in a checkpoint. */
export interface SkippedFile {
    path: string;
    bytes: number;
}

/** What taking a session back to before one of its messages would do now. */
export interface RewindCheck {
    /** Why it cannot be taken back now, if it cannot. */
    refused: string | null;
    /** Why its files cannot go back with it now, if they cannot. */
    files_refused: string | null;
    /** Whether the agent resumes its own conversation there; otherwise it starts a new one. */
    resumes: boolean;
    /** What taking the files back would change, from now to before the message. */
    files: FileChange[];
    /** Commits made since the message, which stay on the branch; `null` when not known. */
    commits_since: number | null;
}

/** One question asked on the side of a session (`/btw`), and its answer. */
export interface SideTurn {
    question: string;
    answer: string;
}

/**
 * The answer to a side question, and who gave it: the session's agent, on the model the
 * settings choose for it, or the session's own (`null`: the agent's default).
 */
export interface SideAnswer {
    answer: string;
    agent: string;
    model: string | null;
}

/** What came of taking a session back. */
export interface RewindDone {
    to: number;
    files: boolean;
    resumes: boolean;
    commits_since: number | null;
}

/** What one turn changed in the worktree. */
export interface TurnChanges {
    files: FileChange[];
    /** Files left out at either end: what became of them is not known. */
    skipped: SkippedFile[];
    /** Whether the turn's end was recorded; without one, this is up to now. */
    ended: boolean;
}

/** One provider an API key can be stored for. The key itself never reaches the UI. */
export interface ApiKeyInfo {
    /** The environment variable agents read the key from. */
    name: string;
    provider: string;
    /** Whether a key is stored. */
    stored: boolean;
}

/** The colours the app is drawn in: the system's choice, or always one of the two. */
export type Theme = "system" | "dark" | "light";
/** A set of colours for the app's surfaces, text and links, each with a dark and a light form. */
export type Palette = "dusk" | "graphite" | "forest" | "plum" | "ember" | "swarm";
/**
 * The icons and words for sessions: plain ones, a swarm's, or a swarm's with its names for the
 * tree as well. Apart from the colours.
 */
export type Style = "plain" | "swarm" | "colony";

/** How large and how far apart things are drawn: dense, or made for easier reading. */
export type Layout = "classic" | "senior" | "custom";

/** Colours of one form of the app, by the stylesheet's names for them, each `#rrggbb`. */
export type LayoutColours = Record<string, string>;

/** The levels of the sidebar a custom layout can set apart, by the core's names for them. */
export type SidebarLevelName = "repository" | "task" | "session" | "sub_agent";

/** A sidebar level's text colour and the background of its rows in one form, each `#rrggbb`. */
export interface LevelColours {
    colour?: string;
    background?: string;
}

/** How one level of the sidebar is drawn: its text size in pixels, its weight and colours. */
export interface SidebarLevel {
    size?: number;
    weight?: number;
    dark?: LevelColours;
    light?: LevelColours;
}

/**
 * What a custom layout can colour on the status line, by the core's names: every badge's text,
 * what they are drawn on, each built-in piece, and a script's values in turn.
 */
export type StatusColourName =
    | "colour"
    | "background"
    | "branch"
    | "changes"
    | "model"
    | "context"
    | "cost"
    | "agent"
    | "worktree"
    | "duration"
    | "tokens"
    | "script_1"
    | "script_2"
    | "script_3"
    | "script_4"
    | "script_5";

/** How the status line's badges are drawn: tinted with their own colour, and colours by form. */
export interface StatusLineLayout {
    tinted?: boolean;
    dark?: Partial<Record<StatusColourName, string>>;
    light?: Partial<Record<StatusColourName, string>>;
}

/**
 * The user's own stylesheet, `style.css` in the data directory, as the core reads it. The window
 * applies only what the user saved in Settings or accepted when told the file changed.
 */
export interface Stylesheet {
    /** Whether the user turned it on (`user_stylesheet`). */
    on: boolean;
    /** Whether this run leaves it out all the same: ⌥ was held as Swarmed started. */
    left_out: boolean;
    /** What the window applies now; empty while off, left out or without a file. */
    applied: string;
    /** The text the user last saved or accepted; empty for none. */
    accepted: string;
    /** What the file holds; `null` without a file, or one too large to read. */
    file: string | null;
    /** Whether the file is there but too large to be read: nothing of it is applied. */
    too_large: boolean;
    /** When the file last changed, in seconds since 1970. */
    changed_at: number | null;
    /** Whether the file holds what the user has not accepted: a change on disk, waiting. */
    waiting: boolean;
}

/**
 * A layout of the user's own, as the core checked it: whatever it leaves out is drawn as in
 * the layout it starts from. Sizes are in pixels, the rest in percent of the classic layout's.
 */
export interface CustomLayout {
    base: "classic" | "senior";
    text?: { xs?: number; sm?: number; md?: number; lg?: number; xl?: number };
    line_height?: number;
    spacing?: number;
    icons?: number;
    row_height?: number;
    control_height?: number;
    font?: string;
    mono_font?: string;
    sidebar?: Partial<Record<SidebarLevelName, SidebarLevel>>;
    status_line?: StatusLineLayout;
    dark?: LayoutColours;
    light?: LayoutColours;
}

/**
 * The user's own configuration of the terminal, as the core checked it. Whatever it leaves out
 * is as Swarmed draws a terminal by itself.
 */
export interface TerminalConfig {
    font?: string;
    /** In pixels. */
    font_size?: number;
    /** In percent of the text's size. */
    line_height?: number;
    cursor?: "block" | "bar" | "underline";
    cursor_blink?: boolean;
    scrollback?: number;
    bold_is_bright?: boolean;
    option_is_meta?: boolean;
    copy_on_select?: boolean;
    /** Whether programs may put text on the clipboard. */
    clipboard?: boolean;
    gpu?: boolean;
    /** In tenths of a contrast ratio. */
    minimum_contrast?: number;
    dark?: Record<string, string>;
    light?: Record<string, string>;
}

/** One built-in piece of the status line. */
export type StatusItem =
    | "branch"
    | "changes"
    | "model"
    | "context"
    | "cost"
    | "agent"
    | "worktree"
    | "duration"
    | "tokens";

/**
 * How the agents' tool calls show in a conversation: each on its own line, the ones that follow
 * each other folded into one, or none. Requests, questions, plans and views always show.
 */
export type ToolCalls = "all" | "folded" | "hidden";

/**
 * Which levels of the account's usage the notice at the top of the window says: every one
 * (50%, 75%, 90% used, billed, stopped), from 90% used, or only requests stopped.
 */
export type LimitWarnings = "frequent" | "rare" | "none";

/**
 * Which formulas in what agents write are drawn as math: none; `$$…$$`, `\(…\)`, `\[…\]` and
 * fenced `math` blocks, while a single `$` stays a dollar sign; or those and `$…$` where it reads
 * as math.
 */
export type MathShown = "off" | "standard" | "with_single_dollars";

/**
 * How loudly a kind of notice reaches the user: a banner with the chosen sound; quietly, into
 * the notification centre with no sound and no lit screen; or not at all.
 */
export type NotifyLevel = "sound" | "quiet" | "off";

/**
 * What a notice is about, as the core tells them apart (`NoticeKind`), and the keys of
 * `Settings.notify`.
 */
export type NoticeKind =
    | "needs_you"
    | "finished"
    | "failed"
    | "worktree_moved"
    | "checks_failed"
    | "checks_passed"
    | "review"
    | "conflicts"
    | "merged_or_closed"
    | "removed"
    | "paused";

/** The user's own preferences. */
export interface Settings {
    /** The command that opens a folder in the user's code editor. */
    editor: string;
    /** The terminal application a task's worktree is opened in, by its name. */
    terminal_app: string;
    /** Whether a model names a new session once its first message is sent. */
    auto_title: boolean;
    /**
     * The model each agent names tasks and sessions on, by the agent's id; an agent without an
     * entry names on its default. Left out while there are none. Agents cannot change it.
     */
    naming_models?: Record<string, string>;
    /**
     * The model each agent answers a side question about a session on (`/btw`), by the agent's
     * id; an agent without an entry answers on the session's own model. Left out while there are
     * none. Agents cannot change it.
     */
    side_models?: Record<string, string>;
    /** The agent that writes pull request guides, by its id. Agents cannot change it. */
    guide_agent: string;
    /** The model it writes them on; empty for the agent's default. Agents cannot change it. */
    guide_model: string;
    theme: Theme;
    /** Which set of colours the app is drawn in, in dark and in light alike. */
    palette: Palette;
    /** Which icons and words the app uses, whatever its colours. */
    style: Style;
    /** How large and how far apart the app draws things, whatever its colours. */
    layout: Layout;
    /** The size of the app's text, in percent of what its layout starts from. */
    text_scale: number;
    /**
     * Whether the window applies the user's own stylesheet after its own: what they last saved
     * or accepted. Agents cannot change it.
     */
    user_stylesheet: boolean;
    /**
     * Whether an icon in the menu bar lists what waits for the user and what runs, session
     * titles included, for anyone who sees the screen, with the Dock's count beside it. Off
     * unless turned on. macOS only, and only the first Swarmed on a data directory shows it.
     */
    menu_bar_icon: boolean;
    /** How much a new session's agent may do without asking, unless chosen otherwise. */
    default_supervision: Supervision;
    /**
     * How many open sessions may work for one session before its agent starts no more, from 1
     * to 20 (`WORKER_LIMITS`). Six unless changed. Agents cannot change it.
     */
    max_workers: number;
    /**
     * Whether an architect decides in the user's place what the sessions that work for it ask,
     * and merges their pull requests. On unless turned off. Agents cannot change it.
     */
    architect_decides: boolean;
    /**
     * The model and effort the sessions of a role start on where nothing else was chosen, and
     * the mode a role that changes no files starts them in, by the role's name: whoever starts
     * them, the user or an agent. Left out while there are none. Agents cannot change it.
     */
    role_defaults?: Record<string, RoleDefault>;
    /** Whether agents may answer with small HTML views, and those are shown. */
    html_views: boolean;
    /** How the agents' tool calls show in a conversation. */
    tool_calls: ToolCalls;
    /**
     * Whether a conversation draws a line where each turn that showed something ends. A turn
     * that failed or was stopped keeps its line either way.
     */
    turn_end_lines: boolean;
    /** Which formulas in what agents write are drawn as math. */
    math: MathShown;
    /** Which levels of the account's usage the notice at the top of the window says. */
    limit_warnings: LimitWarnings;
    /** Whether a session a usage limit stopped goes on by itself when it resets, unasked. */
    continue_after_limit: boolean;
    /**
     * Whether a Claude Code session a usage limit stopped goes on at once in a new session on
     * another account not known to be at a limit, the first left as it is. Comes before
     * `continue_after_limit`. Off unless turned on. Agents cannot change it.
     */
    switch_account_after_limit: boolean;
    /**
     * Whether the news of a task's pull request (failed checks, a conflict with its base, review
     * comments from people with write access and GitHub Apps) goes to the task's agent unasked.
     * Off unless turned on. Agents cannot change it.
     */
    fix_pull_requests: boolean;
    /**
     * How many times an hour, from 1 to 20, that news goes to one task's agent before sending
     * pauses for the task until Resume. With `push_pull_request_fixes` on, how many times in a
     * row without a message of the user's too, however slow; that pause ends with such a message
     * as well. Three unless changed. Agents cannot change it.
     */
    fix_pull_requests_per_hour: number;
    /**
     * Whether an agent asked to fix what holds a task's pull request back, by the user or
     * unasked, is asked to commit the fix and push it to the pull request's branch too; off,
     * to push nothing. Only for an open pull request known not to be from a fork. It gives no
     * permission to push. Off unless turned on. Agents cannot change it.
     */
    push_pull_request_fixes: boolean;
    /**
     * Whether Claude Code sessions start with Claude Code's Artifact tools on, which read,
     * comment on and publish claude.ai artifacts by their link. A `CLAUDE_CODE_ARTIFACT` in the
     * environment Swarmed was started from wins over it.
     */
    claude_artifacts: boolean;
    /**
     * Whether the system notifies at all when something happens out of sight. Off, nothing
     * does, whatever `notify` says, as an older Swarmed reads it.
     */
    notifications: boolean;
    /**
     * How loudly each kind of notice notifies, by its key (`NoticeKind`), for the kinds the
     * user chose; a kind left out is `sound`. Left out while there are none. A key this version
     * does not know is kept as it is. Agents can only propose a change.
     */
    notify?: Record<string, NotifyLevel>;
    /**
     * The sound a notice with sound plays: `default` for the system's, `none` for no sound, or
     * the name of one of the system's sounds, such as `Glass`. One not on this Mac plays the
     * system's.
     */
    notify_sound: string;
    /** The built-in pieces of the status line under the message box, in order. */
    status_items: StatusItem[];
    /** A command whose first line of output replaces the built-in pieces. Empty for none. */
    status_command: string;
    /** The user's own rules, given to every agent whatever the model. Empty for none. */
    rules: string;
    /** How Swarmed gets its new versions. */
    updates: UpdateMode;
    /**
     * Whether Swarmed updates the agents' CLIs it can update, and reads again which models they
     * offer, by itself. On unless turned off. Agents cannot change it.
     */
    agent_updates: boolean;
    /**
     * What a new task's branch starts with, joined to the task's name by one `/`, where the
     * repository keeps the default pattern. Kept without slashes at its ends; empty for the
     * user's login.
     */
    branch_prefix: string;
    /**
     * Whether the Changes tab marks each line the whole task's diff adds with who wrote it. Off
     * unless turned on. Agents cannot change it.
     */
    line_authors: boolean;
    /** Whether a task whose pull request merged is put away by itself, some days after. */
    put_away_merged: boolean;
    /** How many days after the merge, from 0 to 365. */
    put_away_merged_days: number;
    /** Whether a task none of whose sessions recorded anything for some days is put away. */
    put_away_idle: boolean;
    /** How many days without anything in its sessions, from 1 to 365. */
    put_away_idle_days: number;
    /** Whether putting a task away also closes its sessions. */
    put_away_closes_sessions: boolean;
    /**
     * How many days after it was put away a task is removed by itself, as a forced Remove…
     * does, from 0 to 365; 0 never removes.
     */
    put_away_remove_days: number;
    /** The hour, 0 to 23, a snooze until the morning wakes at: tomorrow's, or next Monday's. */
    snooze_morning_hour: number;
    /** The hour, 0 to 23, a snooze until this evening wakes at. */
    snooze_evening_hour: number;
    /**
     * Whether the Mac is kept from going to sleep by itself for as long as Swarmed runs, on battery
     * too. Off by default. Agents cannot change it.
     */
    keep_awake: boolean;
    /**
     * Whether it is so while something works, and for an hour after. With both on, `keep_awake`
     * counts. Off by default. Agents cannot change it.
     */
    keep_awake_while_working: boolean;
    /** The program a task's browser runs; empty for the first of Chrome, Chromium, Edge, Brave found. */
    browser_program: string;
    /** Minutes a task's browser may sit unused before it is stopped, up to 1440; 0 for never. */
    browser_idle_minutes: number;
    /** Where a task's browser is shown: drawn in the pane, or as a Chrome window of its own. */
    browser_display: BrowserDisplay;
    /**
     * Whether an agent's top-level navigation to a site on no list is held in the task's
     * browser and asked about (`ask`), or goes through (`open`, the default).
     */
    browser_sites: BrowserSites;
    /**
     * Whether a site on the local network, other than the task's own addresses, is asked about
     * like any other (`ask`, the default) or allowed without asking (`allow`).
     */
    browser_local_network: BrowserLocalNetwork;
    /**
     * The kind of iOS Simulator a task's own is made as, by its device type's identifier, such
     * as `com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro`; empty for no iOS device. A task's
     * simulator stays what it was made as.
     */
    ios_device_type: string;
    /** The iOS runtime a task's simulator is made on, by its identifier; empty for the newest. */
    ios_runtime: string;
    /** The Android virtual device a task's own is copied from, by its name; empty for none. */
    android_avd: string;
    /**
     * The folder of the Android SDK whose emulator and `adb` run the tasks' devices; empty to
     * find it. Agents cannot change it: it names programs Swarmed runs.
     */
    android_sdk: string;
    /**
     * Whether a task's emulator starts from the snapshot it saved as it last stopped (quick
     * boot), or boots afresh each time; off unless turned on. On, a start takes seconds, but each
     * task's device keeps a snapshot of about 4 GB more, and a crash loses what was written since
     * it last stopped cleanly. Agents cannot change it.
     */
    android_quick_boot: boolean;
    /**
     * Where a task's Android emulator is shown: drawn in the Device pane beside the conversation,
     * with no window of its own (`pane`, the default), or in the emulator's own window. A change
     * applies at the emulator's next start, which boots afresh. Agents cannot change it.
     */
    android_display: AndroidDisplay;
    /**
     * How many devices may run at once, from 1 to 8 (`DEVICE_LIMITS`), two unless changed: a
     * booted one takes gigabytes of memory. Past it a start is refused. Agents cannot change it.
     */
    max_devices: number;
    /**
     * Minutes a task's device may sit unused before it is stopped, up to 1440; 0 for never.
     * Agents cannot change it.
     */
    device_idle_minutes: number;
    /**
     * Whether the message box offers voice input: its microphone button and the key held to
     * talk. On unless turned off. Agents cannot change it.
     */
    voice_input: boolean;
    /**
     * The language voice input recognises, as a BCP-47 id such as `en-US`; empty for the
     * system's. Agents cannot change it.
     */
    voice_language: string;
    /**
     * Whether a paired browser on the tailnet may use Swarmed: the app then serves it on
     * loopback and the Mac's Tailscale address, never the LAN. Off by default. Agents cannot
     * change it, not even by proposing it.
     */
    remote_access: boolean;
    /** The port remote access listens on. Agents cannot change it. */
    remote_port: number;
    /**
     * Whether a paired browser also gets terminals (the session's shell, Claude Code opened in a
     * terminal, an interactive helper's), Claude Code's screens, the task's browser and its
     * Android emulator, while remote access is on. Off by default. Agents cannot change it, not
     * even by proposing it.
     */
    remote_shell: boolean;
    /**
     * Whether the phone app may reach Swarmed, while remote access is on. Left out while it is
     * off, as it is by default. Agents cannot change it, not even by proposing it.
     */
    remote_phone?: boolean;
    /**
     * Whether a Mac on its power adapter is kept from going to sleep by itself while a phone is
     * paired, with remote access and the phone app on. Left out while it is off, as it is by
     * default. Agents cannot change it, not even by proposing it.
     */
    remote_keep_awake?: boolean;
    /**
     * Whether a paired phone is told by Google's push service that sessions wait, also while its
     * app is closed or locked, with remote access and the phone app on. Left out while it is off, as
     * it is by default. Agents cannot change it, not even by proposing it.
     */
    remote_push?: boolean;
    /**
     * Whether a phone is told so also while the user is at this Mac, where the notices wait
     * otherwise until they have left. Counts only with `remote_push`. Left out while it is off, as
     * it is by default. Agents cannot change it, not even by proposing it.
     */
    remote_push_always?: boolean;
    /**
     * The relays the phone app finds this Mac at in place of the default ones, as the user wrote
     * them in the file, the only place they are changed. Left out while there are none, and always
     * for a paired device.
     */
    remote_relays?: string[];
}

/**
 * How remote access stands: whether it is on, where it listens, and why it reaches no other
 * device when it does not.
 */
export interface RemoteStatus {
    /** Whether the setting is on. */
    on: boolean;
    port: number;
    /**
     * The port agents' views and MCP apps are served at, or would be: the next one, an origin
     * of their own. `null` when `port` is the last there is, 65535, which has no next.
     */
    views_port: number | null;
    /** What it listens on, each in full, such as `http://100.64.1.2:24287`. */
    addresses: string[];
    /** Whether the Mac's Tailscale address could be read: its command line, and it running. */
    tailscale: "found" | "not_running" | "no_command";
    /** Whether another Swarmed keeps house, which serves in this one's place. */
    elsewhere: boolean;
    /** What stops it serving, in words; `null` when nothing does. */
    problem: string | null;
}

/** A one-time code a device pairs with, for a few minutes. */
export interface PairingStart {
    code: string;
    /** The address that pairs with it, on the Tailscale address; `null` without one. */
    url: string | null;
    /** When it stops working, in seconds since 1970. */
    expires_at: number;
    /** The QR code of `url`, row by row: `1` for a dark module, `0` for a light one. */
    qr: string[];
}

/** A browser or a phone app paired with this Mac. */
export interface PairedDevice {
    id: number;
    /** The name the user gave it; for a phone app, what the phone calls itself. */
    name: string;
    kind: "browser" | "phone_app";
    /** In seconds since 1970. */
    paired_at: number;
    /** When it last reached the Mac, in seconds since 1970; `null` if it never has. */
    last_seen_at: number | null;
    /** Which way a phone app is connected now; left out while it is not, and for a browser. */
    connected?: "direct" | "relay";
    /** What a phone app said of itself as it last connected; left out before that, and for a browser. */
    app?: PhoneAppSaid;
    /**
     * Whether notices reach a phone app while it is closed or locked (`remote_push`). They are
     * `lost` once Google's push service does not take them for it any more, until its user opens the
     * app. With an `unusable_key` none can be signed, until the user deletes the file it is in. Left
     * out where there is nothing to say of them, and for a browser.
     */
    push?: PhonePush;
}

export type PhonePush = "on" | "lost" | "unusable_key";

/** What a phone app said of itself (`phone_app.rs`). */
export interface PhoneAppSaid {
    /** Its version, such as `0.4.41`; empty if it named none. */
    version: string;
    /** Left out while neither has to be updated. */
    mark?: PhoneAppMark;
}

/**
 * Which of a phone app and this Swarmed has to be updated: at once, as they cannot connect
 * (`too_old`), or before a later update of the other (`behind`).
 */
export type PhoneAppMark = "app_too_old" | "app_behind" | "host_too_old" | "host_behind";

/** How the phone app's way in stands (`phone_settings.rs`). */
export interface PhoneStatus {
    /** Whether anything may show the phone app: it is on, or one is paired. */
    shown: boolean;
    connection: PhoneConnection;
    /** How it stands, in full sentences, ready to show. */
    said: string;
    /** The relays phones look for this Mac at: none where the user's own cannot be used. */
    relays: PhoneRelay[];
    /** Whether the user named them, or they are the default ones. */
    relays_named: boolean;
    /** The file they are named in. */
    settings_file: string;
}

/** A relay phones look for this Mac at, and whether this Mac is at it now. */
export interface PhoneRelay {
    address: string;
    in_use: boolean;
}

/** How phones reach this Mac now: by which relay, or why none can. */
export type PhoneConnection =
    | "off"
    | "connecting"
    | { relay: { relay: string } }
    /** Since when, in seconds since 1970. */
    | { no_relay: { since: number; why: string } }
    | { relay_refuses: { since: number; relay: string } }
    | { host_key: string }
    | { could_not_open: string };

/** A pairing of the phone app just started. Whoever has its code can use it: it goes nowhere else. */
export interface PhonePairingStart {
    id: number;
    code: string;
    /** The QR code of `code`, as `PairingStart` holds one. */
    qr: string[];
}

/**
 * How a pairing of the phone app stands, sent to the window that started it alone, and only as it
 * changes. It never holds the code. `said` is that in words, `until` in seconds since 1970, and
 * `name` what the phone calls itself, which is a stranger's text.
 */
export type PhonePairingEvent = { id: number; said: string } & (
    | { stage: "connecting" | "no_way_in" | "over" }
    | { stage: "waits"; until: number }
    | { stage: "scanned"; name: string; until: number }
    | { stage: "asks"; name: string; number: string; until: number }
    | { stage: "paired"; name: string }
);

/**
 * What a run of voice input says, as the app hears it from its recogniser on the Mac
 * (`dictation.rs`), sent to the window that started the run alone. `ended` is always a run's
 * last; `text` is the whole of what was heard so far in the run, each one in place of the last.
 */
export type DictationEvent =
    | { kind: "listening" }
    | { kind: "text"; text: string }
    | { kind: "refused"; what: "microphone" | "speech_recognition" }
    | { kind: "no_local_model"; language: string }
    | { kind: "unavailable" }
    /** The recogniser refused because Dictation is off in System Settings › Keyboard. */
    | { kind: "dictation_off" }
    /** The run listened for a few seconds and the microphone gave only silence. */
    | { kind: "silent" }
    | { kind: "failed"; reason: string }
    | { kind: "ended" };

/**
 * Where a task's browser is shown. Either way it is the same Chrome on the task's profile, and
 * agents' browser tools act in it.
 */
export type BrowserDisplay = "pane" | "window";

/**
 * Where a task's Android emulator is shown: drawn in the Device pane, or in a window of its own.
 * Either way agents reach it through `adb`.
 */
export type AndroidDisplay = "pane" | "window";

/** Whether agents' navigations to a new site go through (`open`) or wait for the user (`ask`). */
export type BrowserSites = "open" | "ask";

/** Whether a site on the local network is asked about or allowed without asking. */
export type BrowserLocalNetwork = "ask" | "allow";

/**
 * A site on a list, by host (`*.example.com` for its subdomains too), allowed or refused. With
 * both ids `null` it holds everywhere; with `project_id` alone, in that repository's tasks;
 * with `task_id`, in that task alone.
 */
export interface BrowserSite {
    id: number;
    host: string;
    allowed: boolean;
    project_id: number | null;
    task_id: number | null;
}

/** How the user answers a site an agent's navigation waits on. */
export type SiteChoice = "once" | "task" | "repository" | "everywhere" | "refuse";

/**
 * What came of a site an agent's navigation waited on: allowed once, for the task, the
 * repository or everywhere; refused; not answered in time; gone, the navigation went before it
 * was answered (its tab closed, the browser stopped, a newer navigation took its place, Swarmed
 * quit, or Chrome no longer knows the request); nobody to ask, in a session the command line
 * runs; or the setting turned off.
 */
export type SiteAnswer =
    | "once"
    | "task"
    | "repository"
    | "everywhere"
    | "refused"
    | "not_answered"
    | "gone"
    | "nobody_to_ask"
    | "setting_off";

/**
 * How Swarmed gets its new versions: by itself, at launch and every few hours, installed as it
 * quits; or only when the About view looks.
 */
export type UpdateMode = "automatic" | "when_asked";

/** Where updating Swarmed stands. */
export type UpdateState =
    | { state: "unknown" }
    | { state: "checking" }
    | { state: "up_to_date" }
    /** Out, and not downloaded. `failed` is why it did not go in when Swarmed last quit. */
    | { state: "available"; version: string; failed?: string }
    /** Coming in: `received` bytes so far, of `total` if the server said. */
    | { state: "downloading"; version: string; received: number; total: number | null }
    /** Downloaded and its signature checked: it goes in when Swarmed quits. */
    | { state: "ready"; version: string }
    | { state: "failed"; reason: string };

export interface Project {
    id: number;
    name: string;
    repo_path: string;
    /**
     * Whether this is where the chats are kept: sessions with no repository, each chat a task
     * in a folder of its own. Its name is `CHATS`, which no repository can have.
     */
    chats: boolean;
    /**
     * Whether this is a group: two or more repositories already added, named together. It has no
     * repository of its own; each of its tasks is a folder holding a member task's worktree per
     * repository, each on the same branch.
     */
    group: boolean;
    /** A group's repositories, by name, in its order; empty for anything else. */
    members: string[];
    tasks: Task[];
    /** Whether the user keeps a note on the repository. */
    has_note: boolean;
    /** The tasks handed to cloud agents from the repository, newest first, as last heard of. */
    cloud: CloudTask[];
    /** Whether the user pinned it above the repositories that are not. */
    pinned: boolean;
    /**
     * Whether the user muted its notices: none of them shows. Its sessions still count on the
     * Dock and in the inbox.
     */
    muted: boolean;
}

/**
 * A session another can point its agent at with `@`: an open one the other's agent can read,
 * under the same rules as its `read_session` tool.
 */
export interface Reachable {
    id: number;
    /** Empty while it has none. */
    title: string;
    /** The task it works in; for a chat, the chat's name. */
    task: string;
    /** The repository of its task; for a chat, the home of the chats. */
    project: string;
    chat: boolean;
    /** Whether it works in the same task as the session that would point at it. */
    same_task: boolean;
    status: SessionStatus;
}

/** Whether a numbered thing on GitHub is a pull request or an issue: they share one count. */
export type GitHubKind = "pull" | "issue";

/** Where a pull request or an issue stands; only a pull request is a draft or merged. */
export type GitHubState = "open" | "draft" | "merged" | "closed";

/** A pull request or an issue of a repository, as the `#` menu offers it and a message names it. */
export interface GitHubItem {
    kind: GitHubKind;
    number: number;
    title: string;
    state: GitHubState;
    /** Where it is on GitHub, which also says the repository. */
    url: string;
    /** A pull request's branch and the one it goes into; `null` for an issue. */
    head: string | null;
    base: string | null;
    /** When it last changed, as GitHub writes it. */
    updated_at: string;
}

/** What the `#` menu offers, or why it offers nothing. */
export interface GitHubItems {
    /** The latest changed first. */
    items: GitHubItem[];
    /** Why there are none: no `gh`, not on GitHub, no sign-in, no such number, in `gh`'s words. */
    unavailable: string | null;
}

/** A set of instructions for one kind of task, kept by an agent or by Swarmed itself. */
export interface Skill {
    name: string;
    /** When to use it, in its own words. */
    description: string;
    /** Whose it is: `swarmed`, an agent's id, or `agents` for the folder several agents share. */
    origin: string;
    /** The folder it lives in. */
    folder: string;
    /** Whether sessions whose agent lacks it are offered it. */
    shared: boolean;
}

/** Whose cloud a task can be handed to. */
export type CloudProvider = "codex" | "claude";

/** A task handed to an agent that runs in its provider's cloud. */
export interface CloudTask {
    id: number;
    project_id: number;
    /** Whose cloud it runs in. */
    provider: CloudProvider;
    /** The provider's id for it. */
    remote_id: string;
    /** Where it is looked at in a browser. */
    url: string;
    prompt: string;
    /** The branch it started from. */
    branch: string;
    /**
     * What the provider last said of it, such as `pending`, `ready` or `error`; `sent` for one
     * whose provider cannot be asked.
     */
    status: string;
    /** The session that delegated it, if an agent did. */
    session_id: number | null;
}

/** What is being removed: a repository, or one of its tasks. */
export type RemoveTarget = NoteTarget;
/** A message written while the agent was busy, waiting to be sent. */
export interface QueuedMessage {
    id: number;
    text: string;
    /** Whether Swarmed put it there by itself, when the usage limit that stopped the session reset. */
    at_reset?: boolean;
    /**
     * Whether Swarmed sent it when the user chose Go on after the agent stopped with an error,
     * and it waits again because the agent never took it in.
     */
    after_error?: boolean;
    /** The schedule that put it there, if one did. */
    scheduled?: Scheduled;
    /** What a watch saw that put it there, if one did; `text` is the prompt as written. */
    watched?: Watched;
    /** The pull request news Swarmed put there by itself; `text` is Swarmed's own line. */
    pull_fix?: PullFix;
}

/** What a new task and its first session are called, as a model named them. */
export interface TaskNaming {
    /** The task's name: free in its project, and fit for a branch and a folder. */
    name: string;
    /** The first session's title. */
    title: string;
}

/** An MCP server as the settings show it. Secrets are named, never shown. */
export interface McpServerView {
    name: string;
    /**
     * Whose it is: `swarmed` for one set up here, and the agent's id (`claude`, `codex`) for one
     * of an agent's own.
     */
    origin: string;
    /** `stdio` for a command, `http` for an address, empty if Swarmed cannot tell. */
    kind: string;
    /** The command with its arguments, or the address. */
    target: string;
    secrets: string[];
    enabled: boolean;
    /**
     * What the agent last said of it, such as `connected`, if it is one that says
     * (`Capabilities.reports_servers`), and of one set up here Claude Code; `null` if nothing was
     * said.
     */
    status: string | null;
}

/** A server as it is saved. A secret whose value is `null` keeps the one stored. */
export interface McpServerInput {
    name: string;
    command: string;
    url: string;
    secrets: [name: string, value: string | null][];
    enabled: boolean;
}

/**
 * Where a built-in MCP server stands: not installed, older than Swarmed needs, off, turned on
 * but not given to sessions while another setup of it is still about, and on.
 */
export type BuiltinMcpState = "missing" | "outdated" | "off" | "waiting" | "on";

/** A server Swarmed installs and runs itself, such as repolore, as the settings show it. */
export interface BuiltinMcpView {
    name: string;
    state: BuiltinMcpState;
    /** The version installed; `null` if none is. */
    version: string | null;
    /** The oldest version Swarmed works with. */
    minimum: string;
    /** What Install and Update run, shown before they do. */
    install_command: string;
    /** The built-in's own folder, in Swarmed's data directory. */
    home: string;
    /** Whether that folder holds a setup already, so turning on needs no copy or fresh start. */
    home_ready: boolean;
    /** The user's own setup from before, offered for a copy while off and for the Trash once on. */
    existing: ExistingSetup | null;
    /** Where it is registered outside Swarmed: each holds it back while turned on. */
    registrations: BuiltinRegistration[];
    /** The old shared server, while it is in use. */
    old_server: OldServer | null;
    /** Swarmed's sessions whose agents still use the old server. */
    sessions: HeldSession[];
    /** Whether Claude Code's settings hold a `repolore session-start` hook: pointed out, never edited. */
    hook: boolean;
    /** What the last doctor found. */
    checks: DoctorCheck[];
    /** Which doctor that was: the quick one without the network, or the full one; `null` if none ran. */
    checked: "offline" | "full" | null;
    /** What Claude Code last said of the server, such as `connected`; `null` if it has not. */
    status: string | null;
    /** Whether the server's own page runs. */
    page_open: boolean;
    /** Why the last reading or step failed. */
    problem: string | null;
}

/** The user's setup from before the built-in: its folders, and whether it has an index. */
export interface ExistingSetup {
    folders: string[];
    indexed: boolean;
}

/** One place outside Swarmed where a built-in is registered, and how it is taken out. */
export interface BuiltinRegistration {
    /** What names it to `builtinMcpRemoveRegistration`. */
    key: string;
    /** The agent or app it is registered in, such as Claude Code. */
    client: string;
    scope: string;
    /** The command that removes it: shown before Swarmed runs it, or for the user to run. */
    command: string | null;
    /** Whether Swarmed runs that command; if not, it is a step for the user. */
    runs_here: boolean;
    /** What the user does to take it out, where Swarmed does not: with a command, what comes before it. */
    step: string | null;
}

/**
 * The old shared server, while it is in use: it runs or starts, or sessions are still connected
 * to it, each of which would start it again.
 */
export interface OldServer {
    /** Whether it runs or is starting: repolore says it runs before it says where. */
    running: boolean;
    /** Its process; `null` while it is stopped, or starting and not saying yet. */
    pid: number | null;
    /** How many sessions are connected to it. */
    relays: number;
}

/** A session of Swarmed's whose agent still uses the old server. */
export interface HeldSession {
    id: number;
    title: string;
    /** Whether its agent waits for a message, so restarting it loses nothing. */
    idle: boolean;
}

/** One of the doctor's checks, with what fixes it. */
export interface DoctorCheck {
    name: string;
    ok: boolean;
    warning: boolean;
    detail: string;
    fix: string | null;
}

/** What a group of processes takes right now. */
export interface ProcessUsage {
    processes: number;
    memory_bytes: number;
    /** In percent of one core. */
    cpu_percent: number;
}

/** What Swarmed takes up on disk, and what it is using right now. */
export interface Usage {
    /** The database with all sessions' events. */
    database_bytes: number;
    events: number;
    notes_bytes: number;
    /** The images kept for sessions: pasted into messages, and returned by tools. */
    images_bytes: number;
    /** The checkpoints of every task's turns. */
    checkpoints_bytes: number;
    /** The tasks' browsers: their profiles, what their pages downloaded, and their caches, also where Chrome keeps those apart. */
    browsers_bytes: number;
    /** The tasks' devices: their folders, and each task's simulator where the iOS Simulator keeps it. */
    devices_bytes: number;
    /** The built-in repolore's folder: its configuration and its index. */
    repolore_bytes: number;
    /**
     * Every task's worktree that is not removed, largest first; `bytes` is `null` if it was not
     * measured, and `put_away` says whether its task is put away, which the clean-up removes.
     */
    worktrees: {
        project: string;
        task: string;
        path: string;
        bytes: number | null;
        put_away: boolean;
    }[];
    /** Removed tasks' worktrees that are not deleted yet, or could not be. */
    removed_bytes: number;
    /** Swarmed's own process with everything it started. */
    running: ProcessUsage;
    /** The share of that taken by each session whose agent is running. */
    sessions: ({ session_id: number; title: string } & ProcessUsage)[];
}

/**
 * A kind of thing a clean-up deletes: tasks put away, removed with their branch; removed
 * tasks' worktrees not deleted yet, branches of removed tasks, stale worktrees, snapshots, the
 * checkpoints, browsers and devices of tasks that are gone, and the pasted images of schedules
 * that are.
 */
export type CleanupKind =
    | "put_away"
    | "removed"
    | "branches"
    | "stale"
    | "snapshots"
    | "checkpoints"
    | "browsers"
    | "devices"
    | "schedule_images";

/** One thing a clean-up can delete, as the core lists it. */
export interface CleanupItem {
    /** What names it to `cleanupClean`: unique within its kind. */
    key: string;
    project: string;
    /** What it is: a folder's path, a branch, or an environment. */
    name: string;
    /** The task it was, or for a snapshot the task it was taken from, where known. */
    task: string | null;
    /** Why it is there, or what deleting it would lose, in words. */
    reason: string;
    /** What it takes up on disk; `null` when it is not on disk or could not be measured. */
    bytes: number | null;
    /** Since when it is there, in seconds since 1970, where known. */
    since: number | null;
    /** Whether deleting it would lose work found nowhere else: then it goes only when ticked. */
    at_risk: boolean;
    /** Whether it is on disk but could not be measured in time: its `bytes` are not known. */
    unmeasured: boolean;
}

/** What can be cleaned up, kind by kind. */
export type Cleanup = Record<CleanupKind, CleanupItem[]>;

/** What a clean-up did: the keys it deleted, and what it did not, with why. */
export interface Cleaned {
    deleted: string[];
    kept: { key: string; name: string; reason: string }[];
    /** What did not go as set up on the way: for a task put away, what its removal kept. */
    notes: string[];
}

/**
 * How a clean-up goes, or how the last one ended, as the core keeps it: one runs at a time. It
 * goes on after the dialog that asked for it is closed.
 */
export interface CleanupRun {
    kind: CleanupKind;
    /** When it began, in milliseconds since 1970: it tells one run from the next. */
    began: number;
    /** How many things it deletes one after another; nought until it has listed them again. */
    total: number;
    /** How many of those it is done with, deleted or kept. */
    finished: number;
    /** The key of what it deletes now. */
    current: string | null;
    /** What it did so far; once it has ended, everything it did. */
    cleaned: Cleaned;
    ended: boolean;
    /** Why it ended before it was done, or did not begin, if it did. */
    failed: string | null;
}

/** An agent that can be set up from the settings, and how far along it is. */
export interface AgentSetup {
    id: string;
    name: string;
    /** One sentence on what it is for. */
    about: string;
    /** Where its program was found; `null` if it is not installed. */
    installed: string | null;
    /** Whether sessions can run on it. */
    configured: boolean;
    /** The models offered for it. */
    models: string[];
    /**
     * What a session on it that picks no model runs on, where Swarmed decides that: the first of
     * `models`, which the user chooses. `null` where the agent's own default is used.
     */
    default_model: string | null;
    /** The command that installs it, shown before it is run. */
    install_command: string;
    /** How the user signs in to it, which Swarmed never does for them. */
    sign_in: string;
    /** Whether it is Claude Code: nothing to set up beyond installing, and no models to choose. */
    built_in: boolean;
    /**
     * Where its models come from: listed by the agent itself for each account (`built_in`), picked
     * from OpenRouter's list, or told by the agent, one list for all.
     */
    model_source: "built_in" | "openrouter" | "agent";
    /** How Swarmed keeps it up to date by itself, and how that last went. */
    upkeep: AgentUpkeep;
}

/** How Swarmed keeps an agent's program and its models up to date, while `agent_updates` is on. */
export interface AgentUpkeep {
    /**
     * What updates its program: its own command, or Homebrew, which waits until no session runs
     * on it. `null` where nothing does.
     */
    method: "itself" | "homebrew" | null;
    /** Why its program is left alone; `null` where it is not. Its models are read all the same. */
    held: UpkeepHeld | null;
    /** How the last look for a newer version of its program went; `null` before the first. */
    update: UpkeepLook | null;
    /** How the last reading of its models by itself went; `null` before the first. */
    models: UpkeepLook | null;
}

/** Why Swarmed leaves an agent's program as it is. */
export interface UpkeepHeld {
    /**
     * The user turned its own updates off, it runs on a command of the user's own in
     * `agents.toml`, or it was installed in a way Swarmed does not know how to update.
     */
    why: "own_setting" | "custom_command" | "unknown_install";
    /**
     * With `own_setting`, where that is said: a file's path, with `~` for the home folder, or the
     * name of a variable.
     */
    place: string | null;
}

/** One look at an agent's program or its models, begun by Swarmed itself. */
export interface UpkeepLook {
    /** When it began or ended, in seconds since 1970. */
    at: number;
    outcome: UpkeepOutcome;
}

/** How such a look went. A program printed `reason`: it is plain text, whatever it holds. */
export type UpkeepOutcome =
    | { kind: "running" }
    | { kind: "current"; version: string }
    | { kind: "updated"; from: string; to: string }
    /** `version` is out, and goes in once no session runs on the agent. */
    | { kind: "waiting"; version: string }
    /** Pinned at `version` in Homebrew by the user. */
    | { kind: "pinned"; version: string }
    /** Its models were read. */
    | { kind: "read" }
    | { kind: "failed"; reason: string; retry_at: number }
    /** One a newer Swarmed wrote down. */
    | { kind: "other" };

/** What a note is kept on: a repository, or one of its tasks. */
export interface NoteTarget {
    project: string;
    task: string | null;
}

export interface McpServerInfo {
    name: string;
    status: string;
}

/** One of the plan's usage limits, as Claude Code reports it. */
export interface UsageLimit {
    /** `session` for the 5-hour window, `weekly_all`, or `weekly_scoped` for one model's. */
    kind: string;
    /** The model a limit of one model's is for. */
    model: string | null;
    /** How much of it is used, in percent. */
    percent: number;
    /** When it resets, as Claude Code gives it: ISO 8601. */
    resets_at: string | null;
    /** `normal`, or Claude Code's word for nearer. */
    severity: string;
}

/** One of the plan's usage windows, as the newest report any Claude Code session heard gave it. */
export interface UsageWindow {
    /**
     * What tells it apart, as Claude Code's report after a turn names it: `five_hour`,
     * `seven_day`, or `seven_day_` and a model. A report's `seven_day_overage_included` is one
     * model's own weekly limit without its name, which the core folds into that model's window
     * once an answer has named the model.
     */
    kind: string;
    /** What it is called here, such as `5-hour` or `weekly Fable`. */
    name: string;
    /** How much of it is used, from 0 to 1. */
    used: number;
    /** When it resets, in seconds since 1970, if said. */
    resets_at: number | null;
    /** `allowed`, or Claude Code's word for how near it is or what stops the next request. */
    status: string;
    /** When Swarmed heard it, in seconds since 1970. */
    heard_at: number;
    /** Whether it came from an answer to asking, and not from a report after a turn. */
    asked: boolean;
}

/** What extra usage stood at when Claude Code was last asked, in minor units of `currency`. */
export interface ExtraUsageHeard {
    enabled: boolean;
    used: number;
    limit: number | null;
    currency: string;
    decimals: number;
    limit_reached: boolean;
    /** When Swarmed heard it, in seconds since 1970. */
    heard_at: number;
}

/** One account's usage, shared by the sessions on it and kept apart from other accounts. */
export interface AccountUsage {
    /** Every window heard of, each with its newest figure, by kind. */
    windows: UsageWindow[];
    extra: ExtraUsageHeard | null;
    /**
     * What the newest report after a turn that said anything of extra usage said of it. A
     * report of a window still within, while extra usage pays for another window's limit until
     * it resets, says nothing of it.
     */
    billed: { on: boolean; resets_at: number | null; heard_at: number } | null;
    /**
     * Whether extra usage can pay past a limit reached, as the newest word on it said: a report
     * after a turn or the extra usage asked for, which never overrules a report's refusal
     * (`asked` says it came from one). Not whether it does: a limit within needs nothing paid.
     */
    pays: { can: boolean; heard_at: number; asked: boolean } | null;
}

/** The figures last heard for one account of one agent's. */
export interface UsageOfAccount {
    /** The agent whose account it is, by its id. */
    agent: string;
    /** The account, by its name; `null` for the main one, the agent's own sign-in. */
    account: string | null;
    usage: AccountUsage;
}

/**
 * When a question for the account's usage goes to Claude Code. Claude Code answers from its own
 * copy of the figures for a minute after it fetched them, so while that copy is younger, the
 * question waits until Claude Code would fetch them again.
 */
export interface UsageAsk {
    /** When it goes, in milliseconds since 1970, if it waits; `null` when it went at once. */
    waits_until: number | null;
    /** When the copy it waits out was fetched, in milliseconds since 1970. */
    copy_fetched_at: number | null;
}

/** One part of what fills an agent's context window. */
export interface ContextCategory {
    name: string;
    tokens: number;
    /** `used`, `free`, `buffer` or `deferred`, in the agent's words. */
    kind: string;
}

/**
 * What Swarmed does with a command when it is sent: send it on, show a screen, ask about a
 * setting, do it itself with nothing to ask (`own`, such as Remote Control), open a choice of
 * its own in the window (`choice`, such as `/rewind`), or refuse it.
 */
export type CommandKind = "prompt" | "screen" | "setting" | "own" | "choice" | "terminal";

/**
 * How Remote Control of a session stands: asked for, reachable from claude.ai, reconnecting,
 * waiting for its agent to run again, turned off, or failed until it is turned on again.
 */
export type RemoteState = "starting" | "on" | "reconnecting" | "paused" | "off" | "failed";

/** A command or skill a message can call by starting with `/`. */
export interface SlashCommand {
    /** The name, without its slash. */
    name: string;
    kind: CommandKind;
    /** For one Swarmed does not send on, what to do instead; empty for any other. */
    note: string;
}

/** One line of an agent's screen: a name, what it stands at, and what there is to add. */
export interface ScreenRow {
    label: string;
    value: string;
    /** How much is used, in percent, where the row is a measure. */
    share?: number | null;
    /** When what the row measures starts over, as the agent gave it (RFC 3339). */
    resets_at?: string | null;
    note?: string;
}

/** A part of a screen: a few rows under a heading, which may be empty. */
export interface ScreenSection {
    title: string;
    rows: ScreenRow[];
}

/** A question a command puts to the user, in the shape of the questions an agent asks. */
export interface AskedQuestion {
    question: string;
    header: string;
    options: { label: string; description: string }[];
    multiSelect: boolean;
}

/** What an MCP server declared its app may reach, as it declared it. */
export interface AppCsp {
    connect: string[];
    resources: string[];
    frames: string[];
    base_uris: string[];
}

/**
 * Which rule a page shows agents' views and MCP apps by, as the core says: by themselves, since they
 * are kept off the network there; each after a press of the user's, since they cannot be; or not at
 * all, with nowhere to load one from.
 */
export type ViewRule = "held" | "after_press" | "not_shown";

/**
 * What a page found out about itself, by which the core says its rule: whether it has anywhere to
 * load a view from, and then what the check said there, `null` for nothing in time.
 */
export type PageFound = "nowhere" | "somewhere" | { checked: unknown };

/**
 * What a page in the app's own window found on a look at itself instead: whether the two features of
 * WebKit's are off there that the app turns off for its views.
 */
export interface WindowFound {
    peerConnectionsOff: boolean;
    preconnectOff: boolean;
}

/** What a page that asks for its rule is told: that, or the check to load first. */
export type ViewAnswer = { rule: ViewRule } | { check: string };

/** An app made ready for a frame: its address's id, and what its policy lets it reach. */
export interface AppShown {
    id: string;
    policy: string;
    /** Every origin it may reach, which the user is shown before it loads. */
    reaches: string[];
    /** What its server declared and the policy left out, each with why. */
    refused: string[];
}

export type AgentEvent =
    /**
     * What the user wrote; `remote` when typed on claude.ai or in the Claude app, `at_reset`
     * when Swarmed sent it by itself as the usage limit that stopped the session reset,
     * `after_error` when Swarmed sent it because the user chose Go on after the agent stopped
     * with an error, `from_session` the session whose agent left it (`send_message`), and
     * `scheduled` the schedule that sent it, and `pull_fix` what of a pull request's news
     * Swarmed sent by itself; all absent for the user's own. `outside` when the user typed it
     * outside Swarmed, before the conversation was taken in. Only the user's own, and the one
     * sent when they chose Go on, wake a snoozed session.
     */
    | {
          type: "user_message";
          text: string;
          remote?: boolean;
          outside?: boolean;
          at_reset?: boolean;
          after_error?: boolean;
          from_session?: number;
          scheduled?: Scheduled;
          /** What a watch saw that sent it; `text` is then the prompt as written, unfilled. */
          watched?: Watched;
          /** What news it held; `text` is then Swarmed's own line, never GitHub's text. */
          pull_fix?: PullFix;
      }
    | {
          type: "init";
          agent_session_id: string;
          model: string;
          permission_mode: string;
          api_key_source: string;
          mcp_servers: McpServerInfo[];
          skills: number;
          /** The commands and skills a message can call with `/`, without the slash. */
          slash_commands: string[];
          /** What the agent says it can do beyond the basics; absent from older records. */
          capabilities?: string[];
          /** The agent's own version, where it says (Claude Code's); absent from older records. */
          agent_version?: string;
      }
    | { type: "text"; text: string }
    /** A piece of a reply still being written; the whole reply follows as `text`. */
    | { type: "text_delta"; text: string }
    /** What the model thought before what follows, where the agent passes it on. */
    | { type: "thinking"; text: string }
    /**
     * The tokens the turn under way has used so far, and which way they go now; published as
     * they change and never stored. A sub-agent's are its own, inside `sub`.
     */
    | { type: "turn_tokens"; tokens: Tokens; phase: TokenPhase }
    | { type: "tool_use"; id: string; name: string; input: unknown }
    | {
          type: "tool_result";
          tool_use_id: string;
          /** The result as text; `[image]` where it held an image, or why one was not kept. */
          content: string;
          is_error: boolean;
          /**
           * The images it returned that were kept, in order, as files of the session's own:
           * read with `sessionImage`. Absent where it returned none, and from older results.
           */
          images?: string[];
      }
    | {
          type: "permission_request";
          request_id: string;
          tool_name: string;
          /** The arguments and any other action details to show before a decision. */
          input: unknown;
          description: string | null;
      }
    /**
     * How full the agent's context window is, reported after a turn and after a compaction,
     * and by Claude Code as a run's first turn starts. `max` is the window measured against:
     * the lower one auto-compaction uses where one applies, so the share is how near
     * compaction is. `compact_at` is the count Claude Code
     * compacts at, while it compacts by itself; `auto_compact` whether it does, where it says.
     */
    | {
          type: "context_usage";
          used: number;
          max: number;
          categories: ContextCategory[];
          compact_at?: number;
          auto_compact?: boolean;
      }
    /**
     * How full the context window is as a request of the agent's own goes out, while its turn
     * runs: Claude Code's, counted from what each request was sent. Published, never stored:
     * the window's size and breakdown are the last `context_usage`'s, which the next stands for.
     */
    | { type: "context_now"; used: number }
    /**
     * The conversation was compacted: summed up to make room. `auto` when the agent did it by
     * itself as its context filled up, else it was asked to (`/compact`); `before` the tokens
     * it held before and `after` those it holds now, where the agent says.
     */
    | { type: "compacted"; auto: boolean; before?: number; after?: number }
    /** The agent began compacting (`running`), or is done with it; published, never stored. */
    | { type: "compacting"; running: boolean }
    /** The session got a new title, from the user or from the model that names sessions. */
    | { type: "renamed"; title: string }
    /**
     * The agent asked for a change to Swarmed's configuration that the user has to agree to.
     * `secret` names the variable whose value the user is asked to type, for a repository's
     * secret only: no event ever holds the value.
     */
    | {
          type: "config_proposed";
          request_id: string;
          title: string;
          detail: string;
          secret?: string;
      }
    /** The user answered a proposed change. */
    | { type: "config_answered"; request_id: string; accepted: boolean }
    /**
     * A navigation of the agent's in the task's browser waits on a site on no list, in tab
     * `tab`, until the user answers. `url` is its scheme, host and path alone; `local` when the
     * host is on the local network.
     */
    | {
          type: "site_asked";
          request_id: string;
          host: string;
          url: string;
          tab: string;
          local: boolean;
      }
    /** What came of a site asked about, by the user or without them. */
    | { type: "site_answered"; request_id: string; answer: SiteAnswer }
    /**
     * Swarmed's configuration was changed, from a session or, with session id 0 and the kind
     * `file`, in one of its files on disk: what was read of it is out of date. With session id 0
     * and the kind `schedule`, the schedules changed or one ran, here or in another Swarmed; with
     * `watch`, the watches changed or one looked; with `models`, an account's list of Claude
     * Code's models was read again and changed; with `browser_sites`, the lists of sites allowed
     * and refused in the tasks' browsers changed.
     */
    | { type: "config_changed"; kind: string }
    /** The session got a mark, or lost the one it had when `colour` is `null`. */
    | { type: "marked"; colour: MarkColour | null; label: string }
    /** The session was closed, by the user or by the session that started it. */
    | { type: "closed" }
    /** The session was deleted for good, with everything said in it. */
    | { type: "deleted" }
    /**
     * The session's agent started session `session_id` and asked to show it beside its own
     * (`beside` on `spawn_session` and `start_task`). Published on the caller's id, only shown
     * and never stored: it is no part of the conversation.
     */
    | { type: "beside"; session_id: number }
    /**
     * Repositories, tasks, sessions or cloud tasks were put in another order. It belongs to no
     * session: it comes with session id 0, and the tree is read again.
     */
    | { type: "reordered"; kind: string }
    /**
     * Another Swarmed process on the same data, such as the command line, changed repositories,
     * tasks or sessions, or started or stopped a stack. It belongs to no session: it comes with
     * session id 0, and the tree is read again.
     */
    | { type: "tree_changed" }
    /**
     * A schedule could not send, such as into a session that was closed, and was paused: `why`
     * says so. It belongs to no session: it comes with session id 0, and is never stored.
     */
    | { type: "schedule_paused"; schedule: number; why: string; kind: PausedKind }
    /**
     * A watch paused by itself: at its limit for the hour, or what it sends into is closed or
     * gone. Like `schedule_paused`, it comes with session id 0, and is never stored.
     */
    | { type: "watch_paused"; watch: number; why: string; kind: PausedKind }
    /**
     * What a Claude Code session heard changed the usage of the account it runs on. It belongs
     * to no session: it comes with session id 0, and every session on that account shows it.
     * `account` is `null` (or absent, from before there were accounts) for the main one.
     */
    | { type: "account_usage"; usage: AccountUsage; account?: string | null }
    /** A reader's normalized snapshot, also published with session id 0 for its agent. */
    | { type: "agent_usage"; agent: string; usage: AccountUsage }
    /** A failed refresh leaves the last figures and the session's status unchanged. */
    | { type: "usage_read_failed"; error: string }
    /**
     * How a task's setup goes: where it is, what it printed, how it ended. It belongs to no
     * session: it comes with session id 0, and is never stored.
     */
    | { type: "setup"; progress: SetupProgress }
    /**
     * How a task's `commit` or `push` hook goes: whether it waits or runs, what it printed since
     * the last report, and how it ended. It belongs to no session, also when a session's agent
     * commits or pushes: it comes with session id 0, and is never stored.
     */
    | { type: "publish_hook"; progress: HookRun }
    /**
     * How a clean-up goes: as it begins, before and after each thing it deletes, and as it
     * ends. It belongs to no session: it comes with session id 0, and is never stored.
     */
    | { type: "cleanup"; run: CleanupRun }
    /**
     * A task put away for `days` days was removed by itself, as a forced Remove… does; `notes`
     * are what the removal passed over. It belongs to no session: it comes with session id 0,
     * and is never stored. The tree is read again on the `tree_changed` that follows it.
     */
    | { type: "task_removed"; project: string; task: string; days: number; notes: string[] }
    /** What stands before this is a copy of what was said in the session forked from. */
    | { type: "forked"; from: number }
    /**
     * What stands before this is what was said in a conversation started outside Swarmed, which
     * the session took in: `agent` held it, by its id, and `conversation` is the agent's own id
     * for it. `cost_before` is what the agent reported it cost before, which the session's
     * costs start from without counting it; absent when it reported none. `from` is the folder
     * it ran in where it was taken in as a copy, the conversation there left as it was, and absent
     * where it was moved; `left_changes` where that folder's uncommitted changes were left out.
     */
    | {
          type: "taken_in";
          agent: string;
          conversation: string;
          cost_before?: number | null;
          from?: string | null;
          left_changes?: boolean;
      }
    /**
     * A conversation taken in as a copy could not be forked on the session's first start: Claude
     * Code keeps no transcript of `conversation` any more. The agent started a new one, told what
     * was said, and no later start forks. Stored, never shown.
     */
    | { type: "copy_started_anew"; conversation: string }
    /**
     * Where Claude Code's own record of the conversation stood as a turn ended, at which a
     * rewind resumes it. Stored, never shown.
     */
    | { type: "resume_point"; uuid: string }
    /**
     * The session was taken back to before its message number `to` (counting from 0 every
     * message sent into it): that message and what followed, up to here, no longer count.
     * `files` says whether the worktree's files went back too; `resume_at` is where Claude Code
     * resumes, or `null` when the agent starts a new conversation told what was said;
     * `commits_since` how many commits made since stay on the branch, if that is known.
     */
    | {
          type: "rewound";
          to: number;
          files?: boolean;
          resume_at?: string | null;
          commits_since?: number | null;
      }
    /** The files a rewind took back were put back as they were before it. */
    | { type: "files_put_back"; to: number }
    /**
     * HTML the agent showed through Swarmed's own tool, handed over by the tool itself. One shown
     * with an `id` is updated by the next with that `id`: its `html` replaces the view in place,
     * or, `html` empty, its `data` is handed to the view's script (`swarmed.onData`). `title` is
     * the view's heading. Events from before have none of the three.
     */
    | { type: "view"; html: string; id?: string | null; title?: string | null; data?: unknown }
    /**
     * The app an MCP server attached to the tool of a call (MCP Apps), read once the call had
     * its result: kept in the session's own folder, `document`, or not kept, `note` saying why.
     */
    | {
          type: "app";
          tool_use_id: string;
          server: string;
          tool: string;
          uri: string;
          document: string | null;
          note: string | null;
          csp: AppCsp;
          /** The devices and the like it asked for, which are never granted. */
          permissions: string[];
          prefers_border: boolean | null;
          /** The tools of its own server it may call. */
          callable: string[];
          /** The call's result as an app is handed it (MCP's `CallToolResult`), if kept. */
          result: unknown;
      }
    /**
     * The agent read, published or opened a claude.ai artifact in a call that succeeded, after
     * that call's result: where it opens, a `https://claude.ai/artifact/…` link, and its title
     * where the agent said it. The header offers the session's artifacts (`artifacts.ts`).
     */
    | { type: "artifact"; url: string; title: string | null }
    /** What the agent says it actually runs with, defaults resolved. */
    | { type: "applied"; model: string; effort: string | null }
    /**
     * The session goes on by itself when the usage limit that stopped it resets, at `at` in
     * seconds since 1970, or no longer does (`null`). A message of the user's takes it off too.
     */
    | { type: "continuation"; at: number | null }
    /**
     * A usage limit stopped the session's work, and Swarmed carried it on in session `to` on
     * another account, by name (`null` for the main one), or found none free (`to` is `null`).
     * The session is left as it is.
     */
    | { type: "account_switched"; to: number | null; account: string | null }
    /**
     * The session carries on the work of session `from`, which a usage limit stopped, on
     * `account` (`null` for the main one). What stands before the fork's mark was said there.
     */
    | { type: "switched_from"; from: number; account: string | null }
    /**
     * A switch of the session's work to another account did not take: session `to` ended its
     * first turn in an error that was no usage limit, or the switch failed before that (`to` is
     * `null`). `account` is the one it was to go on on, `main` for the main one, empty where none
     * was chosen. The session's continuation, if it has one, stands.
     */
    | { type: "switch_failed"; to: number | null; account: string }
    /** What the agent expects the user to say next, offered after a turn. */
    | { type: "suggestion"; text: string }
    /** What the session's queue of waiting messages now holds. Never part of the history. */
    | { type: "queue"; messages: QueuedMessage[] }
    /** The session's supervision changed: by choice, or because its plan was approved. */
    | { type: "supervision_changed"; supervision: Supervision }
    /** What happened in the session's terminal, as given to the agent with the next message. */
    | { type: "terminal_shared"; text: string }
    /** A request was decided: by the user, or by the architect's session `by_session`. */
    | { type: "permission_answered"; request_id: string; allowed: boolean; by_session?: number }
    /**
     * A request was put to the architect's session `to`, to decide in the user's place; or with
     * `failed`, what that one did instead, it is the user's after all.
     */
    | { type: "request_put"; request_id: string; to: number; failed?: string }
    | { type: "permission_withdrawn"; request_id: string }
    | { type: "rate_limit"; status: string; resets_at: number | null; raw: unknown }
    /**
     * How Remote Control stands: whether the session can be reached from claude.ai and the
     * Claude app, and where (`url`), with Claude Code's words for a failure or a reconnection.
     */
    | {
          type: "remote_control";
          state: RemoteState;
          url: string | null;
          remote_id: string | null;
          detail: string | null;
      }
    | {
          /** The account's extra usage this billing period, in minor units of `currency`. */
          type: "extra_usage";
          enabled: boolean;
          used: number;
          limit: number | null;
          currency: string;
          decimals: number;
          limit_reached: boolean;
      }
    /** The account has no extra usage: an amount heard before no longer holds. */
    | { type: "no_extra_usage" }
    | {
          /** The plan's usage limits as Claude Code's `/usage` lists them, asked of it. */
          type: "usage_limits";
          limits: UsageLimit[];
      }
    | {
          type: "turn_done";
          is_error: boolean;
          result: string | null;
          cost_usd: number | null;
          /** How long the turn took, in milliseconds; absent from turns recorded before it was. */
          duration_ms?: number | null;
          /**
           * The tokens the session's own agent used in the turn, its sub-agents' left out.
           * Absent where the agent did not say, and from turns recorded before it was kept.
           */
          tokens?: Tokens;
      }
    | {
          type: "exited";
          code: number | null;
          stderr: string;
          /**
           * The signal that ended the process, where Swarmed had not begun to end it: that counts
           * as an error. Absent from every other end, and from those recorded before it was kept.
           */
          signal?: number;
      }
    /**
     * An interactive helper is at work in its terminal, or waits there for the user. Nothing of
     * its screen is in it; the end of its turn is a `turn_done`, its end an `exited`.
     */
    | { type: "helper_state"; waiting: boolean }
    | {
          type: "background";
          task_id: string;
          description: string;
          kind: string;
          state: BackgroundState;
          summary: string | null;
          /** The tool call that started it, for a sub-agent; `null` in older conversations. */
          tool_use_id: string | null;
          /** Where a command's output is written, if the agent said. */
          output_file: string | null;
          /**
           * Set when it ran in the foreground first, its call waiting on it, and was then moved
           * to the background. Absent otherwise.
           */
          moved?: boolean;
          /**
           * Set when the agent offers no way to stop it, such as a shell OpenCode left running.
           * Absent otherwise. The Background list reads `BackgroundTask.stoppable` instead.
           */
          unstoppable?: boolean;
      }
    /** One of the agent's own screens, such as `/usage`, with the contents the agent gave. */
    | { type: "screen"; command: string; title: string; note: string; sections: ScreenSection[] }
    /** A command that changes a setting, such as `/model`, puts its choices to the user. */
    | { type: "command_asked"; request_id: string; command: string; questions: AskedQuestion[] }
    /** The user answered such a question or put it aside; `said` is what came of it. */
    | { type: "command_answered"; request_id: string; said: string }
    /**
     * A command that only opens a screen in the agent's own terminal was sent, and the agent
     * said it has no screen to open it in. `command` is as it was typed, without its slash.
     */
    | { type: "terminal_only"; command: string }
    /**
     * The task's worktree was found on another branch than before (`null`: no branch): seen in
     * the middle of a turn, or, when it moved between turns, told to the agent with the user's
     * message.
     */
    | { type: "worktree_moved"; from: string | null; to: string | null; between_turns: boolean }
    /**
     * Whom session `child` works for changed, by the user's choice: recorded in it and in the
     * sessions it worked for and works for now. `null` is nobody.
     */
    | { type: "parent_changed"; child: number; parent: number | null; previous: number | null }
    /** The session's role changed, once something was said in it: its rules apply from here on. */
    | { type: "role_changed"; role: string | null; previous: string | null }
    /** The task's pull request changed in a way worth telling, recorded in one of its sessions. */
    | { type: "pull_changed"; number: number; url: string; change: PullChange }
    /** A task's pull request as just read; with session id 0, never stored. */
    | { type: "pull_read"; task_id: number; pull: Pull | null }
    /**
     * Something a sub-agent said or did. `parent` is the tool call that started it, which
     * tells one sub-agent from another.
     */
    | { type: "sub"; parent: string; event: AgentEvent }
    /**
     * A background action's run started or ended (`ActionRun`). Published, never stored, on an
     * event that says what runs in the background; nothing in the transcript.
     */
    | { type: "action_run"; run: number; state: BackgroundState }
    | { type: "other"; raw: unknown };

/** How far along something an agent left running is. */
export type BackgroundState = "running" | "completed" | "failed" | "stopped";

/** The tokens a turn used: what the model had to read anew, and what it wrote. */
export interface Tokens {
    /** What each request held that the model read anew: all of it but what came from the cache. */
    input: number;
    /** What it wrote: replies, thinking and tool calls. */
    output: number;
}

/**
 * Which way a running turn's tokens go: a request out and being read, its answer coming in,
 * or neither, while a tool runs.
 */
export type TokenPhase = "prompt" | "response" | "between";

/** One thing an agent left running behind its turn, as last heard of. */
export interface BackgroundTask {
    session_id: number;
    session_title: string;
    /** The agent's own id for it, which is how it is stopped. */
    task_id: string;
    description: string;
    /** What kind of thing it is, as the agent names it: `local_bash`, `local_agent`. */
    kind: string;
    state: BackgroundState;
    /** The agent's own line about how it ended. */
    summary: string | null;
    /** The tool call that started it, for a sub-agent: what opens its conversation. */
    tool_use_id: string | null;
    /** Whether what it printed can be read, with `sessionBackgroundOutput`. */
    output: boolean;
    /** Whether it can be stopped: not what its agent offers no way to stop, such as an OpenCode shell. */
    stoppable: boolean;
    /**
     * The run, for a background action's (`kind` "action"): how it is stopped and its output
     * read, with `actionRunStop` and `actionRunOutput`. `null` for what an agent left running.
     */
    run: number | null;
}

/** What a command an agent left running printed, or the part of it read this time. */
export interface BackgroundOutput {
    /** What it printed, from `start` on. */
    text: string;
    /** Where `text` starts in what it printed, in bytes: past the beginning for its latest part. */
    start: number;
    /** Where `text` ends: where to read on from. */
    end: number;
}

export interface SessionEvent {
    session_id: number;
    /**
     * The id the event was stored under, if it was stored; `null` for one only shown. A history
     * read holds every event of its session up to its `upto` already. Events the window makes up
     * itself leave it out.
     */
    event_id?: number | null;
    /** The session's status after this event, if the event changed it. */
    status: SessionStatus | null;
    /**
     * Whether the session is unread after this event, if the event changed that; `null` if it
     * did not, as for a turn that ends while sub-agents work on in the background. The core
     * always says; events the window makes up itself (the sample data) leave it out.
     */
    unread?: boolean | null;
    /**
     * What the session's agent has running in the background after this event, if the event
     * could change that: a report of something left running, or the agent's end. The core
     * always says; events the window makes up itself leave it out.
     */
    background?: BackgroundCount | null;
    /**
     * When the session was last active after this event, in seconds since 1970, if the event
     * was stored; `null` for one only shown. Events the window makes up itself leave it out.
     */
    active_at?: number | null;
    /**
     * When the session came to stand as it does after this event, in seconds since 1970, if
     * its status or unread flag changed; `null` leaves the session's as it is. Events the window
     * makes up itself leave it out.
     */
    status_since?: number | null;
    event: AgentEvent;
}

/** A session's history as read (`session_events`), and how far the read went. */
export interface SessionHistory {
    /** Everything the session has said and been told, oldest first. */
    events: AgentEvent[];
    /**
     * The highest event id the read covered: every event of the session stored under this id or
     * a lower one is in `events`, and one published with a higher id is not.
     */
    upto: number;
}

/**
 * What the main window hears when a session's own window went (`windows.rs` in the app crate):
 * the session, and whether to open it there, as Dock back asks.
 */
export interface WindowClosed {
    session: number;
    open: boolean;
}

/** A piece of what a session's terminal printed. */
export interface TerminalOutput {
    session_id: number;
    /** The text, with the escape sequences a terminal emulator expects. */
    data: string;
    /** How much the terminal had printed before this piece, as the core counts it. */
    offset: number;
    /** What runs in it has ended: `data` is empty, and nothing follows. */
    ended: boolean;
    /** Which run of the terminal printed this, as `TerminalOpened.run` names it. */
    run: number;
}

/** A terminal as it stands when it is opened. */
export interface TerminalOpened {
    /**
     * Escape sequences that redraw the terminal as it stands, at the size it was opened at: its
     * screen, its history and the modes its program set.
     */
    replay: string;
    /** Where the replay ends: output with a lower `offset` is in it, any other came after. */
    end: number;
    /** Which run of the terminal this is: only output of the same run belongs to it. */
    run: number;
    /**
     * What ran there has ended: `replay` is all it printed, and nothing follows. Only an
     * interactive helper's terminal is kept once it ended; any other is gone by then.
     */
    ended: boolean;
}

/** One line a hook printed, with the task it belongs to. */
export interface HookOutput {
    project: string;
    task: string;
    line: string;
}

/** What a new task in a project can start from. */
export interface BranchChoices {
    /** The ref a new branch would be created from. */
    base: string;
    /** Existing branches a task could check out instead. */
    existing: string[];
}

/**
 * A model an agent offers (`ModelInfo` in `agents.rs`): Claude Code's as its `/model` picker
 * lists them for the account, another agent's by name alone.
 */
export interface ModelInfo {
    /** What is stored and sent: what `--model` takes, an alias or a full id. */
    value: string;
    /** What is shown: Claude Code's `displayName` ("Fable 5.1"); the value for other agents. */
    name: string;
    /** One line on what it is for, shown as its tooltip in a menu. */
    description: string | null;
    /** The full id an alias stands for now (`claude-fable-5-2`): names a model an agent reports. */
    resolved: string | null;
    /** Whether it is a version of its own rather than an alias that follows the newest. */
    pinned: boolean;
    /** The efforts it takes: `null` where that is not known, so all are offered; empty for none. */
    efforts: Effort[] | null;
}

/** The models one account offers: Claude Code's `default` entry apart, then the rest in order. */
export interface ModelList {
    /** Claude Code's `default` entry: what "Default model" runs on, its tooltip and efforts. */
    default: ModelInfo | null;
    models: ModelInfo[];
}

/** An agent sessions can run on. */
export interface AgentInfo {
    id: string;
    name: string;
    /** The models worth offering for it: Claude Code's are those of the main account. */
    models: ModelInfo[];
    /**
     * What a session that leaves the model open runs on, where Swarmed decides that rather than
     * the agent: the first of `models`, for an agent picked from OpenRouter. `null` otherwise.
     */
    default_model: string | null;
    /** Claude Code's `default` entry for the main account; `null` for any other agent. */
    model_default: ModelInfo | null;
    /**
     * Claude Code's models for each named account, read or the four aliases until they are;
     * empty for any other agent. An account not in it offers the main account's.
     */
    account_models: Record<string, ModelList>;
    /** What it can do that not every agent can. */
    capabilities: Capabilities;
    /**
     * How its account's usage is shown, if it can be read: the core has a usage reader for it;
     * `null` for an agent without one. Known before any figure is heard, and whether or not
     * the figures could be read.
     */
    usage: UsageShown | null;
}

/** What an agent does in Auto with what it does not find safe: it asks, or has it allowed. */
export type InAuto = "asks" | "asks_nothing";

/**
 * What an agent can do that not every agent can, as the core says it of each (`Capabilities` in
 * `agents.rs`): what is offered goes by this, and never by which agent it is. An agent set up by
 * hand, of which nothing is known, can do none of it.
 */
export interface Capabilities {
    /**
     * Whether a message written while it works can be taken into the turn under way, at its
     * next step, without stopping it: Claude Code's way.
     */
    hears_mid_turn: boolean;
    /**
     * Whether a command or sub-agent that a tool call waits on can be sent to the background,
     * so that the call returns and the turn goes on: Claude Code's Ctrl+B.
     */
    sends_to_background: boolean;
    /** Whether its sessions can be reached from elsewhere by its own Remote Control. */
    remote_control: boolean;
    /**
     * Whether it can resume a conversation of its own at an earlier message. Any other is told what
     * was said up to there, in a new conversation.
     */
    resumes_at_message: boolean;
    /** Whether its Auto judges each action, so that a role that changes no files may be in it. */
    judges_in_auto: boolean;
    /** Whether it signs in by itself alone, and so is given none of the stored API keys. */
    own_sign_in: boolean;
    /** Whether a conversation of it that opens shows that it took in a command sent first. */
    opening_takes_command: boolean;
    /** What the names of the variables start with that it is never given. */
    never_given: string[];
    /**
     * Whether its sessions can be put in plan mode: it plans without changing anything, then asks
     * for its plan to be approved (`ExitPlanMode`) before it builds.
     */
    plans: boolean;
    /**
     * What it does in Auto. One that asks nothing has every request allowed there, so a window
     * elsewhere does not offer it Auto (`unasked.ts`).
     */
    in_auto: InAuto;
    /** Whether its sessions can be given an effort, which the core matches to its own levels. */
    effort: boolean;
    /** Whether it has a fast mode to ask for. */
    fast: boolean;
    /** Whether its sessions can be given a size to compact at (`Session.compact_window`). */
    compact_window: boolean;
    /**
     * Whether it tells, as a session on it starts, what became of every server it has, its own
     * among them, which the list of servers then shows (`McpServerView.status`).
     */
    reports_servers: boolean;
    /**
     * Whether it answers to the skills it has by itself: a message that calls one as `/name` goes
     * to it as it was typed. Any other agent is handed what the skill says in the message's place.
     */
    answers_to_own_skills: boolean;
    /**
     * Whether it is given Swarmed's own tool server as `swarmed` alone. Any other agent is given it
     * under a name of this installation's own.
     */
    plain_server_name: boolean;
}

/** Which side of a usage window is stated: how much is used, or how much remains. */
export type UsageSide = "used" | "remaining";

/**
 * How a usage reader's figures are shown: what differs from one agent's account to another's
 * beyond the figures, said once by the core so that nothing here tells agents apart for it.
 */
export interface UsageShown {
    /**
     * Which side of a window is stated. With `remaining`, a window past its reset has a new
     * allowance that is unknown until the reader is asked again.
     */
    shows: UsageSide;
    /** Whether it reports extra usage, money spent past the plan's limits, beside the windows. */
    extra: boolean;
    /** What the command says while no figure has been heard. */
    unheard: string;
    /** What is said when it was asked and gave no figures in time: the likely reason. */
    no_answer: string;
}

/** How a new session should run. */
/** What can be changed about a session after it was created. */
export interface SessionSettings {
    /** A model name the agent accepts, or `null` for its default. */
    model: string | null;
    supervision: Supervision;
    /**
     * How hard the model thinks, or `null` for the agent's default. An agent takes it when it
     * starts, so a running one is restarted between turns and carries on the conversation.
     */
    effort: Effort | null;
    /**
     * Whether the agent is asked for its fast mode: quicker answers at a higher price. Like
     * the effort, it is taken when the agent starts. Left out, it is off.
     */
    fast?: boolean;
    /**
     * How full the context gets before Claude Code compacts it by itself, in tokens; `null`
     * for Auto, the window Claude Code picks for the model and account. Like the effort, it is
     * taken when the agent starts.
     */
    compact_window: number | null;
}

/** How hard the model thinks before it answers. */
export type Effort = "low" | "medium" | "high" | "xhigh" | "max";

/** The kind of file a conversation is exported as: Markdown, or one self-contained HTML page. */
export type ExportFormat = "markdown" | "html";

/**
 * What an export puts in beside what was said, which always goes in: each off unless asked.
 * Claude Code's screens and images tools returned never go in.
 */
export interface ExportParts {
    /** What the model thought. */
    thinking: boolean;
    /** Tool calls, by name and input. */
    tools: boolean;
    /** What tools returned, which can hold anything a file or command showed. */
    results: boolean;
    /** What the session's terminal printed that went to the agent with a message. */
    terminal: boolean;
    /** Images pasted into messages: carried in an HTML file, named in a Markdown one. */
    images: boolean;
}

export interface SessionSetup {
    /** An agent id, or `null` for Claude Code. */
    agent: string | null;
    /** A model name the agent accepts, or `null` for its default. */
    model: string | null;
    supervision: Supervision;
    effort: Effort | null;
    /** Whether the agent is asked for its fast mode, where it has one. Left out, it is off. */
    fast?: boolean;
    /** The name of the session's role; left out or `null` for none. */
    role?: string | null;
}

/**
 * A role's own model, effort and mode (`RoleDefault`); a model or effort left out is the agent's
 * own, or that of the agent that starts the session, and a mode left out is the role's own. A
 * model the session's agent does not offer is passed over.
 */
export interface RoleDefault {
    /** A model by the name its agent offers it under, such as `fable`. */
    model?: string | null;
    /** How hard the model thinks. */
    effort?: Effort | null;
    /**
     * The mode a role that changes no files starts its sessions in: `plan` or `auto`, Auto only
     * on Claude Code (plan mode on any other agent). The core passes over any other, and this
     * on a role that holds no supervision, such as the implementer.
     */
    supervision?: Supervision | null;
}

/** A role a session can have, as the core keeps it (`roles.rs`). */
export interface RoleInfo {
    /** Its name, which the session keeps: `architect` and the like. */
    name: string;
    /** What it is for, in one line that follows "A planner": "plans one part inside one task…". */
    description: string;
    /** The supervision it starts in; `null` for what was chosen for the session. */
    supervision: Supervision | null;
    /**
     * The supervision it goes on in once the user approves its plan, for a role that hands the
     * plan on to sessions it starts and follows; `null` to stay in plan mode.
     */
    approved_supervision: Supervision | null;
    /** Whether its agent changes files. */
    changes_files: boolean;
    /** The roles of the sessions it may start. */
    starts: string[];
    /** The role of a session it starts without naming one. */
    child: string | null;
}

/** One of the two kinds of device a task can have: an iOS Simulator, or an Android emulator. */
export type DevicePlatform = "ios" | "android";

/** How a task's device stands, as written down: nothing asks the simulator or the emulator. */
export interface DeviceState {
    task_id: number;
    platform: DevicePlatform;
    /** Whether the task's own has been made: a simulator of its own, or an AVD. */
    made: boolean;
    /** Whether it runs, booted or booting, here or in another Swarmed. */
    running: boolean;
    /** Whether it has booted. */
    ready: boolean;
    /** The simulator's UDID, or the emulator's serial (`emulator-<port>`), once made. */
    id: string | null;
    /** Its name, once made. */
    name: string | null;
    /**
     * Whether it runs, or would start, with a window of its own: always for the iOS Simulator;
     * for the Android emulator as it was started while it runs, else as the settings say.
     */
    windowed: boolean;
}

/** A running device, as the sidebar marks it: running work is never hidden. */
export interface DeviceMark {
    platform: DevicePlatform;
    /** Whether it has booted; it boots while not. */
    ready: boolean;
    /**
     * Whether it runs with a window of its own: the simulator always; the emulator as it was
     * started (`android_display` then), whatever the settings say now.
     */
    windowed: boolean;
}

/** A device type or a runtime of the iOS Simulator. */
export interface DeviceChoice {
    /** What the settings keep, such as `com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro`. */
    id: string;
    /** What the user reads, such as `iPhone 17 Pro`. */
    name: string;
}

/** The devices the user can pick, per platform, or why a platform offers none, in words. */
export interface DeviceChoices {
    /** What an iOS Simulator can be made of; `null` where `simctl` is not there. */
    ios: { device_types: DeviceChoice[]; runtimes: DeviceChoice[] } | null;
    /** The Android virtual devices, and the SDK whose emulator runs them; `null` without one. */
    android: { avds: string[]; sdk: string } | null;
    ios_missing: string | null;
    android_missing: string | null;
}

/** The browser a task's Chrome runs on, or what would install one. */
export interface BrowserSetup {
    /** Such as "Google Chrome"; `null` if none was found. */
    name: string | null;
    path: string | null;
    /** What would install one, shown before it runs; `null` where Swarmed knows no way. */
    install_command: string | null;
    /** Whether the program was set in the settings rather than found. */
    chosen: boolean;
}

/** A dialog a page opened (`alert`, `confirm`, `prompt`), which holds it until answered. */
export interface PageDialog {
    kind: string;
    message: string;
    default_prompt: string;
}

/** A page open in a task's Chrome. */
export interface BrowserTab {
    id: string;
    title: string;
    url: string;
    loading: boolean;
    can_go_back: boolean;
    can_go_forward: boolean;
    dialog: PageDialog | null;
    /** The session whose browser tools last acted in it. */
    acted_by: number | null;
}

/** Where an element was on the page's screen, in CSS pixels. */
export interface ElementBox {
    x: number;
    y: number;
    width: number;
    height: number;
}

/** One computed style of an element. */
export interface ElementStyle {
    property: string;
    value: string;
}

/**
 * An element of a page the user picked in the Browser pane, as read from Chrome and kept for
 * the session its message goes to, with its picture. A message names it by its `number`.
 */
export interface PickedElement {
    number: number;
    /** What its token and its line under the message call it: `button "Save" on /settings`. */
    label: string;
    url: string;
    tag: string;
    element_id: string | null;
    classes: string[];
    /** A selector that found it alone on the page when it was picked. */
    selector: string;
    role: string | null;
    /** Its accessible name. */
    name: string | null;
    text: string;
    html: string;
    bounds: ElementBox | null;
    styles: ElementStyle[];
    /** Its picture in the session's folder, if one could be taken. */
    picture: string | null;
}

/** What the Browser pane shows of a task's Chrome. */
export interface BrowserState {
    task_id: number;
    running: boolean;
    /** Which browser, such as "Google Chrome", once it runs here. */
    name: string | null;
    /** Where its DevTools endpoint answers: `http://127.0.0.1:<port>`. */
    endpoint: string | null;
    websocket: string | null;
    tabs: BrowserTab[];
    /** The tab the pane shows. */
    shown: string | null;
    /** Where what its pages download goes. */
    downloads: string;
    /** Whether it runs with a window of its own, which Chrome draws and the pane does not. */
    windowed: boolean;
}

export type ConsoleLevel = "debug" | "info" | "warning" | "error";

/** One line a page logged, or an error it did not catch. */
export interface ConsoleLine {
    /** Its place among every line of the task's Chrome: higher is later. */
    n: number;
    level: ConsoleLevel;
    text: string;
    /** Where it was said, as `address:line`. */
    source: string | null;
    /** When, in milliseconds since 1970. */
    at: number;
}

/** What the tasks' browsers show, as the core publishes it. */
export type BrowserEvent =
    | {
          kind: "frame";
          task_id: number;
          tab: string;
          /** A JPEG, in base64. */
          data: string;
          /** The page's size, in CSS pixels. */
          width: number;
          height: number;
      }
    /**
     * How the browser stands, also once a front end hid it (`browserHide`), with `shown` then
     * `null`: another that still shows the pane shows its tab again.
     */
    | ({ kind: "state" } & BrowserState)
    | { kind: "console"; task_id: number; tab: string; line: ConsoleLine }
    /** A session's agent asked for the browser to be shown (`show_browser`), on its tab. */
    | { kind: "show"; task_id: number; session_id: number; tab: string | null };

/** The room the pane gives a page: CSS pixels, and screen pixels per CSS pixel. */
export interface Viewport {
    width: number;
    height: number;
    scale: number;
}

/**
 * One finger on the picture of a task's Android emulator, in the Device pane: where, as
 * fractions of the picture as shown, and whether it presses. `id` is its slot, 0 to 8 (the
 * mouse's 0), the same from its press until it lifts; 9 is the wheel's (`DeviceWheel`).
 */
export interface DeviceTouch {
    id: number;
    x: number;
    y: number;
    down: boolean;
}

/**
 * A key on the emulator's picture, or one of its buttons, by the DOM's name for it
 * (`KeyboardEvent.key`); the buttons as `GoBack`, `GoHome`, `AppSwitch`, `Power`,
 * `AudioVolumeUp` and `AudioVolumeDown`. Each is a press, then a release.
 */
export interface DeviceKey {
    key: string;
    down: boolean;
}

/**
 * A scroll of the wheel or the trackpad on the emulator's picture, all as fractions of the
 * picture as shown: where, and how far (`deltaX` and `deltaY` over its width and height, a line
 * counted as 40 CSS pixels and a page as 800), with the DOM's sign: a positive `dy` scrolls the
 * content down. Phones drop the emulator's wheel, so the core drags a finger that far in slot 9,
 * lifting it 150 ms after the last.
 */
export interface DeviceWheel {
    x: number;
    y: number;
    dx: number;
    dy: number;
}

/** What the tasks' Android emulators shown in the Device pane send, as the core publishes it. */
export type DeviceEvent =
    | {
          kind: "frame";
          task_id: number;
          /** A JPEG, in base64. */
          data: string;
          /**
           * The picture's size, in its own pixels as the emulator sent it: at most the room asked
           * for times its scale, in the device's shape (turned with it).
           */
          width: number;
          height: number;
      }
    /** A session's agent asked for the task's Android emulator to be shown (`show_browser`). */
    | { kind: "show"; task_id: number; session_id: number }
    /**
     * The link to the task's emulator broke and could not be mended after a few tries: its
     * pictures have ended until it is shown again (`deviceShow`). `reason` is the core's few
     * words, safe to show.
     */
    | { kind: "lost"; task_id: number; reason: string }
    /**
     * A front end hid the task's emulator (`deviceHide`): its pictures have ended. Another that
     * still shows the pane asks for them again (`deviceShow`).
     */
    | { kind: "hidden"; task_id: number };

/** The keys held down with a click or a key. */
export interface Modifiers {
    alt: boolean;
    ctrl: boolean;
    meta: boolean;
    shift: boolean;
}

/** One thing the mouse did on the picture of a page, in the page's CSS pixels. */
export interface MouseInput {
    kind: "down" | "up" | "move" | "wheel";
    x: number;
    y: number;
    button: "none" | "left" | "middle" | "right" | "back" | "forward";
    buttons: number;
    click_count: number;
    delta_x: number;
    delta_y: number;
    modifiers: Modifiers;
}

/** One key pressed or let go on the picture of a page. */
export interface KeyInput {
    kind: "down" | "up";
    key: string;
    code: string;
    key_code: number;
    modifiers: Modifiers;
    repeat: boolean;
}

/** Where a tab is to go: to an address typed, back, forward, again, or stop loading. */
export type BrowserGo = { address: string } | "back" | "forward" | "reload" | "stop";
