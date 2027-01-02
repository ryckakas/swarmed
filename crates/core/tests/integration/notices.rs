//! Which notices are told, and how loudly (`notices.rs`, `muting.rs`): each kind at the level
//! the user chose for it, with the sound they chose, none with notifications off, and none of a
//! muted repository, whose sessions still wait in the inbox and count on the Dock.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;
use swarmed_core::agent::{AgentEvent, Auth, Supervision};
use swarmed_core::{
    Attached, CHATS, Core, Error, InboxKind, Loudness, NewSchedule, NewTaskOptions, NewWatch,
    NoticeKind, NotifyLevel, PausedKind, PullChange, ScheduleRule, ScheduleTarget, SessionEvent,
    SessionOptions, SessionSetup, SessionStatus, Settings, Tone, WatchFor, hooks,
};

use crate::common::{self, core_with_project, fixture, next};

/// Every kind of notice, with one event of it, as `scene` makes them.
type Events = Vec<(NoticeKind, SessionEvent)>;

/// An hour from now, in seconds since 1970.
fn in_an_hour() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = i64::try_from(since.expect("after 1970").as_secs()).expect("fits");
    now + 3600
}

/// Changes the settings as `change` says, and saves them.
fn set(core: &Core, change: impl FnOnce(&mut Settings)) {
    let mut settings = core.settings().expect("reads");
    change(&mut settings);
    core.set_settings(&settings).expect("saves");
}

/// `event` of session `id`, standing at `status`, as the core publishes it: a turn that hands
/// an answer back makes its session unread.
fn of(id: i64, status: Option<SessionStatus>, event: AgentEvent) -> SessionEvent {
    let unread = matches!(event, AgentEvent::TurnDone { .. }).then_some(true);
    SessionEvent {
        session_id: id,
        event_id: None,
        status,
        unread,
        background: None,
        active_at: None,
        status_since: None,
        event,
        elsewhere: false,
    }
}

/// `change` to the pull request of session `id`'s task.
fn pull(id: i64, change: PullChange) -> SessionEvent {
    let changed = AgentEvent::PullChanged {
        number: 142,
        url: "https://github.com/o/r/pull/142".to_string(),
        change,
    };
    of(id, None, changed)
}

/// One event of each way a session's notice comes, with its kind, for session `id`.
fn of_a_session(id: i64) -> Events {
    let by = || vec!["alice".to_string()];
    let asked = AgentEvent::PermissionRequest {
        request_id: "r1".to_string(),
        tool_name: "Bash".to_string(),
        input: json!({ "command": "ls" }),
        description: None,
        mcp_call: None,
    };
    let done = AgentEvent::TurnDone {
        is_error: false,
        result: Some("Done.".to_string()),
        cost_usd: None,
        duration_ms: None,
        tokens: None,
    };
    let exited = AgentEvent::Exited {
        code: Some(1),
        stderr: "boom".to_string(),
        signal: None,
    };
    let moved = AgentEvent::WorktreeMoved {
        from: Some("one".to_string()),
        to: Some("other".to_string()),
        between_turns: false,
    };
    let waits = AgentEvent::HelperState { waiting: true };
    let checks = vec!["Test".to_string()];
    let why = "no agent `gone` is set up".to_string();
    vec![
        (
            NoticeKind::NeedsYou,
            of(id, Some(SessionStatus::Waiting), asked),
        ),
        (NoticeKind::NeedsYou, of(id, None, waits)),
        (
            NoticeKind::Finished,
            of(id, Some(SessionStatus::Idle), done),
        ),
        (
            NoticeKind::Failed,
            of(id, Some(SessionStatus::Errored), exited),
        ),
        (NoticeKind::WorktreeMoved, of(id, None, moved)),
        (
            NoticeKind::ChecksFailed,
            pull(id, PullChange::ChecksFailed { checks }),
        ),
        (NoticeKind::ChecksPassed, pull(id, PullChange::ChecksPassed)),
        (
            NoticeKind::Review,
            pull(id, PullChange::ChangesRequested { by: by() }),
        ),
        (
            NoticeKind::Review,
            pull(id, PullChange::Approved { by: by() }),
        ),
        (
            NoticeKind::Review,
            pull(id, PullChange::Reviewed { by: by() }),
        ),
        (
            NoticeKind::Review,
            pull(id, PullChange::Commented { by: by() }),
        ),
        (NoticeKind::Conflicts, pull(id, PullChange::Conflicts)),
        (NoticeKind::MergedOrClosed, pull(id, PullChange::Merged)),
        (NoticeKind::MergedOrClosed, pull(id, PullChange::Closed)),
        (
            NoticeKind::Paused,
            pull(
                id,
                PullChange::FixesPaused {
                    per_hour: 3,
                    without_you: false,
                },
            ),
        ),
        (NoticeKind::Paused, pull(id, PullChange::FixNotSent { why })),
    ]
}

