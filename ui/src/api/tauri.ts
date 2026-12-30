import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { Draft } from "../sending";
import type { Api } from "./client";
import type {
    Account,
    Action,
    ActionRun,
    AgentInfo,
    AgentSetup,
    ApiKeyInfo,
    AppShown,
    BackgroundOutput,
    BranchChoices,
    BrowserEvent,
    BrowserSetup,
    BrowserSite,
    BrowserState,
    BuiltinMcpView,
    Check,
    Cleaned,
    Cleanup,
    CleanupRun,
    CloudTask,
    ConsoleLine,
    Costs,
    Descendant,
    DeviceChoices,
    DeviceEvent,
    DeviceState,
    DictationEvent,
    Environment,
    ExportFormat,
    FileChange,
    FileDiff,
    FileVersion,
    Found,
    GitHubItem,
    GitHubItems,
    Guide,
    HookOutput,
    HookRun,
    Issue,
    IssueDetail,
    IssueList,
    IssueSource,
    JiraSite,
    LineAuthors,
    LinkOpened,
    McpServerView,
    Memories,
    MergeReport,
    MergeRules,
    ModelList,
    OutsideSessions,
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
    ReviewSent,
    ReviewWork,
    RewindCheck,
    RewindDone,
    RoleInfo,
    Schedule,
    SearchHit,
    Session,
    SessionEvent,
    SessionHistory,
    Settings,
    SetupLog,
    SiblingLink,
    SideAnswer,
    SignInStart,
    Skill,
    SlashCommand,
    Task,
    TaskFile,
    TaskNaming,
    TaskStarted,
    Template,
    TerminalOpened,
    TerminalOutput,
    TrackerSignIn,
    Turn,
    TurnChanges,
    Unpublished,
    UpdateState,
    Usage,
    UsageAsk,
    UsageOfAccount,
    ViewAnswer,
    Watch,
    WindowClosed,
} from "./types";

/** What the save dialog offers to save an export as, by its format: the ending the core takes. */
const SAVE_FILTERS: Record<ExportFormat, { name: string; extensions: string[] }> = {
    markdown: { name: "Markdown", extensions: ["md"] },
    html: { name: "HTML", extensions: ["html"] },
};

/** What a message points at besides its words, as the core's commands take it: none for each left out. */
function attached(files?: string[], sessions?: number[], github?: number[], elements?: number[]) {
    return {
        files: files ?? [],
        sessions: sessions ?? [],
        github: github ?? [],
        elements: elements ?? [],
    };
}

/** Calls one of the app's commands by its name with its arguments, as Tauri's `invoke` does. */
export type Invoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

/**
 * What a window does through its own shell rather than a command: the system's dialogs, files
 * dropped on it, its version, and the events it hears. A window elsewhere does these its own way
 * (`http.ts`).
 */
export type ShellPart =
    | "pickFiles"
    | "onFilesDropped"
    | "pickFolder"
    | "pickSavePath"
    | "version"
    | "onUpdateState"
    | "onHookOutput"
    | "onTerminalOutput"
    | "onBrowserEvent"
    | "onDeviceEvent"
    | "onClaudeTerminalOutput"
    | "onSessionEvent"
    | "onNoticeOpened"
    | "onLinkWaiting"
    | "onDictation"
    | "onPhonePairing"
    | "onEventsLagged"
    | "onMenu"
    | "onSessionWindowClosed"
    | "onWindowCloseAsked"
    | "configurationSaved"
    | "onConfigurationSaved";

/** Everything a window asks of the app by a command, as the app's commands are named and take it. */
export type Commands = Omit<Api, ShellPart | "remote">;

/**
 * Where a frame loads an agent's document from (a view, an MCP app), by the id the core or the
 * Mac's server gave it when it was handed over: an origin of its own either way.
 */
export interface Addresses {
    view(id: string): string | Promise<string>;
    app(id: string): string | Promise<string>;
}

/** The app's own scheme (the app crate's `main.rs`): views from one origin, each app from its own. */
const IN_THE_APP: Addresses = {
    view: (id) => `swarmed-view://localhost/${id}`,
    app: (id) => `swarmed-view://app-${id}/`,
};

/**
 * The app's commands, each by its name and with its arguments as the app takes them, sent by
 * `invoke`: Tauri's in the app's own windows, over the network in a browser elsewhere
 * (`http.ts`), so both send the same. A document handed over loads from `addresses`.
 */
