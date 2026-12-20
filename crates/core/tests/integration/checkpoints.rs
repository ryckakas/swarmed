//! Checkpoints: the worktree before each message and after each turn, kept outside the
//! repository, and what one turn changed read back from them.

use std::collections::BTreeMap;
use std::path::Path;

use swarmed_core::agent::{AgentEvent, Auth};
use swarmed_core::{
    AuthorRun, CHATS, ChangeKind, Core, Error, FileChange, FileVersion, LineAuthor,
    MAX_UNTRACKED_BYTES, NewTaskOptions, RemoveOptions, Session, SessionOptions, Task, TurnRef,
    VersionSide, hooks,
};
use tokio::sync::broadcast::Receiver;

use crate::common::{core_with_project, fixture, git, next, turn};

async fn task(core: &Core) -> Task {
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup")
}

fn started(core: &Core, project: &str, task: &str) -> Session {
    let session = core
        .session_new(project, task, &SessionOptions::default())
        .expect("test setup");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    session
}

async fn say(core: &Core, bus: &mut Receiver<swarmed_core::SessionEvent>, id: i64, text: &str) {
    core.session_send(id, text).expect("sends");
    turn(bus, id).await;
}

/// Every file under `dir` with its contents, by path.
fn files_under(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut waiting = vec![dir.to_path_buf()];
    while let Some(folder) = waiting.pop() {
        let entries = std::fs::read_dir(&folder).expect("reads").flatten();
        let (folders, found): (Vec<_>, Vec<_>) = entries
            .map(|entry| entry.path())
            .partition(|path| path.is_dir());
        waiting.extend(folders);
        files.extend(found.into_iter().map(|path| {
            let relative = path.strip_prefix(dir).expect("inside");
            let bytes = std::fs::read(&path).expect("reads");
            (relative.to_string_lossy().into_owned(), bytes)
        }));
    }
    files
}

/// Waits for the end of session `id`'s turn.
async fn turn_end(bus: &mut Receiver<swarmed_core::SessionEvent>, id: i64) {
    loop {
        let published = next(bus).await;
        let ended = matches!(published.event, AgentEvent::TurnDone { .. });
        if published.session_id == id && ended {
            return;
        }
    }
}

fn change(path: &str, kind: ChangeKind, added: u32, removed: u32) -> FileChange {
    FileChange {
        path: path.to_string(),
        kind,
        added: Some(added),
        removed: Some(removed),
    }
}

#[tokio::test]
async fn each_turn_is_kept_outside_the_repository_and_read_on_its_own() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let task = task(&core).await;
    let mut bus = core.subscribe();
    let session = started(&core, "demo", "one");
    let repository = files_under(&fx.repo.join(".git"));

    say(&core, &mut bus, session.id, "write: notes.txt = first").await;
    // Written by hand between the turns: in neither of them.
    std::fs::write(task.worktree_path.join("hand.txt"), "by hand\n").expect("writes");
    say(&core, &mut bus, session.id, "write: notes.txt = second").await;

    // Nothing of the repository's changed: no object, no ref, no index, no log.
    assert_eq!(files_under(&fx.repo.join(".git")), repository);
    assert!(fx.paths.checkpoints(task.id).join("objects").is_dir());

    let turns = core.session_turns(session.id).expect("lists");
    let listed: Vec<(usize, &str, bool)> = turns
        .iter()
        .map(|turn| (turn.message, turn.words.as_str(), turn.ended))
        .collect();
    assert_eq!(
        listed,
        [
            (0, "write: notes.txt = first", true),
            (1, "write: notes.txt = second", true)
        ]
    );
    assert!(turns.iter().all(|turn| turn.beside.is_empty()));

    let first = core
        .session_turn_changes(session.id, 0)
        .await
        .expect("reads");
    assert_eq!(first.files, [change("notes.txt", ChangeKind::Added, 1, 0)]);
    assert!(first.ended && first.skipped.is_empty());
    let second = core
        .session_turn_changes(session.id, 1)
        .await
        .expect("reads");
    assert_eq!(
        second.files,
        [change("notes.txt", ChangeKind::Modified, 1, 1)]
    );

    let diff = core
        .session_turn_diff(session.id, 1, "notes.txt")
        .await
        .expect("reads");
    assert!(diff.text.contains("-first\n+second\n"), "{}", diff.text);
    assert!(matches!(
        core.session_turn_diff(session.id, 1, "../outside").await,
        Err(Error::PathOutsideWorktree(_))
    ));
    assert!(matches!(
        core.session_turn_changes(session.id, 7).await,
        Err(Error::TurnNotKept { message: 7, .. })
    ));

    // The file as each turn found and left it, read from the checkpoints alone.
    let version = |message, side| core.session_turn_version(session.id, message, "notes.txt", side);
    let text = |text: &str| FileVersion::Text {
        text: text.to_string(),
        truncated: false,
        bytes: text.len() as u64,
        opens: false,
    };
    assert_eq!(
        version(0, VersionSide::Old).await.expect("reads"),
        FileVersion::Absent
    );
    let old = version(1, VersionSide::Old).await.expect("reads");
    assert_eq!(old, text("first\n"));
    let new = version(1, VersionSide::New).await.expect("reads");
    assert_eq!(new, text("second\n"));
    assert!(matches!(
        core.session_turn_version(session.id, 1, "../outside", VersionSide::Old)
            .await,
        Err(Error::PathOutsideWorktree(_))
    ));
    // Nothing but an image or a PDF is opened, and nothing out of the worktree.
    for path in ["notes.txt", "../outside.png"] {
        let opened = core.session_turn_open(session.id, 1, path, VersionSide::New);
        assert!(opened.await.is_err(), "{path}");
    }
    // Who wrote each line, read from the checkpoints and the worktree now.
    let second = by_turns(&[(session.id, 1)]);
    let by_hand = core.task_line_authors("demo", "one", "hand.txt");
    assert_eq!(
        by_hand.await.expect("reads").runs,
        [run(1, 1, LineAuthor::Outside)]
    );
    let notes = core.task_line_authors("demo", "one", "notes.txt");
    assert_eq!(notes.await.expect("reads").runs, [run(1, 1, second)]);
    // Reading them changed nothing of the repository's either.
    assert_eq!(files_under(&fx.repo.join(".git")), repository);
}

