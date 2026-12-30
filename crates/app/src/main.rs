//! The Swarmed desktop app: a thin Tauri shell over `swarmed-core`.
#![allow(
    clippy::multiple_crate_versions,
    reason = "Tauri's dependency tree carries the duplicates; nothing of ours adds one"
)]
// Without this a release build on Windows opens a console window next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
#[cfg(target_os = "macos")]
mod glyph;
mod inbox;
mod keys;
mod links;
mod menu;
mod navigation;
mod notify;
#[cfg(target_os = "macos")]
mod tray;
mod update;
mod webkit;
mod windows;

use std::borrow::Cow;
use std::io::Write;
use std::process::ExitCode;
use std::sync::{Arc, Weak};

use swarmed_core::agent::{Auth, FakeBackend};
use swarmed_core::{
    BrowserEvent, Core, DeviceEvent, DocumentPolicy, NO_CONNECTIONS, Paths, SessionEvent,
    TOOL_SERVER_ARG, TerminalOutput, VIEW_POLICY, follow_agent_upkeep, follow_browsers,
    follow_devices, follow_others, follow_pulls, follow_put_away, follow_resets, follow_schedules,
    follow_watches, serve_tools,
};
use swarmed_serve::{Assets, follow_remote};
use tauri::http::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use tauri::http::{HeaderName, HeaderValue, Response, StatusCode};
use tauri::webview::{PermissionKind, PermissionResponse};
use tauri::{AppHandle, AssetResolver, Builder, Emitter, Manager, Runtime};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;

/// The event every session event is emitted as.
const SESSION_EVENT: &str = "session-event";
/// Emitted when the UI fell too far behind to be sent every event and must reload history.
const SESSION_EVENTS_LAGGED: &str = "session-events-lagged";
/// The event every piece of terminal output is emitted as.
const TERMINAL_OUTPUT: &str = "terminal-output";
/// The event every piece of a Claude Code that a session opened prints is emitted as.
const CLAUDE_TERMINAL_OUTPUT: &str = "claude-terminal-output";
/// What the tasks' browsers show: pictures of the tab in the pane, its tabs, what it logged.
const BROWSER_EVENT: &str = "browser-event";

/// The event the Device panes' pictures, and agents' asks to show them, go to the window as.
const DEVICE_EVENT: &str = "device-event";
/// The label of the app's main window. Sessions popped out of it have windows of their own
/// (`windows.rs`).
const MAIN_WINDOW: &str = "main";
/// The event that tells the UI which session a clicked notification was about.
const NOTICE_OPENED: &str = "notice-opened";
/// The argument that has the app check its notifications and say what it found, with no window:
/// `notify-check quiet` sends a quiet notice, `notify-check Glass` one with that sound.
const NOTIFY_CHECK_ARG: &str = "notify-check";
/// The scheme frames load an agent's HTML from, `swarmed-view://localhost/<id>`, and an MCP
/// server's app, `swarmed-view://app-<id>/`.
const VIEW_SCHEME: &str = "swarmed-view";

/// `SWARMED_FAKE_AGENT` swaps Claude for the scripted agent, to work on the UI without tokens.
fn open_core() -> swarmed_core::Result<Core> {
    let mut core = core_on(Paths::from_env()?)?;
    // The window outlives every turn, so a task a session starts is set up here.
    core.set_stays();
    Ok(core)
}

/// The core on the user's agents, or on the scripted one for `SWARMED_FAKE_AGENT`.
fn core_on(paths: Paths) -> swarmed_core::Result<Core> {
    if std::env::var_os("SWARMED_FAKE_AGENT").is_some() {
        return Core::with_backend(paths, Arc::new(FakeBackend::default()));
    }
    let mut core = Core::open(paths)?;
    // An agent starts this same executable to reach Swarmed's own tools. The window listens for
    // what the user dictates through the recogniser's program beside it (`dictation.rs`).
    if let Ok(executable) = std::env::current_exe() {
        core.set_dictation_beside(&executable);
        core.set_tool_server(executable);
    }
    Ok(core)
}

