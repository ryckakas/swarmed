//! A guided reading of a pull request, with the stand-in `gh` of `reviews.rs` and a writer
//! that answers what it is told to: written from the diff and the pull request's own text in
//! tags, checked, kept for the user alone, refused when it is not a guide or there is nothing
//! to write it from, and removed with the repository.

use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex};

use swarmed_core::agent::TextKind;
use swarmed_core::{CHATS, Core, Error, Guide, LineRange, NewTaskOptions, Settings, hooks};

use crate::common;
use crate::reviews::{Gh, scene};

/// The diff the window's tests read too: a rename, a new, a deleted and a binary file, a
/// quoted path and a lockfile.
const FIXTURE: &str = include_str!("fixtures/guide.diff");

/// What a writer was given, with the model it was asked to write on.
type Heard = (String, Option<String>);

/// A writer that answers guides with what it is set to, and keeps what it was given and on
/// which model.
#[derive(Debug, Default, Clone)]
struct Writer {
    answer: Arc<Mutex<Option<String>>>,
    heard: Arc<Mutex<Vec<Heard>>>,
}

impl Writer {
    /// Has one asked in place of Claude Code from now on.
    fn put_in(core: &mut Core) -> Self {
        let writer = Self::default();
        let asked = writer.clone();
        common::writes(core, move |text, _account| {
            common::answered(asked.hears(text.kind, (text.input, text.model)))
        });
        writer
    }

    /// What it writes when asked for a text of `kind`: a guide, and nothing else.
    fn hears(&self, kind: TextKind, heard: Heard) -> Option<String> {
        if kind != TextKind::Guide {
            return None;
        }
        self.heard.lock().expect("not poisoned").push(heard);
        self.answer.lock().expect("not poisoned").clone()
    }

    fn answers(&self, answer: Option<&str>) {
        *self.answer.lock().expect("not poisoned") = answer.map(str::to_string);
    }

    /// What it was given, call by call, with the model it was asked to write on.
    fn heard(&self) -> Vec<Heard> {
        std::mem::take(&mut *self.heard.lock().expect("not poisoned"))
    }
}

/// A core with the stand-in `gh` serving `diff` for pull request 12, and the writer.
async fn writing(diff: &str) -> (Gh, Core, Writer, common::Fixture) {
    let (gh, mut core, fx) = scene().await;
    gh.says("diff.txt", diff);
    let writer = Writer::put_in(&mut core);
    (gh, core, writer, fx)
}

const ANSWER: &str = r#"Here is the guide.
```json
{"stops": [
   {"title": "Tax on adding", "why": "Where the change starts.", "look_closely": true,
    "places": [{"path": "src/cart.rs", "from": 12, "to": 14},
               {"path": "src/cart.rs", "from": 20, "to": 30}]},
   {"title": "Totals", "why": "The new helper.", "look_closely": false,
    "places": [{"path": "src/totals.rs"}, {"path": "src/elsewhere.rs"}]}
 ],
 "mechanical": [{"kind": "rename", "files": ["src/trolley.rs"]},
                {"kind": "lockfile", "files": ["Cargo.lock"]}]}
```"#;

fn mode(path: &std::path::Path) -> u32 {
    std::fs::metadata(path).expect("there").permissions().mode() & 0o777
}

