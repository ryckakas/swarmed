//! What Claude Code remembers of a repository: its memory folder, guessed until a `/memory`
//! screen names it, read and never written.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use swarmed_core::agent::{AgentEvent, Auth};
use swarmed_core::{
    AccountChoice, Attached, CHATS, CLAUDE, Core, Error, NewTaskOptions, SessionEvent,
    SessionOptions, hooks,
};
use tokio::sync::broadcast::Receiver;

use crate::common::{self, core_with_project, fixture, next};

/// Where Claude Code usually keeps what it remembers of the fixture's repository.
fn guessed(fx: &common::Fixture) -> PathBuf {
    let named: String = fx
        .repo
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let home = fx.paths.claude_config.parent().expect("a folder");
    home.join(".claude/projects").join(named).join("memory")
}

/// Writes `text` into `file` of `folder`, last changed `ago` seconds before now.
fn write(folder: &Path, file: &str, text: &str, ago: u64) {
    let path = folder.join(file);
    std::fs::write(&path, text).expect("writes");
    let then = SystemTime::now() - Duration::from_secs(ago);
    let opened = std::fs::File::options().write(true).open(&path);
    opened.expect("opens").set_modified(then).expect("dates");
}

fn files(core: &Core) -> Vec<String> {
    let memories = core.memories("demo").expect("lists").memories;
    memories.into_iter().map(|memory| memory.file).collect()
}

/// A memory folder at the guessed place, with memories, and the files beside them that are
/// none: another kind of file, a folder, a hidden file and a link to a file elsewhere.
fn folder_with_memories(fx: &common::Fixture) -> PathBuf {
    let folder = guessed(fx);
    std::fs::create_dir_all(folder.join("sub")).expect("makes");
    write(&folder, "MEMORY.md", "- [Old](old.md): an old one\n", 500);
    let quoted = "---\nname: \"Old one\"\ndescription: 'Said long ago'\n---\n\nOld.\n";
    write(&folder, "old.md", quoted, 200);
    let nested = "---\nname: new-one\ndescription: >\n  Folded over\n  two lines\nmetadata:\n  type: project\n  name: not this\n---\n\nNew.\n";
    write(&folder, "new.md", nested, 100);
    write(&folder, "bare.md", "No front matter at all.\n", 300);
    write(&folder, "tie-b.md", "b\n", 250);
    write(&folder, "tie-a.md", "a\n", 250);
    write(&folder, "notes.txt", "not a memory\n", 10);
    write(&folder, ".hidden.md", "hidden\n", 10);
    write(&folder.join("sub"), "deeper.md", "deeper\n", 10);
    let elsewhere = fx.repo.join("elsewhere.md");
    std::fs::write(&elsewhere, "secret\n").expect("writes");
    std::os::unix::fs::symlink(&elsewhere, folder.join("link.md")).expect("links");
    folder
}

#[tokio::test]
async fn the_folder_is_guessed_until_claude_code_says_and_holds_nothing_while_it_is_not_there() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let memories = core.memories("demo").expect("lists");
    assert_eq!(memories.folder, guessed(&fx));
    assert!(memories.guessed);
    assert_eq!(memories.memories, []);
    assert!(matches!(
        core.memories("nope"),
        Err(Error::ProjectNotFound(_))
    ));
}

#[tokio::test]
async fn memories_are_listed_index_first_then_newest_by_their_front_matter() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    folder_with_memories(&fx);
    assert_eq!(
        files(&core),
        [
            "MEMORY.md",
            "new.md",
            "old.md",
            "tie-a.md",
            "tie-b.md",
            "bare.md"
        ]
    );
    let listed = core.memories("demo").expect("lists").memories;
    let said: Vec<(&str, &str)> = listed
        .iter()
        .map(|memory| (memory.name.as_str(), memory.description.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            (
                "MEMORY.md",
                "The index Claude Code loads into every session"
            ),
            ("new-one", "Folded over two lines"),
            ("Old one", "Said long ago"),
            ("tie-a", ""),
            ("tie-b", ""),
            ("bare", ""),
        ]
    );
}

#[tokio::test]
async fn a_memory_is_read_whole_and_a_name_that_is_not_one_is_refused() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let folder = folder_with_memories(&fx);
    let text = std::fs::read_to_string(folder.join("new.md")).expect("reads");
    assert_eq!(core.memory("demo", "new.md").expect("reads"), text);

    let outside = fx.repo.join("elsewhere.md");
    let outside = outside.to_string_lossy();
    let refused = [
        "../elsewhere.md",
        outside.as_ref(),
        "sub/deeper.md",
        "./new.md",
        "new.md/",
        "notes.txt",
        ".hidden.md",
        "missing.md",
        "link.md",
        "",
        "..",
    ];
    for file in refused {
        let read = core.memory("demo", file);
        assert!(matches!(read, Err(Error::NoMemory(_))), "{file}: {read:?}");
        let opened = core.memory_open("demo", file);
        assert!(
            matches!(opened, Err(Error::NoMemory(_))),
            "{file}: {opened:?}"
        );
    }
    // Nothing was written into the folder.
    assert_eq!(
        std::fs::read_to_string(folder.join("new.md")).ok(),
        Some(text)
    );
}

/// Makes the chat `name`, as the app does.
async fn chat(core: &Core, name: &str) -> swarmed_core::Task {
    let options = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    core.task_new(CHATS, name, options, &hooks::discard)
        .await
        .expect("makes a chat")
}

#[tokio::test]
async fn a_chat_has_no_memories_to_read() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    chat(&core, "a-question").await;
    assert!(matches!(core.memories(CHATS), Err(Error::NoRepository)));
    let read = core.memory(CHATS, "MEMORY.md");
    assert!(matches!(read, Err(Error::NoRepository)));
}