/// Tells the user, through the system, about an event worth it, unless they are looking at
/// one of Swarmed's windows already. A notification that cannot be shown is not an error: the
/// app shows the same.
fn notify<R: Runtime>(app: &AppHandle<R>, core: &Core, event: &SessionEvent) {
    let Ok(Some(notice)) = core.notice_for(event) else {
        return;
    };
    let looking = windows::any_looked_at(app);
    notify::trace(&format!("{}: looking={looking}", notice.title));
    if looking {
        return;
    }
    let app = app.clone();
    notify::show(
        &notice,
        Box::new(move |session| open_session(&app, session)),
    );
}

/// Brings forward the window that shows the session a notification was about, its own if it
/// has one, else the main window, and tells that window alone which session it was.
fn open_session<R: Runtime>(app: &AppHandle<R>, session: i64) {
    if let Some(window) = windows::showing(app, session) {
        windows::bring_forward(&window);
        app.emit_to(window.label(), NOTICE_OPENED, session).ok();
    }
}

/// Shows Swarmed's main window again, wherever it was put: hidden, or in the Dock.
fn bring_forward<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        windows::bring_forward(&window);
    }
}

/// Hides Swarmed's main window without ending anything but its dictation and the pairing of a phone
/// app: neither the microphone is left on nor a code left valid behind a window the user put away.
fn put_away<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        window.hide().ok();
    }
    if let Some(core) = app.try_state::<Arc<Core>>() {
        core.dictate_stop_for(MAIN_WINDOW);
        core.phone_pairing_window_gone(MAIN_WINDOW);
    }
}

/// Refuses every webview the microphone, the camera and the screen, which `wry` grants without
/// asking where no answer is set. Dictation listens in a program of its own
/// (`dictation.rs`), never through a webview; and once the app may use the microphone, an
/// agent's view or an MCP app could otherwise reach it.
fn media_refused<R: Runtime>(
    _webview: tauri::Webview<R>,
    kind: PermissionKind,
) -> PermissionResponse {
    match kind {
        PermissionKind::Microphone | PermissionKind::Camera | PermissionKind::DisplayCapture => {
            PermissionResponse::Deny
        }
        _ => PermissionResponse::Default,
    }
}

/// Passes every session event on to the UI until the core goes away, notifies the user of the
/// ones worth it, and has the Dock's count and the menu bar's icon read again for those that
/// could change them (`inbox.rs`).
async fn forward_events<R: Runtime>(
    mut bus: Receiver<SessionEvent>,
    app: AppHandle<R>,
    core: Arc<Core>,
) {
    loop {
        // An emit only fails when there is no window to receive it, which is not an error here.
        match bus.recv().await {
            Ok(event) => {
                notify(&app, &core, &event);
                inbox::heard(&app, &event);
                app.emit(SESSION_EVENT, event).ok()
            }
            Err(RecvError::Lagged(_)) => app.emit(SESSION_EVENTS_LAGGED, ()).ok(),
            Err(RecvError::Closed) => return,
        };
    }
}

/// Passes on what the sessions' terminals print, as `event`. Output a slow window missed is
/// not replayed: reopening the terminal redraws it from what the core kept.
async fn forward_terminals<R: Runtime>(
    mut bus: Receiver<TerminalOutput>,
    app: AppHandle<R>,
    event: &'static str,
) {
    loop {
        match bus.recv().await {
            Ok(output) => app.emit(event, output).ok(),
            Err(RecvError::Lagged(_)) => None,
            Err(RecvError::Closed) => return,
        };
    }
}

/// Passes on what the tasks' browsers show. Pictures a slow window missed are not sent again:
/// the next one draws the whole page.
async fn forward_browsers<R: Runtime>(mut bus: Receiver<BrowserEvent>, app: AppHandle<R>) {
    loop {
        match bus.recv().await {
            Ok(event) => app.emit(BROWSER_EVENT, event).ok(),
            Err(RecvError::Lagged(_)) => None,
            Err(RecvError::Closed) => return,
        };
    }
}

/// Passes on what the Device panes say (pictures, agents' asks to show them, links lost, panes
/// hidden), from now on. Pictures a slow window missed are not sent again: the next one draws
/// the whole screen.
fn forward_devices<R: Runtime>(bus: Receiver<DeviceEvent>, app: AppHandle<R>) {
    drop(tauri::async_runtime::spawn(devices_forwarded(bus, app)));
}