/// One event of each way a notice of no session comes, with its kind: task `one` of `demo`
/// removed by itself, and schedule `schedule` and watch `watch` paused by themselves.
fn of_no_session(schedule: i64, watch: i64) -> Events {
    let removed = AgentEvent::TaskRemoved {
        project: "demo".to_string(),
        task: "one".to_string(),
        days: 30,
        notes: Vec::new(),
    };
    let schedule = AgentEvent::SchedulePaused {
        schedule,
        why: "Its session is closed".to_string(),
        kind: PausedKind::SessionClosed,
    };
    let watch = AgentEvent::WatchPaused {
        watch,
        why: "At its limit".to_string(),
        kind: PausedKind::AtLimit,
    };
    vec![
        (NoticeKind::Removed, of(0, None, removed)),
        (NoticeKind::Paused, of(0, None, schedule)),
        (NoticeKind::Paused, of(0, None, watch)),
    ]
}

/// `demo` with task `one`, a session of it, and a schedule and a watch that send to that
/// session; with an event of every kind of notice, of the session or of the others.
async fn scene(fx: &common::Fixture) -> (Core, Events) {
    let core = core_with_project(fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("test setup");
    let target = ScheduleTarget::Session {
        session_id: session.id,
    };
    let schedules = core
        .schedule_add(&NewSchedule {
            prompt: "Look again".to_string(),
            rule: ScheduleRule::Once { at: in_an_hour() },
            target: target.clone(),
            images: Vec::new(),
        })
        .expect("test setup");
    let watches = core
        .watch_add(&NewWatch {
            project_id: core.project("demo").expect("there").id,
            looks_for: WatchFor::Issues { label: None },
            prompt: "Look at {{issue.number}}".to_string(),
            target,
            per_hour: 3,
        })
        .expect("test setup");
    let schedule = schedules.iter().map(|it| it.id).max().expect("kept");
    let watch = watches.iter().map(|it| it.id).max().expect("kept");
    let mut events = of_a_session(session.id);
    events.extend(of_no_session(schedule, watch));
    // Every kind is there, so that one added later is tested too.
    for kind in NoticeKind::ALL {
        assert!(events.iter().any(|(of, _)| *of == kind), "{kind:?}");
    }
    (core, events)
}

/// How loudly `core` tells each of `events`, by its kind: `None` for not at all. Each notice
/// told is of the kind its event is.
fn told(core: &Core, events: &Events) -> Vec<(NoticeKind, Option<Loudness>)> {
    let told = |(kind, event): &(NoticeKind, SessionEvent)| {
        let notice = core.notice_for(event).expect("reads");
        let said = notice.as_ref().map(|notice| notice.kind);
        assert!(said.is_none_or(|said| said == *kind), "{event:?}: {said:?}");
        (*kind, notice.map(|notice| notice.loudness))
    };
    events.iter().map(told).collect()
}

/// Every one of `events` told as `loudness` says of its kind.
fn every(
    events: &Events,
    loudness: impl Fn(NoticeKind) -> Option<Loudness>,
) -> Vec<(NoticeKind, Option<Loudness>)> {
    events
        .iter()
        .map(|(kind, _)| (*kind, loudness(*kind)))
        .collect()
}

const SYSTEMS: Loudness = Loudness::Sound(Tone::SystemDefault);

/// Notices of `kind` told as `loudness` says, every other kind's with the system's sound.
fn only(kind: NoticeKind, loudness: Option<Loudness>) -> impl Fn(NoticeKind) -> Option<Loudness> {
    move |of| {
        if of == kind {
            loudness.clone()
        } else {
            Some(SYSTEMS)
        }
    }
}

#[tokio::test]
async fn every_kind_is_told_with_the_systems_sound_until_the_user_chooses() {
    let fx = fixture();
    let (core, events) = scene(&fx).await;
    // Nothing chosen: every notice is told as it was before there was a choice.
    assert_eq!(told(&core, &events), every(&events, |_| Some(SYSTEMS)));

    // No sound: still a notification that would sound, without one.
    set(&core, |settings| settings.notify_sound = "none".to_string());
    let silent = Some(Loudness::Sound(Tone::Silent));
    assert_eq!(told(&core, &events), every(&events, |_| silent.clone()));
    // A sound that is not on this Mac plays the system's.
    set(&core, |settings| {
        settings.notify_sound = "Not a sound on any Mac".to_string();
    });
    assert_eq!(told(&core, &events), every(&events, |_| Some(SYSTEMS)));
}

#[tokio::test]
async fn each_kind_is_told_quietly_or_not_at_all_as_chosen_and_the_others_as_they_were() {
    let fx = fixture();
    let (core, events) = scene(&fx).await;
    let levels = [
        (NotifyLevel::Sound, Some(SYSTEMS)),
        (NotifyLevel::Quiet, Some(Loudness::Quiet)),
        (NotifyLevel::Off, None),
    ];
    let chosen = NoticeKind::ALL.into_iter().flat_map(|kind| {
        let each = levels.clone();
        each.map(|(level, loudness)| (kind, level, loudness))
    });
    for (kind, level, loudness) in chosen {
        let notify = [(kind.key().to_string(), level)].into();
        set(&core, |settings| settings.notify = notify);
        let expected = every(&events, only(kind, loudness));
        assert_eq!(told(&core, &events), expected, "{kind:?} at {level:?}");
    }
}

#[tokio::test]
async fn notifications_off_tell_none_whatever_the_kinds_say() {
    let fx = fixture();
    let (core, events) = scene(&fx).await;
    set(&core, |settings| {
        settings.notifications = false;
        settings.notify = NoticeKind::ALL
            .into_iter()
            .map(|kind| (kind.key().to_string(), NotifyLevel::Sound))
            .collect();
    });
    assert_eq!(told(&core, &events), every(&events, |_| None));
}

#[tokio::test]
async fn a_muted_repository_tells_nothing_of_any_kind_until_it_is_unmuted() {
    let fx = fixture();
    let (core, events) = scene(&fx).await;
    let mut bus = core.subscribe();
    core.project_mute("demo", true).expect("mutes");
    assert!(core.project("demo").expect("there").muted);
    // In the tree, not in a conversation: every front end reads the tree again.
    let heard = next(&mut bus).await;
    assert_eq!(
        (heard.session_id, heard.event),
        (0, AgentEvent::TreeChanged)
    );
    // "Needs you" included, at whatever level each kind is.
    set(&core, |settings| {
        settings.notify = [("finished".to_string(), NotifyLevel::Quiet)].into();
    });
    assert_eq!(told(&core, &events), every(&events, |_| None));

    core.project_mute("demo", false).expect("unmutes");
    assert!(!core.project("demo").expect("there").muted);
    let expected = every(&events, only(NoticeKind::Finished, Some(Loudness::Quiet)));
    assert_eq!(told(&core, &events), expected);
}

#[tokio::test]
async fn a_schedule_whose_task_is_gone_is_still_of_its_repository_and_its_mute() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let task = core
        .task_new("demo", "x", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let schedules = core
        .schedule_add(&NewSchedule {
            prompt: "Look again".to_string(),
            rule: ScheduleRule::Once { at: in_an_hour() },
            target: ScheduleTarget::NewSession {
                task_id: task.id,
                start: SessionSetup {
                    agent: None,
                    model: None,
                    supervision: Supervision::Ask,
                    effort: None,
                    fast: false,
                    role: None,
                },
            },
            images: Vec::new(),
        })
        .expect("test setup");
    let schedule = schedules.iter().map(|it| it.id).max().expect("kept");
    // Its task archived with the schedule still there: where it goes shows as nowhere, and a
    // run pauses it as its task removed.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute(
        "UPDATE tasks SET archived_at = CURRENT_TIMESTAMP WHERE id = ?1",
        [task.id],
    )
    .expect("writes");
    let shown = core.schedule(schedule).expect("kept").target_parts;
    assert_eq!(shown.repository, None);
    let paused = of(
        0,
        None,
        AgentEvent::SchedulePaused {
            schedule,
            why: "Its task was removed".to_string(),
            kind: PausedKind::TaskRemoved,
        },
    );
    let notice = core.notice_for(&paused).expect("reads");
    assert_eq!(
        notice.map(|notice| notice.title).as_deref(),
        Some("Schedule paused")
    );

    core.project_mute("demo", true).expect("mutes");
    assert_eq!(core.notice_for(&paused).expect("reads"), None);
}