/// Types `/memory` into session `id` and waits for its screen.
async fn memory_screen(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) {
    let typed = core.session_message(id, "/memory", &Attached::default(), Auth::Subscription);
    typed.expect("is shown");
    loop {
        let heard = next(bus).await;
        let shown =
            matches!(&heard.event, AgentEvent::Screen { command, .. } if command == "memory");
        if heard.session_id == id && shown {
            return;
        }
    }
}

/// A session in a new task of the repository called `name`, with the folder the scripted
/// agent's `/memory` names as its auto-memory folder: one in the task's own.
async fn in_task(core: &Core, name: &str) -> (PathBuf, swarmed_core::Session) {
    let task = core
        .task_new("demo", name, NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let session = core
        .session_new("demo", name, &SessionOptions::default())
        .expect("test setup");
    (task.worktree_path.join(".fake-memory"), session)
}

/// Each project's memory folder as the store holds it, by name.
fn kept(fx: &common::Fixture) -> Vec<(String, Option<String>)> {
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    let mut rows = db
        .prepare("SELECT name, memory_folder FROM projects ORDER BY name")
        .expect("reads");
    let read = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
    let read = read.expect("reads");
    read.collect::<rusqlite::Result<_>>().expect("reads")
}

#[tokio::test]
async fn the_memory_screen_names_where_memories_are_and_keeps_nothing_for_a_chat() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let (named, session) = in_task(&core, "one").await;
    std::fs::create_dir_all(&named).expect("makes");
    write(&named, "MEMORY.md", "- [One](one.md)\n", 20);
    write(&named, "one.md", "---\nname: One\n---\nA memory.\n", 10);

    let mut bus = core.subscribe();
    memory_screen(&core, &mut bus, session.id).await;
    let memories = core.memories("demo").expect("lists");
    assert_eq!(memories.folder, named);
    assert!(!memories.guessed);
    assert_eq!(files(&core), ["MEMORY.md", "one.md"]);
    // It is kept, and goes nowhere else: no event of it is stored.
    let events = core.session_events(session.id).expect("reads");
    let told = format!("{events:?}");
    assert!(!told.contains(".fake-memory"), "{told}");

    let made = chat(&core, "a-question").await;
    let asked = core
        .session_new(CHATS, &made.name, &SessionOptions::default())
        .expect("test setup");
    memory_screen(&core, &mut bus, asked.id).await;
    let demo = named.to_string_lossy().into_owned();
    assert_eq!(
        kept(&fx),
        [(CHATS.to_string(), None), ("demo".to_string(), Some(demo))]
    );
}

#[tokio::test]
async fn a_later_memory_screen_puts_another_folder_in_place_of_the_one_kept() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut bus = core.subscribe();
    let (first, session) = in_task(&core, "one").await;
    memory_screen(&core, &mut bus, session.id).await;
    assert_eq!(core.memories("demo").expect("lists").folder, first);

    let (second, session) = in_task(&core, "two").await;
    memory_screen(&core, &mut bus, session.id).await;
    let memories = core.memories("demo").expect("lists");
    assert_eq!(memories.folder, second);
    assert!(!memories.guessed);
}

#[tokio::test]
async fn a_folder_kept_that_is_gone_holds_nothing_and_is_no_guess() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut bus = core.subscribe();
    let (named, session) = in_task(&core, "one").await;
    std::fs::create_dir_all(&named).expect("makes");
    write(&named, "one.md", "---\nname: One\n---\nA memory.\n", 10);
    memory_screen(&core, &mut bus, session.id).await;
    assert_eq!(files(&core), ["one.md"]);

    std::fs::remove_dir_all(&named).expect("removes");
    let memories = core.memories("demo").expect("lists");
    assert_eq!(memories.folder, named);
    assert!(!memories.guessed);
    assert_eq!(memories.memories, []);
}

#[tokio::test]
async fn only_a_session_on_the_default_account_of_the_repository_says_where_its_memories_are() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let work = fx.paths.data_dir.with_file_name("claude-work");
    core.account_add("work", CLAUDE, &work).expect("adds");
    let (named, on_main) = in_task(&core, "one").await;
    let on_work = SessionOptions {
        account: AccountChoice::Named("work".into()),
        ..SessionOptions::default()
    };
    let on_work = core
        .session_new("demo", "one", &on_work)
        .expect("test setup");
    let mut bus = core.subscribe();

    // Another account keeps memories of its own, which the repository's sessions do not load.
    memory_screen(&core, &mut bus, on_work.id).await;
    let memories = core.memories("demo").expect("lists");
    assert!(memories.guessed);
    assert_eq!(memories.folder, guessed(&fx));
    // The repository's default, the main account, says where its are.
    memory_screen(&core, &mut bus, on_main.id).await;
    let memories = core.memories("demo").expect("lists");
    assert_eq!((memories.folder, memories.guessed), (named, false));
}

#[tokio::test]
async fn the_memory_folder_is_guessed_in_the_default_accounts_directory() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let work = fx.paths.data_dir.with_file_name("claude-work");
    core.account_add("work", CLAUDE, &work).expect("adds");
    core.account_set_default("demo", Some("work"))
        .expect("sets");
    let memories = core.memories("demo").expect("lists");
    assert!(memories.guessed);
    let main_home = fx.paths.claude_config.with_file_name(".claude");
    let folder = guessed(&fx);
    let within = folder
        .strip_prefix(&main_home)
        .expect("under the main account's");
    assert_eq!(memories.folder, work.join(within));
}