async fn devices_forwarded<R: Runtime>(mut bus: Receiver<DeviceEvent>, app: AppHandle<R>) {
    loop {
        match bus.recv().await {
            Ok(event) => app.emit(DEVICE_EVENT, event).ok(),
            Err(RecvError::Lagged(_)) => None,
            Err(RecvError::Closed) => return,
        };
    }
}

/// Serves Swarmed to a browser on another device while the user has remote access on. Only
/// the first Swarmed on the data does (`follow_remote`).
fn serve_remote<R: Runtime>(core: Weak<Core>, app: &AppHandle<R>) {
    let files = Arc::new(UiFiles(app.asset_resolver()));
    drop(tauri::async_runtime::spawn(follow_remote(core, files)));
}

/// The UI's files as the window has them, for a browser on another device (`swarmed-serve`).
struct UiFiles<R: Runtime>(AssetResolver<R>);

impl<R: Runtime> Assets for UiFiles<R> {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        let asset = self.0.get(path.to_owned())?;
        Some((asset.bytes, asset.mime_type))
    }
}

/// What the host of an app's address starts with: `swarmed-view://app-<id>/`. Each app is
/// served from a host of its own, so that no app shares an origin with another or a view.
const APP_HOST: &str = "app-";

/// The header that says what anything in a document may connect to.
const CONNECTION_ALLOWLIST: HeaderName = HeaderName::from_static("connection-allowlist");

/// `connections` as that header. One that cannot be sent lets nothing through, rather than have
/// the document go out without a list, or not at all.
fn allowlist(connections: &str) -> HeaderValue {
    HeaderValue::from_str(connections).unwrap_or_else(|_| HeaderValue::from_static(NO_CONNECTIONS))
}

/// Answers a frame asking for a document: an app an MCP server attached to a tool call, by
/// the id in `host` (`app-<id>`), else an agent's view, by the id in `path`.
///
/// The document comes from an agent or a server. It is served from this scheme's own origin,
/// under a policy of its own instead of the app's: a view under [`VIEW_POLICY`], an app under
/// the one the core built from what its server declared. With it goes the list of what it may
/// connect to, as from every door for such documents, whether or not this web view heeds that.
///
/// Tauri counts this scheme as the app's own and checks Swarmed's commands against no
/// capability for it. A frame cannot call one only because the window's invoke key is given to
/// the main frame alone, the frame is sandboxed, and its policy lets it send no request.
fn view_response(core: &Core, host: &str, path: &str) -> Response<Cow<'static, [u8]>> {
    let found = match host.strip_prefix(APP_HOST) {
        // An app is one document at its root: nothing else is served from its host.
        Some(app) => (path.trim_start_matches('/').is_empty())
            .then(|| core.app_document(app))
            .flatten(),
        None => core
            .view(path.trim_start_matches('/'))
            .map(|document| (document, DocumentPolicy::of_view())),
    };
    // A policy that cannot be sent as a header serves nothing.
    let sent = found.and_then(|(document, sent)| {
        let policy = HeaderValue::from_str(&sent).ok()?;
        Some((document, policy, allowlist(sent.connections())))
    });
    let (status, body, policy, connections) = match sent {
        Some((document, policy, connections)) => (StatusCode::OK, document, policy, connections),
        None => (
            StatusCode::NOT_FOUND,
            String::new(),
            HeaderValue::from_static(VIEW_POLICY),
            allowlist(NO_CONNECTIONS),
        ),
    };
    let mut response = Response::new(Cow::Owned(body.into_bytes()));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    let html = HeaderValue::from_static("text/html; charset=utf-8");
    headers.insert(CONTENT_TYPE, html);
    headers.insert(CONTENT_SECURITY_POLICY, policy);
    headers.insert(CONNECTION_ALLOWLIST, connections);
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

/// Gives a Tauri app the core, the guard on where its windows may go, what keeps views off the
/// network in them, what the session windows hand each other, the links waiting for the window,
/// and the scheme agents' views are served from.
fn with_state<R: Runtime>(builder: Builder<R>, core: Arc<Core>) -> Builder<R> {
    builder
        .plugin(navigation::guard())
        .plugin(webkit::switches())
        .manage(Arc::clone(&core))
        .manage(inbox::InboxPoke::default())
        .manage(update::Updates::default())
        .manage(windows::SessionWindows::default())
        .manage(links::WaitingLinks::default())
        .on_window_event(windows::window_event)
        .on_permission_request(media_refused)
        .register_uri_scheme_protocol(VIEW_SCHEME, move |_context, request| {
            let uri = request.uri();
            view_response(&core, uri.host().unwrap_or_default(), uri.path())
        })
}