export function commandsOver(invoke: Invoke, addresses: Addresses = IN_THE_APP): Commands {
    return {
        overview: () => invoke<Project[]>("overview"),
        agents: () => invoke<AgentInfo[]>("agents"),
        mcpServers: () => invoke<McpServerView[]>("mcp_servers"),
        mcpSave: (server) => invoke<McpServerView[]>("mcp_save", { server }),
        mcpRemove: (name) => invoke<McpServerView[]>("mcp_remove", { name }),
        builtinMcpServers: () => invoke<BuiltinMcpView[]>("builtin_mcp_servers"),
        builtinMcpCheck: (name, full) =>
            invoke<BuiltinMcpView>("builtin_mcp_check", { name, full }),
        builtinMcpInstall: (name) => invoke<BuiltinMcpView>("builtin_mcp_install", { name }),
        builtinMcpTurnOn: (name, copy) =>
            invoke<BuiltinMcpView>("builtin_mcp_turn_on", { name, copy }),
        builtinMcpTurnOff: (name) => invoke<BuiltinMcpView>("builtin_mcp_turn_off", { name }),
        builtinMcpRemoveRegistration: (name, key) =>
            invoke<BuiltinMcpView>("builtin_mcp_remove_registration", { name, key }),
        builtinMcpRestartSessions: (name) =>
            invoke<BuiltinMcpView>("builtin_mcp_restart_sessions", { name }),
        builtinMcpOpen: (name) => invoke<void>("builtin_mcp_open", { name }),
        builtinMcpTrashOld: (name) => invoke<BuiltinMcpView>("builtin_mcp_trash_old", { name }),
        actions: (project) => invoke<Action[]>("actions", { project }),
        actionSave: (project, action) => invoke<Action[]>("action_save", { project, action }),
        actionMove: (project, name, by) => invoke<Action[]>("action_move", { project, name, by }),
        actionRemove: (project, name) => invoke<Action[]>("action_remove", { project, name }),
        actionRun: (sessionId, name) => invoke<ActionRun>("action_run", { sessionId, name }),
        actionRunStop: (run) => invoke("action_run_stop", { run }),
        actionRunOutput: (run, from) =>
            invoke<BackgroundOutput | null>("action_run_output", { run, from }),
        templates: () => invoke<Template[]>("templates"),
        templateSave: (name, text, label) =>
            invoke<Template[]>("template_save", { name, text, label }),
        templateMove: (name, by) => invoke<Template[]>("template_move", { name, by }),
        templateRemove: (name) => invoke<Template[]>("template_remove", { name }),
        schedules: () => invoke<Schedule[]>("schedules"),
        scheduleAdd: (schedule) => invoke<Schedule[]>("schedule_add", { schedule }),
        scheduleEdit: (id, schedule) => invoke<Schedule[]>("schedule_edit", { id, schedule }),
        schedulePause: (id, paused) => invoke<Schedule[]>("schedule_pause", { id, paused }),
        scheduleRemove: (id) => invoke<Schedule[]>("schedule_remove", { id }),
        scheduleRunNow: (id) => invoke<void>("schedule_run_now", { id }),
        watches: () => invoke<Watch[]>("watches"),
        watchAdd: (watch) => invoke<Watch[]>("watch_add", { watch }),
        watchEdit: (id, watch) => invoke<Watch[]>("watch_edit", { id, watch }),
        watchPause: (id, paused) => invoke<Watch[]>("watch_pause", { id, paused }),
        watchRemove: (id) => invoke<Watch[]>("watch_remove", { id }),
        usage: () => invoke<Usage>("usage"),
        cleanup: () => invoke<Cleanup>("cleanup"),
        cleanupClean: (kind, keys, atRisk) =>
            invoke<Cleaned>("cleanup_clean", { kind, keys, atRisk }),
        cleanupRun: () => invoke<CleanupRun | null>("cleanup_run"),
        costs: () => invoke<Costs>("costs"),
        snapshots: (project) => invoke("snapshots", { project }),
        snapshotSave: (project, task) => invoke("snapshot_save", { project, task }),
        snapshotRemove: (project, environment) =>
            invoke("snapshot_remove", { project, environment }),
        analytics: () => invoke("analytics"),
        effortDefault: (agent, model) => invoke<string | null>("effort_default", { agent, model }),
        agentSetups: () => invoke<AgentSetup[]>("agent_setups"),
        agentInstall: (id) => invoke<AgentSetup>("agent_install", { id }),
        agentConfigure: (id, models) => invoke<AgentSetup>("agent_configure", { id, models }),
        agentModelsRefresh: (id) => invoke<AgentSetup>("agent_models_refresh", { id }),
        claudeModelsRefresh: (account) => invoke<ModelList>("claude_models_refresh", { account }),
        agentDefaultModel: (id, model) => invoke<AgentSetup>("agent_default_model", { id, model }),
        openrouterModels: () => invoke<string[]>("openrouter_models"),
        projectAdd: (path) => invoke<Project>("project_add", { path, name: null }),
        groupAdd: (name, members) => invoke<Project>("group_add", { name, members }),
        projectRemove: (name, force) => invoke("project_remove", { name, force }),
        projectMove: (project, by) => invoke<void>("project_move", { project, by }),
        taskMove: (project, task, by) => invoke<void>("task_move", { project, task, by }),
        sessionMove: (id, by) => invoke<void>("session_move", { id, by }),
        cloudTaskMove: (id, by) => invoke<void>("cloud_task_move", { id, by }),
        projectPin: (project, pinned) => invoke<void>("project_pin", { project, pinned }),
        projectMute: (project, muted) => invoke<void>("project_mute", { project, muted }),
        taskPin: (project, task, pinned) => invoke<void>("task_pin", { project, task, pinned }),
        sessionPin: (id, pinned) => invoke<void>("session_pin", { id, pinned }),
        taskHighlight: (project, task, colour) =>
            invoke<void>("task_highlight", { project, task, colour }),
        sessionHighlight: (id, colour) => invoke<void>("session_highlight", { id, colour }),
        sessionSnooze: (id, until) => invoke<void>("session_snooze", { id, until }),
        taskRemove: (project, name, force) =>
            // Its branch goes too, unless commits on it exist nowhere else: the core keeps it then.
            invoke("task_remove", { project, name, force, deleteBranch: true }),
        taskDone: (project, name, closeWorkers) =>
            invoke<string[]>("task_done", { project, name, closeWorkers }),
        taskDescendantsElsewhere: (project, name) =>
            invoke<Descendant[]>("task_descendants_elsewhere", { project, name }),
        taskUndone: (project, name) => invoke<void>("task_undone", { project, name }),
        branchChoices: (project) => invoke<BranchChoices>("branch_choices", { project }),
        taskNameFor: (project, prompt, agent, account) =>
            invoke<TaskNaming | null>("task_name_for", { project, prompt, agent, account }),
        taskNew: (project, name, branch, environment, account) =>
            invoke<Task>("task_new", { project, name, branch, environment, account }),
        taskStart: (project, name, { setup: { agent, role, ...how }, ...start }) =>
            invoke<TaskStarted>("task_start", {
                project,
                name,
                start: { ...start, agent, role: role ?? null, how },
            }),
        taskSetup: (project, name) => invoke<Task>("task_setup", { project, name }),
        taskSetupStop: (project, name) => invoke<void>("task_setup_stop", { project, name }),
        taskStartAnyway: (project, name) =>
            invoke<number[]>("task_start_anyway", { project, name }),
        taskSetupLog: (project, name) => invoke<SetupLog>("task_setup_log", { project, name }),
        cloudDelegate: (project, prompt, task, provider) =>
            invoke<CloudTask>("cloud_delegate", { project, prompt, task, provider }),
        cloudDelegateConversation: (id, instruction, provider) =>
            invoke<CloudTask>("cloud_delegate_conversation", { id, instruction, provider }),
        cloudTasks: (project, refresh) => invoke<CloudTask[]>("cloud_tasks", { project, refresh }),
        cloudTaskForget: (id) => invoke<void>("cloud_task_forget", { id }),
        cloudTaskOpen: (id) => invoke<void>("cloud_task_open", { id }),
        cloudTaskDiff: (id) => invoke<string>("cloud_task_diff", { id }),
        cloudTaskApply: (id, project, name) =>
            invoke<void>("cloud_task_apply", { id, project, name }),
        stackStart: (project, task) => invoke<boolean>("stack_start", { project, task }),
        stackStop: (project, task) => invoke<void>("stack_stop", { project, task }),
        stackLog: (project, task) => invoke<string>("stack_log", { project, task }),
        skills: () => invoke<Skill[]>("skills"),
        skillBody: (name) => invoke<string>("skill_body", { name }),
        skillSave: (name, description, body) =>
            invoke<Skill[]>("skill_save", { name, description, body }),
        skillRemove: (name) => invoke<Skill[]>("skill_remove", { name }),
        skillShare: (origin, name, shared) =>
            invoke<Skill[]>("skill_share", { origin, name, shared }),
        environments: (project) => invoke<Record<string, Environment>>("environments", { project }),
        environmentSave: (project, name, environment) =>
            invoke<void>("environment_save", { project, name, environment }),
        environmentRemove: (project, name) => invoke<void>("environment_remove", { project, name }),
        environmentDefault: (project) => invoke<string | null>("environment_default", { project }),
        environmentSetDefault: (project, name) =>
            invoke<void>("environment_set_default", { project, name }),
        accounts: () => invoke<Account[]>("accounts"),
        accountAdd: (name, agent, dir) => invoke<Account>("account_add", { name, agent, dir }),
        accountRemove: (name) => invoke<void>("account_remove", { name }),
        accountDefault: (project) => invoke<string | null>("account_default", { project }),
        accountSetDefault: (project, name) =>
            invoke<void>("account_set_default", { project, name }),
        taskUnpublished: (project, name) =>
            invoke<Unpublished>("task_unpublished", { project, name }),
        taskPullMessage: (project, name, session) =>
            invoke<PullDraft>("task_pull_message", { project, name, session }),
        taskCommitMessage: (project, name, session) =>
            invoke<string>("task_commit_message", { project, name, session }),
        taskCommit: (project, name, message, pastHook) =>
            invoke<Published>("task_commit", { project, name, message, pastHook }),
        taskPush: (project, name, pastHook) =>
            invoke<Published>("task_push", { project, name, pastHook }),
        taskHookRuns: (project, name) => invoke<HookRun[]>("task_hook_runs", { project, name }),
        taskHookStop: (project, name, run) =>
            invoke<void>("task_hook_stop", { project, name, run }),
        taskSwitch: (project, name, branch) =>
            invoke<void>("task_switch", { project, name, branch }),
        taskPullDraft: (project, name) => invoke<PullDraft>("task_pull_draft", { project, name }),
        taskPullCreate: (project, name, draft, asDraft) =>
            invoke<Pull>("task_pull_create", { project, name, draft, asDraft }),
        taskPull: (project, name) => invoke<Pull | null>("task_pull", { project, name }),
        taskPullLinkSiblings: (project, name) =>
            invoke<SiblingLink[]>("task_pull_link_siblings", { project, name }),
        taskPullFailure: (project, name, session) =>
            invoke<string>("task_pull_failure", { project, name, session }),
        taskPullCheckSummaries: (project, name) =>
            invoke<Check[]>("task_pull_check_summaries", { project, name }),
        taskPullOpen: (project, name, check) =>
            invoke<void>("task_pull_open", { project, name, check }),
        taskPullFixes: (project, name) =>
            invoke<PullFixes | null>("task_pull_fixes", { project, name }),
        taskPullResume: (project, name) =>
            invoke<PullFixes | null>("task_pull_resume", { project, name }),
        projectIssues: (project, filter) =>
            invoke<IssueList>("project_issues", { project, filter }),
        projectIssue: (project, issue) => invoke<IssueDetail>("project_issue", { project, issue }),
        taskIssue: (project, name) => invoke<Issue | null>("task_issue", { project, name }),
        projectIssueSource: (project) => invoke<IssueSource>("project_issue_source", { project }),
        projectIssueSourceSet: (project, source) =>
            invoke<void>("project_issue_source_set", { project, source }),
        trackerSignIns: () => invoke<TrackerSignIn[]>("tracker_sign_ins"),
        trackerSignInStart: (tracker) => invoke<SignInStart>("tracker_sign_in_start", { tracker }),
        trackerSignInFinish: (id) => invoke<TrackerSignIn>("tracker_sign_in_finish", { id }),
        trackerSignOut: (tracker) => invoke<void>("tracker_sign_out", { tracker }),
        jiraSites: () => invoke<JiraSite[]>("jira_sites"),
        memories: (project) => invoke<Memories>("memories", { project }),
        memory: (project, file) => invoke<string>("memory", { project, file }),
        memoryOpen: (project, file) => invoke<void>("memory_open", { project, file }),
        projectReviewList: (project, kind) =>
            invoke<ReviewList>("project_review_list", { project, kind }),
        projectReviewPull: (project, number) =>
            invoke<PullUnderReview>("project_review_pull", { project, number }),
        projectReviewHead: (project, number) =>
            invoke<string>("project_review_head", { project, number }),
        projectReviewSend: (project, number, review) =>
            invoke<ReviewSent>("project_review_send", { project, number, review }),
        projectReviewReply: (project, number, commentId, body) =>
            invoke<void>("project_review_reply", { project, number, commentId, body }),
        projectReviewViewed: (project, number, path, viewed) =>
            invoke<void>("project_review_viewed", { project, number, path, viewed }),
        projectReviewWork: (project, number) =>
            invoke<ReviewWork>("project_review_work", { project, number }),
        projectReviewGuide: (project, number) =>
            invoke<Guide | null>("project_review_guide", { project, number }),
        projectReviewGuideWrite: (project, number) =>
            invoke<Guide>("project_review_guide_write", { project, number }),
        projectMergeRules: (project) => invoke<MergeRules>("project_merge_rules", { project }),
        taskPullMerge: (project, name, method, when, head) =>
            invoke<MergeReport>("task_pull_merge", { project, name, method, when, head }),
        taskPullAutoMergeOff: (project, name) =>
            invoke<MergeReport>("task_pull_auto_merge_off", { project, name }),
        taskPullReviewers: (project, name) =>
            invoke<ReviewerList>("task_pull_reviewers", { project, name }),
        taskPullAskReview: (project, name, login) =>
            invoke<Pull | null>("task_pull_ask_review", { project, name, login }),
        taskChanges: (project, name) => invoke<FileChange[]>("task_changes", { project, name }),
        taskDiff: (project, name, path) => invoke<FileDiff>("task_diff", { project, name, path }),
        taskLineAuthors: (project, name, path) =>
            invoke<LineAuthors>("task_line_authors", { project, name, path }),
        sessionTurns: (id) => invoke<Turn[]>("session_turns", { id }),
        sessionTurnChanges: (id, message) =>
            invoke<TurnChanges>("session_turn_changes", { id, message }),
        sessionTurnDiff: (id, message, path) =>
            invoke<FileDiff>("session_turn_diff", { id, message, path }),
        taskChangeVersion: (project, name, path, side) =>
            invoke<FileVersion>("task_change_version", { project, name, path, side }),
        taskChangeOpen: (project, name, path, side) =>
            invoke<void>("task_change_open", { project, name, path, side }),
        sessionTurnVersion: (id, message, path, side) =>
            invoke<FileVersion>("session_turn_version", { id, message, path, side }),
        sessionTurnOpen: (id, message, path, side) =>
            invoke<void>("session_turn_open", { id, message, path, side }),
        sessionRewindCheck: (id, message) =>
            invoke<RewindCheck>("session_rewind_check", { id, message }),
        sessionRewind: (id, message, files) =>
            invoke<RewindDone>("session_rewind", { id, message, files }),
        sessionFilesPutBack: (id) => invoke("session_files_put_back", { id }),
        taskFiles: (project, name, dir) => invoke("task_files", { project, name, dir }),
        taskFile: (project, name, path) => invoke<TaskFile>("task_file", { project, name, path }),
        taskOpenFile: (project, name, path) => invoke("task_open_file", { project, name, path }),
        taskOpenTerminal: (project, name) => invoke("task_open_terminal", { project, name }),
        taskOpenEditor: (project, name) => invoke("task_open_editor", { project, name }),
        taskOpenUrl: (project, name) => invoke("task_open_url", { project, name }),
        openLink: (url) => invoke("open_link", { url }),
        note: (project, task) => invoke<string>("note", { project, task }),
        setNote: (project, task, text) => invoke("set_note", { project, task, text }),
        apiKeys: () => invoke<ApiKeyInfo[]>("api_keys"),
        setApiKey: (name, key) => invoke("set_api_key", { name, key }),
        deleteApiKey: (name) => invoke("delete_api_key", { name }),
        projectSecrets: (project) => invoke<string[]>("project_secrets", { project }),
        setProjectSecret: (project, name, value) =>
            invoke("set_project_secret", { project, name, value }),
        deleteProjectSecret: (project, name) => invoke("delete_project_secret", { project, name }),
        settings: () => invoke<Settings>("settings"),
        configProblems: () => invoke<string[]>("config_problems"),
        setSettings: (settings) => invoke("set_settings", { settings }),
        branchExample: (prefix) => invoke<string>("branch_example", { prefix }),
        notifySounds: () => invoke<string[]>("notify_sounds"),
        notifyTry: (sound) => invoke<void>("notify_try", { sound }),
        updateState: () => invoke<UpdateState>("update_state"),
        updateCheck: () => invoke<UpdateState>("update_check"),
        updateRestart: () => invoke("update_restart"),
        terminalConfig: () => invoke("terminal_config"),
        terminalConfigSave: (text) => invoke("terminal_config_save", { text }),
        customLayout: () => invoke("custom_layout"),
        customLayoutSave: (text) => invoke("custom_layout_save", { text }),
        stylesheet: () => invoke("stylesheet"),
        stylesheetSave: (text) => invoke("stylesheet_save", { text }),
        stylesheetAccept: (text) => invoke("stylesheet_accept", { text }),
        stylesheetOpen: () => invoke("stylesheet_open"),
        stylesheetLeftOut: (leftOut) => invoke("stylesheet_left_out", { leftOut }),
        sessionFork: (id, from, agent) =>
            invoke<Session>("session_fork", { id, from, agent: agent ?? null }),
        sessionForkInto: (id, project, task) =>
            invoke<Session>("session_fork_into", { id, project, task }),
        outsideSessions: (project, before) =>
            invoke<OutsideSessions>("outside_sessions", { project, before }),
        sessionTakeIn: (project, agent, id, task, changes) =>
            invoke<Session>("session_take_in", { project, agent, id, task, changes }),
        sessionSideQuestion: (id, earlier, question) =>
            invoke<SideAnswer>("session_side_question", { id, earlier, question }),
        sessionSideKeep: (id, side) => invoke<Session>("session_side_keep", { id, side }),
        sessionSideStop: (id) => invoke("session_side_stop", { id }),
        sessionNew: (project, task, { agent, role, ...how }) =>
            invoke<Session>("session_new", { project, task, agent, role: role ?? null, how }),
        sessionEvents: (id, waiting = false) =>
            invoke<SessionHistory>("session_events", { id, waiting }),
        sessionSend: (id, text, files, sessions, github, elements) =>
            invoke("session_send", { id, text, ...attached(files, sessions, github, elements) }),
        sessionReachable: (id) => invoke<Reachable[]>("session_reachable", { id }),
        projectReachable: (project) => invoke<Reachable[]>("project_reachable", { project }),
        projectGithubItems: (project, query) =>
            invoke<GitHubItems>("project_github_items", { project, query }),
        projectGithubRead: (project, numbers) =>
            invoke<GitHubItem[]>("project_github_read", { project, numbers }),
        sessionImagesKeep: (id, images) => invoke<string[]>("session_images_keep", { id, images }),
        sessionImage: (id, path) => invoke<string>("session_image", { id, path }),
        sessionImageOpen: (id, path) => invoke<void>("session_image_open", { id, path }),
        sessionWorktreeImage: (id, path) => invoke<string>("session_worktree_image", { id, path }),
        attachmentsRoot: () => invoke<string>("attachments_root"),
        sessionExport: (id, format, parts, path) =>
            invoke<void>("session_export", { id, format, parts, path }),
        sessionTellNow: (id, message) => invoke<void>("session_tell_now", { id, message }),
        sessionMessageNow: (id, text, files, sessions, github, elements) =>
            invoke("session_message_now", {
                id,
                text,
                ...attached(files, sessions, github, elements),
            }),
        sessionQueue: (id) => invoke<QueuedMessage[]>("session_queue", { id }),
        sessionEnqueue: (id, text, files, sessions, github, elements) =>
            invoke<QueuedMessage[]>("session_enqueue", {
                id,
                text,
                ...attached(files, sessions, github, elements),
            }),
        sessionQueueEdit: (id, message, text, files, sessions, github, elements) =>
            invoke<QueuedMessage[]>("session_queue_edit", {
                id,
                message,
                text,
                ...attached(files, sessions, github, elements),
            }),
        sessionQueueHold: (id, message) => invoke<boolean>("session_queue_hold", { id, message }),
        sessionQueueLetGo: (id, message) => invoke<void>("session_queue_let_go", { id, message }),
        sessionSendQueued: (id) => invoke("session_send_queued", { id }),
        sessionSendNow: (id, message) => invoke("session_send_now", { id, message }),
        sessionMarkRead: (id) => invoke("session_mark_read", { id }),
        sessionAllow: (id, requestId) => invoke("session_allow", { id, requestId }),
        sessionAnswer: (id, requestId, answers) =>
            invoke("session_answer", { id, requestId, answers }),
        configAnswer: (requestId, accepted) => invoke("config_answer", { requestId, accepted }),
        configAnswerSecret: (requestId, value) =>
            invoke("config_answer_secret", { requestId, value }),
        sessionDeny: (id, requestId, reason) => invoke("session_deny", { id, requestId, reason }),
        sessionInterrupt: (id) => invoke("session_interrupt", { id }),
        taskBackground: (project, name) => invoke("task_background", { project, name }),
        sessionStopBackground: (id, taskId) => invoke("session_stop_background", { id, taskId }),
        sessionSendToBackground: (id, toolUseId) =>
            invoke<boolean>("session_send_to_background", { id, toolUseId }),
        sessionBackgroundOutput: (id, taskId, from) =>
            invoke<BackgroundOutput | null>("session_background_output", { id, taskId, from }),
        slashCommands: (id) => invoke<SlashCommand[]>("slash_commands", { id }),
        sessionCommandAnswer: (id, requestId, answers) =>
            invoke("session_command_answer", { id, requestId, answers }),
        sessionSetAgent: (id, agent) => invoke<Session>("session_set_agent", { id, agent }),
        sessionConfigure: (id, settings) =>
            invoke<Session>("session_configure", { id, how: settings }),
        viewUrl: async (document) => addresses.view(await invoke<string>("view_put", { document })),
        viewRule: async (found) => {
            const told = await invoke<ViewAnswer>("view_rule", { found });
            return "check" in told ? { check: await addresses.view(told.check) } : told;
        },
        viewOpen: (document) => invoke("view_open", { document }),
        appUrl: async (id, toolUseId, document, csp) => {
            const shown = await invoke<AppShown>("app_put", { id, toolUseId, document, csp });
            return { ...shown, address: await addresses.app(shown.id) };
        },
        sessionAppCall: (id, toolUseId, tool, args) =>
            invoke<unknown>("session_app_call", { id, toolUseId, tool, arguments: args }),
        terminalOpen: (id, cols, rows) =>
            invoke<TerminalOpened>("terminal_open", { id, cols, rows }),
        terminalWrite: (id, data) => invoke("terminal_write", { id, data }),
        terminalResize: (id, cols, rows) => invoke("terminal_resize", { id, cols, rows }),
        browserSetup: () => invoke<BrowserSetup>("browser_setup"),
        browserInstall: () => invoke<BrowserSetup>("browser_install"),
        browserState: (taskId) => invoke<BrowserState>("browser_state", { taskId }),
        browserOpen: (taskId) => invoke<BrowserState>("browser_open", { taskId }),
        browserStop: (taskId) => invoke("browser_stop", { taskId }),
        browserShow: (taskId, tab, viewport) =>
            invoke<BrowserState>("browser_show", { taskId, tab, viewport }),
        browserHide: (taskId) => invoke("browser_hide", { taskId }),
        browserRaise: (taskId, tab) => invoke("browser_raise", { taskId, tab }),
        browserMouse: (taskId, input) => invoke("browser_mouse", { taskId, input }),
        browserKey: (taskId, input) => invoke("browser_key", { taskId, input }),
        browserText: (taskId, text) => invoke("browser_text", { taskId, text }),
        browserGo: (taskId, tab, go) => invoke("browser_go", { taskId, tab, go }),
        browserTabNew: (taskId, url) => invoke<string>("browser_tab_new", { taskId, url }),
        browserTabClose: (taskId, tab) => invoke("browser_tab_close", { taskId, tab }),
        browserDialog: (taskId, tab, accept, text) =>
            invoke("browser_dialog", { taskId, tab, accept, text }),
        browserConsole: (taskId, tab) => invoke<ConsoleLine[]>("browser_console", { taskId, tab }),
        browserPick: (taskId, sessionId) =>
            invoke<PickedElement | null>("browser_pick", { taskId, sessionId }),
        browserPickEnd: (taskId) => invoke("browser_pick_end", { taskId }),
        sessionElements: (id, numbers) =>
            invoke<PickedElement[]>("session_elements", { id, numbers }),
        deviceChoices: () => invoke<DeviceChoices>("device_choices"),
        deviceState: (taskId, platform) =>
            invoke<DeviceState>("device_state", { taskId, platform }),
        deviceOpen: (taskId, platform) => invoke<DeviceState>("device_open", { taskId, platform }),
        deviceStop: (taskId, platform) => invoke("device_stop", { taskId, platform }),
        deviceShow: (taskId, viewport) => invoke("device_show", { taskId, viewport }),
        deviceHide: (taskId) => invoke("device_hide", { taskId }),
        deviceTouch: (taskId, input) => invoke("device_touch", { taskId, input }),
        deviceKey: (taskId, input) => invoke("device_key", { taskId, input }),
        deviceText: (taskId, text) => invoke("device_text", { taskId, text }),
        deviceWheel: (taskId, input) => invoke("device_wheel", { taskId, input }),
        browserSites: () => invoke<BrowserSite[]>("browser_sites"),
        browserSiteAdd: (host, allowed, projectId, taskId) =>
            invoke<BrowserSite>("browser_site_add", { host, allowed, projectId, taskId }),
        browserSiteRemove: (id) => invoke("browser_site_remove", { id }),
        browserSiteAnswer: (sessionId, requestId, choice) =>
            invoke("browser_site_answer", { sessionId, requestId, choice }),
        claudeTerminalOpen: (id, command, cols, rows) =>
            invoke<TerminalOpened>("claude_terminal_open", { id, command, cols, rows }),
        claudeTerminalWrite: (id, data) => invoke("claude_terminal_write", { id, data }),
        claudeTerminalResize: (id, cols, rows) =>
            invoke("claude_terminal_resize", { id, cols, rows }),
        claudeTerminalClose: (id) => invoke("claude_terminal_close", { id }),
        helperTerminalOpen: (id, cols, rows) =>
            invoke<TerminalOpened>("helper_terminal_open", { id, cols, rows }),
        statusLine: (id) => invoke<string | null>("status_line", { id }),
        accountUsages: () => invoke<UsageOfAccount[]>("account_usages"),
        sessionUsageRefresh: (id) => invoke<UsageAsk>("session_usage_refresh", { id }),
        sessionRemoteControl: (id, on) => invoke("session_remote_control", { id, on }),
        sessionContinueAtReset: (id) => invoke<number>("session_continue_at_reset", { id }),
        sessionContinueCancel: (id) => invoke("session_continue_cancel", { id }),
        sessionGoOn: (id) => invoke("session_go_on", { id }),
        sessionRename: (id, title) => invoke<Session>("session_rename", { id, title }),
        sessionSetParent: (id, parent) => invoke<Session>("session_set_parent", { id, parent }),
        roles: () => invoke<RoleInfo[]>("roles"),
        sessionSetRole: (id, role) => invoke<Session>("session_set_role", { id, role }),
        sessionMark: (id, colour, label) => invoke<Session>("session_mark", { id, colour, label }),
        sessionClose: (id, withWorkers) => invoke<number[]>("session_close", { id, withWorkers }),
        sessionDescendants: (id, closed) =>
            invoke<Descendant[]>("session_descendants", { id, closed }),
        sessionDelete: (id) => invoke("session_delete", { id }),
        sessionsSearch: (query) => invoke<SearchHit[]>("sessions_search", { query }),
        find: (words) => invoke<Found[]>("find", { words }),
        sessionsClosed: (project, task) => invoke<Session[]>("sessions_closed", { project, task }),
        sessionReopen: (id) => invoke<Session>("session_reopen", { id }),
        linksWaiting: () => invoke<LinkOpened[]>("links_waiting"),
        dictationAvailable: () => invoke<boolean>("dictation_available"),
        dictationLanguages: () => invoke<string[]>("dictation_languages"),
        dictationStart: () => invoke("dictation_start"),
        dictationStop: () => invoke("dictation_stop"),
        sessionWindowOpen: (id, draft) => invoke<boolean>("session_window_open", { id, draft }),
        sessionWindowForward: (id) => invoke<boolean>("session_window_forward", { id }),
        sessionWindowDraft: (id) => invoke<Draft | null>("session_window_draft", { id }),
        sessionWindowDock: (id, draft, open) => invoke("session_window_dock", { id, draft, open }),
        sessionShow: (id) => invoke("session_show", { id }),
        sessionWindows: () => invoke<number[]>("session_windows"),
        remoteStatus: () => invoke<RemoteStatus>("remote_status"),
        pairingStart: () => invoke<PairingStart>("pairing_start"),
        pairingDevices: () => invoke<PairedDevice[]>("pairing_devices"),
        pairingRevoke: (id) => invoke<PairedDevice[]>("pairing_revoke", { id }),
        phoneStatus: () => invoke<PhoneStatus>("phone_status"),
        phonePairingStart: () => invoke<PhonePairingStart>("phone_pairing_start"),
        phonePairingAnswer: (id, yes) => invoke<string | null>("phone_pairing_answer", { id, yes }),
        phonePairingEnd: (id) => invoke("phone_pairing_end", { id }),
    };
}