#[tokio::test]
async fn a_guide_is_written_from_the_pull_request_checked_and_kept_for_the_user_alone() {
    let (_gh, core, writer, fx) = writing(FIXTURE).await;
    assert_eq!(core.project_review_guide("demo", 12).expect("reads"), None);
    writer.answers(Some(ANSWER));
    let guide = core
        .project_review_guide_write("demo", 12)
        .await
        .expect("writes");
    assert_eq!((guide.number, guide.head.as_str()), (12, "abc123"));
    assert_eq!(guide.writer.agent, "claude");
    assert_eq!(guide.writer.model.as_deref(), Some("sonnet"));
    let titles: Vec<&str> = guide.stops.iter().map(|stop| stop.title.as_str()).collect();
    assert_eq!(titles, ["Tax on adding", "Totals"]);
    assert!(guide.stops[0].look_closely);
    // The range outside the cart's hunks is dropped, and so is the file outside the pull
    // request.
    let first = &guide.stops[0].places;
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].lines, Some(LineRange { from: 12, to: 14 }));
    let second: Vec<&str> = guide.stops[1]
        .places
        .iter()
        .map(|p| p.path.as_str())
        .collect();
    assert_eq!(second, ["src/totals.rs"]);
    // The renamed file named by its old path is named by its new one.
    assert_eq!(guide.mechanical[0].files, ["src/basket.rs"]);
    assert_eq!(
        guide.not_covered,
        ["src/legacy.rs", "assets/logo.png", "docs/Zürich notes.md"]
    );
    assert_eq!((guide.unread.len(), guide.cut.as_deref()), (0, None));

    // What it was written from: the pull request's own text, in tags, on the chosen model.
    let heard = writer.heard();
    let (input, model) = heard.first().expect("asked");
    assert_eq!(model.as_deref(), Some("sonnet"));
    assert!(
        input.starts_with("<pull_request>\nTitle: feat: export\n"),
        "{input}"
    );
    assert!(input.contains("Description:\nAdds export.\n"), "{input}");
    assert!(input.ends_with("</pull_request>"), "{input}");
    assert!(input.contains("- abc123 feat: export"), "{input}");
    assert!(
        input.contains("+        let taxed = price * self.tax;"),
        "{input}"
    );

    // Kept for the user alone, and read back as it was.
    let root = fx.paths.guides_root();
    let file = fx.paths.guides("demo").join("12.json");
    assert_eq!((mode(&root), mode(&root.join("demo"))), (0o700, 0o700));
    assert_eq!(mode(&file), 0o600);
    // Nothing is left beside it of the write.
    let beside: Vec<String> = std::fs::read_dir(fx.paths.guides("demo"))
        .expect("lists")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(beside, ["12.json"]);
    let kept = core.project_review_guide("demo", 12).expect("reads");
    assert_eq!(kept.as_ref(), Some(&guide));
    // What cannot be read as a guide reads as none.
    std::fs::write(&file, "{\"number\": \"twelve\"}").expect("writes");
    assert_eq!(core.project_review_guide("demo", 12).expect("reads"), None);
}

#[tokio::test]
async fn an_answer_that_is_not_a_guide_is_refused_and_the_guide_kept_before_stays() {
    let (_gh, core, writer, _fx) = writing(FIXTURE).await;
    writer.answers(Some(ANSWER));
    let first = core
        .project_review_guide_write("demo", 12)
        .await
        .expect("writes");

    writer.answers(Some("I'd rather not."));
    let refused = core.project_review_guide_write("demo", 12).await;
    let Err(Error::Guide(why)) = refused else {
        panic!("not refused as a guide: {refused:?}");
    };
    assert_eq!(
        why,
        "the answer was not a guide: there is no JSON object in it"
    );
    writer.answers(Some(r#"{"stops": [{"title": ""}]}"#));
    let refused = core.project_review_guide_write("demo", 12).await;
    assert!(
        matches!(&refused, Err(Error::Guide(why)) if why.contains("`stops[0].title` is empty")),
        "{refused:?}"
    );
    // No answer at all.
    writer.answers(None);
    let refused = core.project_review_guide_write("demo", 12).await;
    assert!(
        matches!(&refused, Err(Error::Guide(why)) if why == "no guide came back: the agent may \
            not be signed in, may not be able to answer without tools, or took longer than 4 \
            minutes"),
        "{refused:?}"
    );
    assert_eq!(
        core.project_review_guide("demo", 12).expect("reads"),
        Some(first)
    );
}

#[tokio::test]
async fn a_diff_over_the_limit_is_read_in_whole_files_and_says_what_it_left_out() {
    let big = "+generated line of the schema\n".repeat(8_000);
    let diff = format!(
        "diff --git a/gen/schema.json b/gen/schema.json\nnew file mode 100644\n--- /dev/null\n\
         +++ b/gen/schema.json\n@@ -0,0 +1,8000 @@\n{big}{FIXTURE}"
    );
    let (_gh, core, writer, _fx) = writing(&diff).await;
    writer.answers(Some(
        r#"{"stops": [{"title": "Schema", "places": [{"path": "gen/schema.json"}]},
                      {"title": "Cart", "places": [{"path": "src/cart.rs"}]}]}"#,
    ));
    let guide = core
        .project_review_guide_write("demo", 12)
        .await
        .expect("writes");
    assert_eq!(guide.unread, ["gen/schema.json"]);
    let cut = guide.cut.as_deref().expect("says what was cut");
    assert!(cut.contains("1 of its 8 files was not read"), "{cut}");
    // The unread file is never claimed to be covered, even though the answer named it.
    let places: Vec<&str> = guide
        .stops
        .iter()
        .flat_map(|stop| stop.places.iter().map(|place| place.path.as_str()))
        .collect();
    assert_eq!(places, ["src/cart.rs"]);
    assert!(!guide.not_covered.contains(&"gen/schema.json".to_string()));
    // The files after it that fit were read; its own diff was not given.
    let heard = writer.heard();
    let (input, _) = heard.first().expect("asked");
    assert!(
        !input.contains("+generated line"),
        "the unread diff was given"
    );
    assert!(
        input.contains("gen/schema.json (+8000 -0, new)"),
        "listed with its counts"
    );
    assert!(input.contains("so their diffs are not given: gen/schema.json"));
    assert!(input.contains("+        let taxed = price * self.tax;"));
}