/// Gives a Tauri app the core and the commands that reach it. Generic over the runtime, so the
/// tests can drive the same commands without a window.
///
/// The commands are listed several to a line, and left that way: one to a line, the list alone
/// is longer than a function may be.
#[rustfmt::skip]
fn with_core<R: Runtime>(builder: Builder<R>, core: Arc<Core>) -> Builder<R> {
    with_state(builder, core).invoke_handler(tauri::generate_handler![
        commands::agents, commands::usage, commands::cleanup, commands::cleanup_clean,
        commands::cleanup_run, commands::costs, commands::analytics,
        commands::effort_default, commands::mcp_servers, commands::mcp_save,
        commands::mcp_remove, commands::builtin_mcp_servers, commands::builtin_mcp_check,
        commands::builtin_mcp_install, commands::builtin_mcp_turn_on, commands::builtin_mcp_turn_off,
        commands::builtin_mcp_remove_registration, commands::builtin_mcp_restart_sessions,
        commands::builtin_mcp_open, commands::builtin_mcp_trash_old,
        commands::agent_setups, commands::agent_install,
        commands::agent_configure, commands::agent_default_model, commands::agent_models_refresh,
        commands::claude_models_refresh, commands::openrouter_models,
        commands::overview, commands::project_add, commands::group_add, commands::project_remove,
        commands::project_move, commands::task_move, commands::session_move,
        commands::cloud_task_move, commands::project_pin, commands::task_pin, commands::session_pin, commands::project_mute, commands::notify_sounds, commands::notify_try,
        commands::task_highlight, commands::session_highlight, commands::session_snooze,
        commands::branch_choices, commands::task_name_for, commands::task_new,
        commands::task_start, commands::task_setup, commands::task_setup_stop,
        commands::task_start_anyway, commands::task_setup_log,
        commands::environments, commands::templates, commands::template_save,
        commands::template_move, commands::template_remove, commands::actions, commands::action_save,
        commands::action_remove, commands::action_move, commands::action_run, commands::action_run_stop,
        commands::action_run_output, commands::session_mark, commands::config_answer,
        commands::config_answer_secret,
        commands::schedules, commands::schedule_add, commands::schedule_edit,
        commands::schedule_pause, commands::schedule_remove, commands::schedule_run_now,
        commands::watches, commands::watch_add, commands::watch_edit, commands::watch_pause,
        commands::watch_remove,
        commands::skills, commands::skill_body, commands::skill_save, commands::skill_remove,
        commands::memories, commands::memory, commands::memory_open,
        commands::skill_share, commands::stack_start, commands::stack_stop, commands::stack_log,
        commands::cloud_delegate,
            commands::cloud_delegate_conversation, commands::cloud_tasks, commands::cloud_task_forget,
        commands::cloud_task_open, commands::cloud_task_diff, commands::cloud_task_apply,
        commands::environment_save, commands::environment_remove, commands::environment_default,
        commands::environment_set_default, commands::accounts, commands::account_add,
        commands::account_remove, commands::account_default, commands::account_set_default,
        commands::snapshots,
        commands::snapshot_save, commands::snapshot_remove, commands::task_remove,
        commands::task_done, commands::task_descendants_elsewhere, commands::task_undone,
        commands::task_open_editor, commands::task_open_terminal, commands::task_files,
        commands::task_file, commands::task_open_file, commands::task_open_url, commands::open_link, commands::links_waiting,
        commands::task_unpublished, commands::task_commit, commands::task_commit_message, commands::task_pull_message,
        commands::task_push, commands::task_hook_runs, commands::task_hook_stop, commands::task_switch, commands::task_pull_draft, commands::task_pull_create,
        commands::task_pull, commands::task_pull_failure, commands::task_pull_check_summaries,
        commands::task_pull_open, commands::task_pull_fixes, commands::task_pull_resume,
        commands::project_merge_rules, commands::task_pull_merge, commands::task_pull_auto_merge_off,
        commands::task_pull_reviewers, commands::task_pull_ask_review, commands::task_pull_link_siblings,
        commands::project_issues, commands::project_issue, commands::task_issue,
        commands::project_issue_source, commands::project_issue_source_set, commands::tracker_sign_ins,
        commands::tracker_sign_in_start, commands::tracker_sign_in_finish, commands::tracker_sign_out, commands::jira_sites,
        commands::project_review_list, commands::project_review_pull, commands::project_review_head,
        commands::project_review_send, commands::project_review_reply,
        commands::project_review_viewed, commands::project_review_work,
        commands::project_review_guide, commands::project_review_guide_write,
        commands::task_changes, commands::task_diff, commands::task_line_authors, commands::task_change_version,
        commands::task_change_open, commands::session_turns, commands::session_turn_changes,
        commands::session_turn_diff, commands::session_turn_version, commands::session_turn_open,
        commands::session_rewind_check, commands::session_rewind, commands::session_files_put_back,
        commands::note, commands::set_note, commands::api_keys, commands::set_api_key,
        commands::delete_api_key, commands::project_secrets, commands::set_project_secret,
        commands::delete_project_secret, commands::settings, commands::config_problems,
        commands::set_settings, commands::branch_example, commands::custom_layout, commands::custom_layout_save, commands::stylesheet, commands::stylesheet_save, commands::stylesheet_accept, commands::stylesheet_open, commands::stylesheet_left_out, commands::terminal_config, commands::terminal_config_save, commands::session_new, commands::session_events, commands::session_reachable, commands::project_reachable, commands::project_github_items, commands::project_github_read,
        commands::session_send, commands::session_images_keep, commands::session_image,
        commands::session_worktree_image, commands::session_image_open, commands::attachments_root, commands::session_export,
        commands::session_mark_read, commands::session_queue,
        commands::session_enqueue, commands::session_queue_edit, commands::session_queue_hold,
        commands::session_queue_let_go, commands::session_send_queued,
        commands::session_send_now, commands::session_message_now, commands::session_tell_now,
        commands::session_allow, commands::session_answer, commands::session_command_answer, commands::session_deny, commands::session_interrupt,
        commands::session_stop_background, commands::session_send_to_background,
        commands::task_background, commands::session_background_output,
        commands::session_configure, commands::slash_commands,
        commands::view_put, commands::view_rule, commands::view_open, commands::app_put, commands::session_app_call,
        commands::terminal_open,
        commands::terminal_write, commands::terminal_resize, commands::claude_terminal_open,
        commands::claude_terminal_write, commands::claude_terminal_resize,
        commands::claude_terminal_close, commands::helper_terminal_open,
        commands::status_line, commands::account_usages, commands::session_usage_refresh, commands::session_rename, commands::session_set_parent, commands::roles, commands::session_set_role, commands::session_close, commands::session_descendants, commands::session_delete,
        commands::session_remote_control, commands::session_continue_at_reset,
        commands::session_continue_cancel, commands::session_go_on, commands::sessions_search,
        commands::find, commands::sessions_closed, commands::session_reopen,
        commands::session_fork, commands::session_fork_into, commands::session_set_agent,
        commands::outside_sessions, commands::session_take_in,
        commands::session_side_question, commands::session_side_keep,
        commands::session_side_stop, commands::update_state, commands::update_check,
        commands::update_restart, commands::browser_setup, commands::browser_install,
        commands::browser_state, commands::browser_open, commands::browser_stop,
        commands::browser_show, commands::browser_hide, commands::browser_raise,
        commands::browser_mouse, commands::browser_key, commands::browser_text,
        commands::browser_go, commands::browser_tab_new, commands::browser_tab_close,
        commands::browser_dialog, commands::browser_console, commands::browser_sites,
        commands::browser_site_add, commands::browser_site_remove, commands::browser_site_answer,
        commands::browser_pick, commands::browser_pick_end, commands::session_elements,
        commands::device_choices, commands::device_state, commands::device_open, commands::device_show, commands::device_hide, commands::device_touch, commands::device_key, commands::device_text, commands::device_wheel,
        commands::device_stop, commands::session_window_open, commands::session_window_forward,
        commands::session_window_draft, commands::session_window_dock, commands::session_show,
        commands::session_windows, commands::dictation_available, commands::dictation_languages,
        commands::dictation_start, commands::dictation_stop, commands::remote_status,
        commands::pairing_start, commands::pairing_devices, commands::pairing_revoke, commands::phone_status, commands::phone_pairing_start, commands::phone_pairing_answer, commands::phone_pairing_end,
    ])
}