fn run(from: u32, to: u32, by: LineAuthor) -> AuthorRun {
    AuthorRun { from, to, by }
}

/// Written during the turns of these sessions that these messages began.
fn by_turns(turns: &[(i64, usize)]) -> LineAuthor {
    let turns = turns
        .iter()
        .map(|&(session, message)| TurnRef { session, message })
        .collect();
    LineAuthor::Turns { turns }
}

#[tokio::test]
async fn each_added_line_is_given_to_the_turn_that_wrote_it_or_to_no_turn() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let task = task(&core).await;
    let mut bus = core.subscribe();
    let first = started(&core, "demo", "one");
    let second = started(&core, "demo", "one");
    let notes = task.worktree_path.join("notes.txt");
    let repository = files_under(&fx.repo.join(".git"));

    // There before any turn: earlier than every checkpoint.
    std::fs::write(&notes, "early\n").expect("writes");
    say(
        &core,
        &mut bus,
        first.id,
        "write: notes.txt = early\na1\na2",
    )
    .await;
    // By hand between the turns: in none of them.
    std::fs::write(&notes, "early\na1\na2\nhand\n").expect("writes");
    let b1 = "write: notes.txt = early\na1\nb1\na2\nhand";
    say(&core, &mut bus, second.id, b1).await;
    // The second session's turn inside the first one's: a checkpoint cannot tell them apart.
    core.session_send(first.id, "slow").expect("sends");
    let q1 = "write: notes.txt = early\na1\nb1\na2\nhand\nq1";
    say(&core, &mut bus, second.id, q1).await;
    core.session_interrupt(first.id).expect("stops");
    turn_end(&mut bus, first.id).await;

    let authors = core
        .task_line_authors("demo", "one", "notes.txt")
        .await
        .expect("reads");
    assert_eq!(
        authors.runs,
        [
            run(1, 1, LineAuthor::Earlier),
            run(2, 2, by_turns(&[(first.id, 0)])),
            run(3, 3, by_turns(&[(second.id, 0)])),
            run(4, 4, by_turns(&[(first.id, 0)])),
            run(5, 5, LineAuthor::Outside),
            run(6, 6, by_turns(&[(first.id, 1), (second.id, 1)])),
        ]
    );
    // Each turn named once, in the order they began, with its session's place and title.
    let words = |id| core.session_turns(id).expect("lists");
    let (first_words, second_words) = (words(first.id), words(second.id));
    let title = |id| core.session(id).expect("exists").title;
    let named: Vec<(i64, usize, String, usize, &str)> = authors
        .turns
        .iter()
        .map(|turn| {
            let words = turn.words.as_str();
            (
                turn.session,
                turn.place,
                turn.title.clone(),
                turn.message,
                words,
            )
        })
        .collect();
    assert_eq!(
        named,
        [
            (
                first.id,
                0,
                title(first.id),
                0,
                first_words[0].words.as_str()
            ),
            (
                second.id,
                1,
                title(second.id),
                0,
                second_words[0].words.as_str()
            ),
            (first.id, 0, title(first.id), 1, "slow"),
            (
                second.id,
                1,
                title(second.id),
                1,
                second_words[1].words.as_str()
            ),
        ]
    );

    // Each of these as git itself compares them.
    deleted_respaced_and_put_back(&core, &mut bus, (first.id, second.id), b1).await;

    // A file no turn touched, and a path out of the worktree.
    std::fs::write(task.worktree_path.join("later.txt"), "x\n").expect("writes");
    let later = core.task_line_authors("demo", "one", "later.txt");
    let later = later.await.expect("reads");
    assert_eq!(later.runs, [run(1, 1, LineAuthor::Outside)]);
    assert_eq!(later.turns, vec![]);
    assert!(matches!(
        core.task_line_authors("demo", "one", "../outside").await,
        Err(Error::PathOutsideWorktree(_))
    ));
    assert_eq!(files_under(&fx.repo.join(".git")), repository);
}

