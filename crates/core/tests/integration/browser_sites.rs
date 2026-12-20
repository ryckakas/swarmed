//! The sites agents may open in a task's browser (`browser/sites.rs`): kept by the core, gone
//! with their task or repository, and a change made by another Swarmed heard here.

use std::sync::Arc;
use std::time::Duration;

use swarmed_core::agent::{AgentEvent, FakeBackend};
use swarmed_core::{Core, NewTaskOptions, RemoveOptions, SessionEvent, SiteChoice, hooks};
use tokio::sync::broadcast::Receiver;

use crate::common::{core_with_project, fixture};

/// Whether `event` tells front ends to read the lists of sites again.
fn sites_changed(event: &SessionEvent) -> bool {
    event.session_id == 0
        && matches!(&event.event, AgentEvent::ConfigChanged { kind } if kind == "browser_sites")
}

/// The hosts on the lists, in the order they were first kept.
fn hosts(core: &Core) -> Vec<String> {
    let sites = core.browser_sites().expect("lists");
    sites.into_iter().map(|site| site.host).collect()
}

#[tokio::test]
async fn a_task_and_its_repository_take_their_sites_along_and_everywheres_stay() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let task = core
        .task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core.browser_site_keep(&task, "task.example", SiteChoice::Task)
        .expect("keeps");
    core.browser_site_keep(&task, "repository.example", SiteChoice::Repository)
        .expect("keeps");
    core.browser_site_keep(&task, "everywhere.example", SiteChoice::Everywhere)
        .expect("keeps");
    assert_eq!(
        hosts(&core),
        ["task.example", "repository.example", "everywhere.example"]
    );

    let mut bus = core.subscribe();
    core.task_remove("demo", "one", RemoveOptions::default(), &hooks::discard)
        .await
        .expect("removes");
    assert_eq!(hosts(&core), ["repository.example", "everywhere.example"]);
    let published = heard(&mut bus);
    assert!(published.iter().any(sites_changed), "{published:?}");

    core.project_remove("demo", true, &hooks::discard)
        .await
        .expect("removes");
    assert_eq!(hosts(&core), ["everywhere.example"]);
}

/// Everything published so far, without waiting for more.
fn heard(bus: &mut Receiver<SessionEvent>) -> Vec<SessionEvent> {
    let mut heard = vec![];
    while let Ok(event) = bus.try_recv() {
        heard.push(event);
    }
    heard
}

/// Looks at what the other core wrote until the lists are said to have changed.
async fn heard_changed(core: &Core, bus: &mut Receiver<SessionEvent>) {
    for _ in 0..200 {
        core.notice_others().expect("looks");
        if heard(bus).iter().any(sites_changed) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the lists were not said to have changed");
}

#[tokio::test]
async fn a_site_kept_or_removed_elsewhere_has_front_ends_read_the_lists_again() {
    let fx = fixture();
    let here = core_with_project(&fx).await;
    let there =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    // The first look takes stock.
    here.notice_others().expect("looks");
    let mut bus = here.subscribe();
    let kept = there
        .browser_site_add("*.Docs.example", false, None, None)
        .expect("adds");
    heard_changed(&here, &mut bus).await;
    assert_eq!(hosts(&here), ["*.docs.example"]);
    there.browser_site_remove(kept.id).expect("removes");
    heard_changed(&here, &mut bus).await;
    assert_eq!(hosts(&here), Vec::<String>::new());
}