/// Answers the arguments that make this executable something other than the app. What it then
/// exits with is returned, and there is no window to open.
fn served_without_window() -> Option<ExitCode> {
    match std::env::args().nth(1).as_deref() {
        // Started by an agent as Swarmed's tool server, or by its git as a hook: answer it.
        Some(TOOL_SERVER_ARG) => {
            let served = serve_tools(std::io::stdin().lock(), std::io::stdout().lock());
            Some(served.unwrap_or_else(|e| panic!("the tool server stopped: {e}")))
        }
        // The word after it, if any, says how loud the notice it sends is.
        Some(NOTIFY_CHECK_ARG) => {
            let sample = notify::sample(std::env::args().nth(2).as_deref());
            let found = tauri::async_runtime::block_on(notify::check(&sample));
            writeln!(std::io::stdout(), "{found}").unwrap_or_default();
            Some(ExitCode::SUCCESS)
        }
        _ => None,
    }
}

/// Serves Swarmed's tools for reaching other sessions to the agents this app starts, saying on
/// stderr if it cannot.
fn serve_session_tools(core: &Arc<Core>) {
    if let Err(error) = tauri::async_runtime::block_on(async { core.serve_session_tools() }) {
        writeln!(
            std::io::stderr().lock(),
            "Could not start session tools: {error}"
        )
        .ok();
    }
}