/// Three more turns of sessions `first` and `second`, on from the state of `notes.txt` that
/// [`each_added_line_is_given_to_the_turn_that_wrote_it_or_to_no_turn`] leaves; `b1` is the
/// message whose turn first wrote what the last of them writes back. A line deleted above lines
/// already written: they keep their authors, the line just above the gap too.
async fn deleted_respaced_and_put_back(
    core: &Core,
    bus: &mut Receiver<swarmed_core::SessionEvent>,
    (first, second): (i64, i64),
    b1: &str,
) {
    let notes_authors = || core.task_line_authors("demo", "one", "notes.txt");
    let without_b1 = "write: notes.txt = early\na1\na2\nhand\nq1";
    say(core, bus, first, without_b1).await;
    assert_eq!(
        notes_authors().await.expect("reads").runs,
        [
            run(1, 1, LineAuthor::Earlier),
            run(2, 3, by_turns(&[(first, 0)])),
            run(4, 4, LineAuthor::Outside),
            run(5, 5, by_turns(&[(first, 1), (second, 1)])),
        ]
    );
    // A line changed by a space alone is the later turn's.
    let indented = "write: notes.txt = early\na1\n a2\nhand\nq1";
    say(core, bus, second, indented).await;
    assert_eq!(
        notes_authors().await.expect("reads").runs,
        [
            run(1, 1, LineAuthor::Earlier),
            run(2, 2, by_turns(&[(first, 0)])),
            run(3, 3, by_turns(&[(second, 2)])),
            run(4, 4, LineAuthor::Outside),
            run(5, 5, by_turns(&[(first, 1), (second, 1)])),
        ]
    );
    // The file written back byte for byte as the second session's first turn left it: every
    // line goes back to whoever first wrote it, the deleted b1 too.
    say(core, bus, first, b1).await;
    assert_eq!(
        notes_authors().await.expect("reads").runs,
        [
            run(1, 1, LineAuthor::Earlier),
            run(2, 2, by_turns(&[(first, 0)])),
            run(3, 3, by_turns(&[(second, 0)])),
            run(4, 4, by_turns(&[(first, 0)])),
            run(5, 5, LineAuthor::Outside),
        ]
    );
}

#[tokio::test]
async fn a_blank_line_of_context_keeps_its_space_whatever_git_is_told() {
    let fx = fixture();
    // A blank line where the branch starts, and git told to print such a line empty.
    std::fs::write(fx.repo.join("notes.txt"), "a\n\nb\n").expect("writes");
    git(&fx.repo, &["add", "notes.txt"]);
    git(&fx.repo, &["commit", "--quiet", "-m", "notes"]);
    git(&fx.repo, &["config", "diff.suppressBlankEmpty", "true"]);
    let core = core_with_project(&fx).await;
    task(&core).await;
    let mut bus = core.subscribe();
    let session = started(&core, "demo", "one");
    say(&core, &mut bus, session.id, "write: notes.txt = a\n\nc").await;

    let context = "\n a\n \n-b\n+c";
    let whole = core.task_diff("demo", "one", "notes.txt").await;
    let whole = whole.expect("reads").text;
    assert!(whole.contains(context), "{whole:?}");
    let one_turn = core.session_turn_diff(session.id, 0, "notes.txt").await;
    let one_turn = one_turn.expect("reads").text;
    assert!(one_turn.contains(context), "{one_turn:?}");
    let authors = core.task_line_authors("demo", "one", "notes.txt").await;
    let by = by_turns(&[(session.id, 0)]);
    assert_eq!(authors.expect("reads").runs, [run(3, 3, by)]);
}