#[tokio::test]
async fn only_a_repository_there_is_can_be_muted() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    assert!(matches!(
        core.project_mute("elsewhere", true),
        Err(Error::ProjectNotFound(_))
    ));
    // The chats have no repository: there is nothing to mute.
    let options = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    core.task_new(CHATS, "a-question", options, &hooks::discard)
        .await
        .expect("makes a chat");
    assert!(matches!(
        core.project_mute(CHATS, true),
        Err(Error::NoRepository)
    ));
}

#[tokio::test]
async fn a_session_of_a_muted_repository_that_waits_is_still_in_the_inbox_and_counted() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("test setup");
    core.project_mute("demo", true).expect("mutes");
    let mut bus = core.subscribe();
    core.session_message(
        session.id,
        "run: ls",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("sends");
    let mut asked = next(&mut bus).await;
    while !matches!(asked.event, AgentEvent::PermissionRequest { .. }) {
        asked = next(&mut bus).await;
    }
    assert_eq!(core.notice_for(&asked).expect("reads"), None);
    let inbox = core.inbox().expect("reads");
    let waits: Vec<_> = inbox
        .waits
        .iter()
        .map(|item| (item.session_id, item.kind))
        .collect();
    assert_eq!(waits, [(session.id, InboxKind::NeedsYou)]);
    assert_eq!(inbox.count, 1, "the Dock counts it");
    let status = core.session(session.id).expect("there").status;
    assert_eq!(status, SessionStatus::Waiting);
}
