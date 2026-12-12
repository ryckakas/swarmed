//! A session's conversation exported as a file: its pasted images carried in it when asked
//! for, the images its tools returned never, and only a whole path of the format's kind
//! written to.

use std::path::Path;

use swarmed_core::agent::Auth;
use swarmed_core::{
    Attached, Core, Error, ExportFormat, ExportParts, NewTaskOptions, Session, SessionOptions,
    hooks,
};

use crate::common::{core_with_project, fixture, turn};

/// The first bytes of a PNG, which is all the core looks at, in base64.
const PNG: &str = "iVBORw0KGgo=";

async fn session_in(core: &Core, project: &str, task: &str) -> Session {
    let options = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    core.task_new(project, task, options, &hooks::discard)
        .await
        .expect("makes the task");
    core.session_new(project, task, &SessionOptions::default())
        .expect("makes a session")
}

#[tokio::test]
async fn an_export_carries_pasted_images_when_asked_and_never_what_a_tool_returned() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let session = session_in(&core, "demo", "one").await;
    let mut bus = core.subscribe();
    let pasted = core
        .session_images_keep(session.id, &[PNG.to_string()])
        .expect("kept");
    let say = |text: &str, attached: &Attached| {
        core.session_message(session.id, text, attached, Auth::Subscription)
            .expect("sends");
    };
    say("what is wrong here?", &Attached::files(&pasted));
    turn(&mut bus, session.id).await;
    say("screenshot", &Attached::default());
    turn(&mut bus, session.id).await;

    let every = ExportParts {
        thinking: true,
        tools: true,
        results: true,
        terminal: true,
        images: true,
    };
    let html = core
        .session_export(session.id, ExportFormat::Html, every)
        .expect("exports");
    // The pasted image is in the file, and nothing else is an image: not the screenshot.
    assert_eq!(html.matches("data:image/").count(), 1, "{html}");
    assert!(html.contains(&format!("src=\"data:image/png;base64,{PNG}\"")));
    assert!(
        html.contains("Took the viewport screenshot\n[image]"),
        "{html}"
    );
    let markdown = core
        .session_export(session.id, ExportFormat::Markdown, every)
        .expect("exports");
    // The message names it in place of its line in the list of files, which goes with it.
    // (The scripted agent says the message back, list and all, in its reply.)
    let named = format!(
        "### User\n\nwhat is wrong here?\n\n![Pasted image](<{}>)\n\n### Assistant",
        pasted[0].display()
    );
    assert!(markdown.contains(&named), "{markdown}");
    assert!(!markdown.contains("data:image/"), "{markdown}");

    // Without images, the message neither carries nor names it.
    let plain = |format| {
        core.session_export(session.id, format, ExportParts::default())
            .expect("exports")
    };
    let markdown = plain(ExportFormat::Markdown);
    assert!(
        markdown.contains("### User\n\nwhat is wrong here?\n\n### Assistant"),
        "{markdown}"
    );
    let html = plain(ExportFormat::Html);
    assert!(
        html.contains("<div class=\"message\">what is wrong here?</div>\n</section>"),
        "{html}"
    );
    for written in [&markdown, &html] {
        assert!(!written.contains("data:image/"), "{written}");
        assert!(
            !written.contains("Took the viewport screenshot"),
            "{written}"
        );
    }
}

#[tokio::test]
async fn an_export_is_written_only_to_a_whole_path_of_its_kind() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let session = session_in(&core, "demo", "one").await;
    let mut bus = core.subscribe();
    core.session_message(
        session.id,
        "hello",
        &Attached::default(),
        Auth::Subscription,
    )
    .expect("sends");
    turn(&mut bus, session.id).await;
    let parts = ExportParts::default();

    let out = fx.paths.data_dir.join("exported.html");
    std::fs::create_dir_all(&fx.paths.data_dir).expect("makes the folder");
    std::fs::write(&out, "an older export").expect("writes");
    core.session_export_to(session.id, ExportFormat::Html, parts, &out)
        .expect("written");
    let written = std::fs::read_to_string(&out).expect("reads");
    assert_eq!(
        written,
        core.session_export(session.id, ExportFormat::Html, parts)
            .expect("exports")
    );
    assert!(written.contains("hello"), "{written}");

    let readme = fx.repo.join("README.md");
    for (format, path) in [
        (ExportFormat::Html, Path::new("exported.html")),
        (ExportFormat::Markdown, out.as_path()),
        (ExportFormat::Html, readme.as_path()),
    ] {
        let refused = core.session_export_to(session.id, format, parts, path);
        assert!(
            matches!(refused, Err(Error::ExportPath { .. })),
            "{}: {refused:?}",
            path.display()
        );
    }
    assert_eq!(
        std::fs::read_to_string(&readme).expect("reads"),
        "demo\n",
        "nothing is written over what was refused"
    );
    let missing = core.session_export_to(999, ExportFormat::Html, parts, &out);
    assert!(missing.is_err(), "{missing:?}");
}