/** What the app's own window does through Tauri rather than a command. */
const shell: Pick<Api, ShellPart> = {
    pickFiles: async () => {
        const chosen = await open({ multiple: true, title: "Point the agent at files" });
        return chosen ?? [];
    },
    onFilesDropped: (listener) =>
        getCurrentWebview().onDragDropEvent((event) => {
            if (event.payload.type === "drop") {
                listener(event.payload.paths);
            }
        }),
    pickFolder: () => open({ directory: true, multiple: false, title: "Add a repository" }),
    pickSavePath: (name, format) =>
        save({
            title: "Export the conversation",
            defaultPath: name,
            filters: [SAVE_FILTERS[format]],
        }),
    version: () => getVersion(),
    onUpdateState: (listener) =>
        listen<UpdateState>("update-state", (event) => listener(event.payload)),
    onHookOutput: (listener) =>
        listen<HookOutput>("hook-output", (event) => listener(event.payload)),
    onTerminalOutput: (listener) =>
        listen<TerminalOutput>("terminal-output", (event) => listener(event.payload)),
    onBrowserEvent: (listener) =>
        listen<BrowserEvent>("browser-event", (event) => listener(event.payload)),
    onDeviceEvent: (listener) =>
        listen<DeviceEvent>("device-event", (event) => listener(event.payload)),
    onClaudeTerminalOutput: (listener) =>
        listen<TerminalOutput>("claude-terminal-output", (event) => listener(event.payload)),
    onSessionEvent: (listener) =>
        listen<SessionEvent>("session-event", (event) => listener(event.payload)),
    onNoticeOpened: (listener) => listenHere<number>("notice-opened", listener),
    // Sent to the main window alone, which opens what a link names.
    onLinkWaiting: (listener) => listenHere<null>("link-waiting", () => listener()),
    // Sent to the window that started the run alone.
    onDictation: (listener) => listenHere<DictationEvent>("dictation", listener),
    // Sent to the window that started the pairing alone.
    onPhonePairing: (listener) => listenHere<PhonePairingEvent>("phone-pairing", listener),
    onEventsLagged: (listener) => listen("session-events-lagged", () => listener()),
    onMenu: (listener) => listenHere<string>("menu", listener),
    onSessionWindowClosed: (listener) =>
        listenHere<WindowClosed>("session-window-closed", listener),
    onWindowCloseAsked: (listener) => listenHere<null>("window-close-asked", () => listener()),
    configurationSaved: () => emit("configuration-saved"),
    onConfigurationSaved: (listener) => listen("configuration-saved", () => listener()),
};

/** The real app: commands and events of the Tauri shell in crates/app. */
export const tauriApi: Api = { ...commandsOver(invoke), ...shell };

/**
 * Listens for an event the app sends to this window alone (`emit_to`): a notice clicked for a
 * session it shows, the menu, a link waiting, a session window's coming and going, what voice
 * input started here heard, how a pairing of the phone app started here goes. The global `listen`
 * would hear what is sent to every other window too, as it listens to any target.
 */
function listenHere<T>(event: string, listener: (payload: T) => void) {
    return getCurrentWebviewWindow().listen<T>(event, (heard) => listener(heard.payload));
}
