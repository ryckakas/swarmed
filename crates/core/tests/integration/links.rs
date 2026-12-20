//! `swarmed://` links resolved against a real store: what each kind opens, and what is refused
//! or left out because it is not here.

use swarmed_core::{
    Core, Error, Link, LinkOpened, LinkTarget, NewTaskOptions, RemoveOptions, SessionOptions, hooks,
};

use crate::common::{core_with_project, fixture};

/// A core with the repository `demo` and its task `one`.
async fn core_with_task(fx: &crate::common::Fixture) -> Core {
    let core = core_with_project(fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core
}

fn opened(target: LinkTarget, ignored: &[&str]) -> LinkOpened {
    LinkOpened {
        target: Some(target),
        refused: None,
        ignored: ignored.iter().map(ToString::to_string).collect(),
    }
}

/// Why `url` opens nothing, failing the test if it opens something.
fn refusal(core: &Core, url: &str) -> String {
    let opened = core.link_open(url);
    assert_eq!(opened.target, None, "{url}");
    opened
        .refused
        .unwrap_or_else(|| panic!("{url} was not refused"))
}

#[tokio::test]
async fn a_repository_opens_if_it_is_here() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let demo = LinkTarget::Repository {
        project: "demo".to_string(),
    };
    assert_eq!(core.link_open("swarmed://open/demo"), opened(demo, &[]));
    assert_eq!(
        refusal(&core, "swarmed://open/shop"),
        "no repository named shop"
    );
    let resolved = core.link_resolve(&Link::Repository {
        project: "shop".to_string(),
    });
    assert!(matches!(resolved, Err(Error::Link(_))), "{resolved:?}");
}

#[tokio::test]
async fn a_task_opens_put_away_or_not_and_a_removed_one_is_refused() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let one = |put_away| LinkTarget::Task {
        project: "demo".to_string(),
        task: "one".to_string(),
        put_away,
    };
    assert_eq!(
        core.link_open("swarmed://open/demo/one"),
        opened(one(false), &[])
    );
    assert_eq!(
        refusal(&core, "swarmed://open/demo/two"),
        "no task named two in demo"
    );
    assert_eq!(
        refusal(&core, "swarmed://open/shop/one"),
        "no repository named shop"
    );

    // Put away, it opens as such: the window offers to bring it back, and nothing changes.
    core.task_done("demo", "one", false, &hooks::discard)
        .await
        .expect("puts away");
    assert_eq!(
        core.link_open("swarmed://open/demo/one"),
        opened(one(true), &[])
    );
    assert!(core.task("demo", "one").expect("there").1.done_at.is_some());

    // Removed, it is none.
    core.task_remove("demo", "one", RemoveOptions::default(), &hooks::discard)
        .await
        .expect("removes");
    assert_eq!(
        refusal(&core, "swarmed://open/demo/one"),
        "no task named one in demo"
    );
}

#[tokio::test]
async fn a_session_opens_closed_or_not_and_one_of_a_removed_task_is_refused() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("test setup");
    let url = format!("swarmed://session/{}", session.id);
    let target = |closed| LinkTarget::Session {
        session_id: session.id,
        project: "demo".to_string(),
        task: "one".to_string(),
        closed,
    };
    assert_eq!(core.link_open(&url), opened(target(false), &[]));
    let missing = session.id + 100;
    assert_eq!(
        refusal(&core, &format!("swarmed://session/{missing}")),
        format!("no session {missing}")
    );

    // Closed, it opens as such: the window offers to reopen it, and it stays closed.
    core.session_close(session.id, false).expect("closes");
    assert_eq!(core.link_open(&url), opened(target(true), &[]));
    assert!(
        core.sessions("demo", "one")
            .expect("lists")
            .iter()
            .all(|open| open.id != session.id),
        "opening the link reopened nothing"
    );

    core.task_remove("demo", "one", RemoveOptions::default(), &hooks::discard)
        .await
        .expect("removes");
    assert_eq!(
        refusal(&core, &url),
        format!("the task of session {} was removed", session.id)
    );
}

#[tokio::test]
async fn new_task_fills_in_a_repository_or_a_chat_and_leaves_out_an_agent_not_here() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let new_task = |project: Option<&str>, agent: Option<&str>| LinkTarget::NewTask {
        project: project.map(String::from),
        text: "fix the login\nplease".to_string(),
        agent: agent.map(String::from),
        model: Some("opus".to_string()),
    };
    assert_eq!(
        core.link_open("swarmed://new/demo?q=fix+the+login%0Aplease&agent=claude&model=opus"),
        opened(new_task(Some("demo"), Some("claude")), &[])
    );
    assert_eq!(
        core.link_open("swarmed://new?q=fix+the+login%0D%0Aplease&model=opus"),
        opened(new_task(None, None), &[])
    );
    // An agent that is not here is left out and named, with what the link gave that is never
    // used: supervision above all.
    assert_eq!(
        core.link_open(concat!(
            "swarmed://new/demo?q=fix+the+login%0Aplease",
            "&mode=bypassPermissions&agent=nope&model=opus"
        )),
        opened(new_task(Some("demo"), None), &["mode", "agent"])
    );
    assert_eq!(
        refusal(&core, "swarmed://new/shop?q=hi"),
        "no repository named shop"
    );
}

#[tokio::test]
async fn opening_a_link_changes_nothing_and_a_malformed_one_is_refused_in_words() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let before = core.overview().expect("reads");
    for url in [
        "swarmed://new/demo?q=hi",
        "swarmed://new?q=hi",
        "swarmed://open/demo",
        "swarmed://open/demo/one",
    ] {
        assert!(core.link_open(url).target.is_some(), "{url}");
    }
    assert_eq!(core.overview().expect("reads"), before);
    assert_eq!(core.sessions("demo", "one").expect("lists"), []);

    let refused = core.link_open("swarmed://open/.chats?mode=x");
    assert_eq!(refused.target, None);
    assert!(refused.refused.is_some_and(|why| why.contains(".chats")));
    assert_eq!(
        refused.ignored,
        Vec::<String>::new(),
        "nothing is said of a link not read"
    );
    assert_eq!(
        refusal(&core, "https://example.com"),
        "not a swarmed:// link"
    );
}