fn main() -> ExitCode {
    served_without_window().unwrap_or_else(|| {
        run_app();
        ExitCode::SUCCESS
    })
}

/// Runs the app until it quits.
fn run_app() {
    // Asked first, while the user is surely still holding it as they start Swarmed.
    let option_held = keys::option_held();
    // Started from the Finder or the Dock, the app has the system's bare `PATH`: ask the
    // user's shell for theirs before anything is looked up or started.
    if !tauri::is_dev() {
        swarmed_core::learn_shell_path();
    }
    let core = open_core().unwrap_or_else(|e| panic!("could not open Swarmed's data: {e}"));
    // No agent runs yet: a session that still counts as busy was left so by a Swarmed that
    // ended in the middle of its turn, and would never be anything else. Unless another
    // Swarmed runs beside this one, which the core knows.
    core.arrive().ok();
    // Held as Swarmed starts, ⌥ leaves the user's stylesheet out until it quits: the way back
    // to a window whose stylesheet hides the switch that turns it off.
    if option_held {
        core.set_stylesheet_left_out(true).ok();
    }
    let core = Arc::new(core);
    // Bind before any restored session starts and is given its helper environment.
    serve_session_tools(&core);
    let leaving = Arc::clone(&core);
    let noticing = Arc::clone(&core);
    let resuming = Arc::clone(&core);
    // Said in the locks of the agents it starts from here on, before anything is spawned that
    // could start one, as `arrive` says it shows notices.
    let following = follow_others(Arc::clone(&core));
    let resetting = Arc::downgrade(&core);
    let scheduling = Arc::downgrade(&core);
    let watching = Arc::downgrade(&core);
    let pulling = Arc::downgrade(&core);
    let tidying = Arc::downgrade(&core);
    let updating = Arc::downgrade(&core);
    let browsing = Arc::downgrade(&core);
    let devicing = Arc::downgrade(&core);
    let serving = Arc::downgrade(&core);
    let inboxing = Arc::downgrade(&core);
    let bus = core.subscribe();
    let terminals = core.subscribe_terminals();
    let claude_terminals = core.subscribe_claude_terminals();
    let browsers = core.subscribe_browsers();
    let devices = core.subscribe_devices();
    // The dialog plugin is the native folder picker, for adding a repository, and the save
    // dialog, for where an exported conversation goes; the updater fetches and checks new
    // versions (`update.rs`).
    let plugins = Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build());
    with_core(plugins, core)
        .setup(move |app| {
            drop(tauri::async_runtime::spawn(forward_events(
                bus,
                app.handle().clone(),
                noticing,
            )));
            // What the command line or another Swarmed on the same data writes reaches the
            // window as if this core had written it, and is noticed within a second.
            drop(tauri::async_runtime::spawn(following));
            // The Dock's count, and the menu bar's icon where the user chose it, follow what
            // waits and what runs.
            drop(tauri::async_runtime::spawn(inbox::follow(
                app.handle().clone(),
                inboxing,
            )));
            // Sessions a usage limit stopped go on on another account at once, or by themselves
            // when it resets, where the user asked for that. Only the first Swarmed on the data
            // does either.
            drop(tauri::async_runtime::spawn(follow_resets(resetting)));
            // Schedules send their prompts at their times. Only the first Swarmed on the data
            // sends them.
            drop(tauri::async_runtime::spawn(follow_schedules(scheduling)));
            // Watches start their prompts for what appears on GitHub. Only the first Swarmed on
            // the data asks the user's `gh`, every few minutes.
            drop(tauri::async_runtime::spawn(follow_watches(watching)));
            // The pull requests of tasks are followed, and what changed on them is said once.
            // Only the first Swarmed on the data asks GitHub.
            drop(tauri::async_runtime::spawn(follow_pulls(pulling)));
            // Finished tasks are put away by themselves, where the user's settings say so. Only
            // the first Swarmed on the data does this.
            drop(tauri::async_runtime::spawn(follow_put_away(tidying)));
            // The agents' programs and models are kept up to date, unless the user turned that off.
            // Only the first Swarmed on the data does this.
            drop(tauri::async_runtime::spawn(follow_agent_upkeep(updating)));
            // The tasks' browsers that sat unused are stopped. Only the first Swarmed on the data
            // does this.
            drop(tauri::async_runtime::spawn(follow_browsers(browsing)));
            // The tasks' devices that sat unused, or whose task is gone, are stopped: only the
            // first Swarmed on the data does this. Every Swarmed starts its sessions again for a
            // device made or moved elsewhere.
            drop(tauri::async_runtime::spawn(follow_devices(devicing)));
            drop(tauri::async_runtime::spawn(forward_browsers(
                browsers,
                app.handle().clone(),
            )));
            forward_devices(devices, app.handle().clone());
            serve_remote(serving, app.handle());
            // Sessions that had Remote Control on can be reached from claude.ai again, without
            // anyone writing to them here first. Only the first Swarmed on the data does this.
            drop(tauri::async_runtime::spawn(async move {
                resuming.remote_controls_resume(&Auth::default()).ok();
            }));
            // New versions, looked for by themselves only if the user wants that.
            update::watch(app.handle().clone());
            // Asked once, by the system; from then on its settings hold the answer.
            notify::ask_permission();
            // In place of the default menu bar, whose About is the system's bare panel.
            if cfg!(target_os = "macos") {
                app.set_menu(menu::build(app.handle())?)?;
                app.on_menu_event(|app, event| menu::chosen(app, &event));
            }
            let outputs = [
                (terminals, TERMINAL_OUTPUT),
                (claude_terminals, CLAUDE_TERMINAL_OUTPUT),
            ];
            for (output, event) in outputs {
                let forwarding = forward_terminals(output, app.handle().clone(), event);
                drop(tauri::async_runtime::spawn(forwarding));
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| panic!("could not start Swarmed: {e}"))
        .run(move |app, event| match event {
            // What the tasks' `start` commands left running goes with Swarmed: nothing it
            // started is to carry on unseen.
            // A new version that is ready goes in now, as Swarmed goes. Agents it started may
            // still be on their way out: they run on from the files they were started from.
            tauri::RunEvent::Exit => {
                tauri::async_runtime::block_on(leaving.leave());
                update::install_ready(app);
            }
            // Closing the main window puts Swarmed away, as it does for most apps on a Mac: the
            // sessions carry on and tell the user when they need them. Quitting is ⌘Q. A
            // session's own window closes (`windows.rs`).
            tauri::RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::CloseRequested { api, .. },
                ..
            } if cfg!(target_os = "macos") && label == MAIN_WINDOW => {
                api.prevent_close();
                put_away(app);
            }
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => bring_forward(app),
            // A link opened with Swarmed, from anywhere: only macOS hands one over (`links.rs`).
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Opened { urls } => links::opened(app, urls),
            _ => {}
        });
}

#[cfg(test)]
mod tests;