#[tokio::test]
async fn a_task_with_no_checkpoints_has_every_line_from_earlier() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let task = task(&core).await;
    std::fs::write(task.worktree_path.join("notes.txt"), "a\nb\n").expect("writes");

    let authors = core
        .task_line_authors("demo", "one", "notes.txt")
        .await
        .expect("reads");
    assert_eq!(authors.runs, [run(1, 2, LineAuthor::Earlier)]);
    assert_eq!(authors.turns, vec![]);
    // Nothing was taken: the task has no store.
    assert!(!fx.paths.checkpoints(task.id).exists());
}

#[tokio::test]
async fn an_untracked_file_too_large_is_left_out_and_said() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let task = task(&core).await;
    let mut bus = core.subscribe();
    let session = started(&core, "demo", "one");
    let size = MAX_UNTRACKED_BYTES + 1;
    let big = std::fs::File::create(task.worktree_path.join("dump.bin")).expect("creates");
    big.set_len(size).expect("grows");

    say(&core, &mut bus, session.id, "write: small.txt = kept").await;

    let changes = core
        .session_turn_changes(session.id, 0)
        .await
        .expect("reads");
    assert_eq!(
        changes.files,
        [change("small.txt", ChangeKind::Added, 1, 0)]
    );
    let skipped: Vec<(&str, u64)> = changes
        .skipped
        .iter()
        .map(|file| (file.path.as_str(), file.bytes))
        .collect();
    assert_eq!(skipped, [("dump.bin", size)]);
    // Never hashed into the store: it holds far less than the file.
    let store = files_under(&fx.paths.checkpoints(task.id));
    let kept: usize = store.values().map(Vec::len).sum();
    assert!(
        (kept as u64) < MAX_UNTRACKED_BYTES / 10,
        "{kept} bytes kept"
    );
}

#[tokio::test]
async fn a_turn_under_way_is_read_up_to_now_and_names_who_else_was_at_work() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let task = task(&core).await;
    let mut bus = core.subscribe();
    let slow = started(&core, "demo", "one");
    let quick = started(&core, "demo", "one");

    core.session_send(slow.id, "slow").expect("sends");
    std::fs::write(task.worktree_path.join("meanwhile.txt"), "x\n").expect("writes");
    let turns = core.session_turns(slow.id).expect("lists");
    assert_eq!(turns.len(), 1);
    assert!(!turns[0].ended);
    let so_far = core.session_turn_changes(slow.id, 0).await.expect("reads");
    assert!(!so_far.ended);
    assert_eq!(
        so_far.files,
        [change("meanwhile.txt", ChangeKind::Added, 1, 0)]
    );

    say(&core, &mut bus, quick.id, "write: quick.txt = done").await;
    let quick_turns = core.session_turns(quick.id).expect("lists");
    assert_eq!(quick_turns[0].beside, ["slow"]);

    core.session_interrupt(slow.id).expect("stops");
    turn_end(&mut bus, slow.id).await;
    let ended = core.session_turns(slow.id).expect("lists");
    assert!(ended[0].ended);
    // The quick session's turn is in the slow one's: the trees cannot tell who wrote it.
    assert_eq!(ended[0].beside, [quick_turns_title(&core, quick.id)]);
    let whole = core.session_turn_changes(slow.id, 0).await.expect("reads");
    let paths: Vec<&str> = whole.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["meanwhile.txt", "quick.txt"]);
}

fn quick_turns_title(core: &Core, id: i64) -> String {
    core.session(id).expect("exists").title
}

#[tokio::test]
async fn a_chat_keeps_no_checkpoints() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let options = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    let chat = core
        .task_new(CHATS, "question", options, &hooks::discard)
        .await
        .expect("makes a chat");
    let mut bus = core.subscribe();
    let session = started(&core, CHATS, &chat.name);
    say(&core, &mut bus, session.id, "write: answer.txt = 42").await;

    assert_eq!(core.session_turns(session.id).expect("lists"), vec![]);
    assert!(!fx.paths.checkpoints(chat.id).exists());
}

#[tokio::test]
async fn removing_a_task_deletes_its_checkpoints() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let task = task(&core).await;
    let mut bus = core.subscribe();
    let session = started(&core, "demo", "one");
    say(&core, &mut bus, session.id, "write: notes.txt = first").await;
    assert!(fx.paths.checkpoints(task.id).exists());

    let options = RemoveOptions {
        force: true,
        delete_branch: false,
    };
    core.task_remove("demo", "one", options, &hooks::discard)
        .await
        .expect("removes");
    assert!(!fx.paths.checkpoints(task.id).exists());
    assert_eq!(core.session_turns(session.id).expect("lists"), vec![]);
}