#[tokio::test]
async fn nothing_is_written_without_a_diff_a_writer_or_a_repository() {
    let (gh, mut core, writer, _fx) = writing(FIXTURE).await;
    writer.answers(Some(ANSWER));
    gh.says(
        "diff-refusal",
        "could not find pull request diff: HTTP 406: Sorry, the diff exceeded the maximum \
         number of files (300).",
    );
    let refused = core.project_review_guide_write("demo", 12).await;
    assert!(
        matches!(&refused, Err(Error::Guide(why))
            if why.starts_with("GitHub would not give this pull request's diff, so there is \
                                nothing to write a guide from: ")
            && why.contains("exceeded the maximum")),
        "{refused:?}"
    );
    gh.quiet("diff-refusal");
    gh.says("diff.txt", "");
    let empty = core.project_review_guide_write("demo", 12).await;
    assert!(matches!(empty, Err(Error::Guide(_))), "{empty:?}");
    assert_eq!(writer.heard(), Vec::<Heard>::new());

    // An agent that is not set up is named, with where to choose another.
    gh.says("diff.txt", FIXTURE);
    let elsewhere = Settings {
        guide_agent: "nobody".to_string(),
        guide_model: String::new(),
        ..core.settings().expect("reads")
    };
    core.set_settings(&elsewhere).expect("saves");
    gh.asked();
    let unknown = core.project_review_guide_write("demo", 12).await;
    assert!(
        matches!(&unknown, Err(Error::Guide(why))
            if why.contains("`nobody` is not an agent set up here")
            && why.contains("Settings › Agents")),
        "{unknown:?}"
    );
    // Refused before `gh` was asked anything.
    assert_eq!(gh.asked(), Vec::<String>::new());
    // Claude Code with its own default model: none is named.
    let open = Settings {
        guide_agent: "claude".to_string(),
        ..elsewhere
    };
    core.set_settings(&open).expect("saves");
    let guide: Guide = core
        .project_review_guide_write("demo", 12)
        .await
        .expect("writes");
    assert_eq!(guide.writer.model, None);
    assert_eq!(writer.heard()[0].1, None);

    // The chats have no repository, and so no pull requests to guide.
    core.task_new(CHATS, "hello", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes a chat");
    let read = core.project_review_guide(CHATS, 12);
    assert!(matches!(read, Err(Error::NoRepository)), "{read:?}");
    let written = core.project_review_guide_write(CHATS, 12).await;
    assert!(matches!(written, Err(Error::NoRepository)), "{written:?}");
    core.set_tool_dirs(vec![]);
    let no_gh = core.project_review_guide_write("demo", 12).await;
    assert!(
        matches!(&no_gh, Err(Error::Review(why)) if why.contains("`gh` is not installed")),
        "{no_gh:?}"
    );
}

#[tokio::test]
async fn a_repository_takes_its_guides_with_it() {
    let (_gh, core, writer, fx) = writing(FIXTURE).await;
    writer.answers(Some(ANSWER));
    core.project_review_guide_write("demo", 12)
        .await
        .expect("writes");
    assert!(fx.paths.guides("demo").exists());
    core.project_remove("demo", false, &hooks::discard)
        .await
        .expect("removes");
    assert!(!fx.paths.guides("demo").exists());
}
