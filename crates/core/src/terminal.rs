//! A shell in the task's worktree for each session, and what of it the agent gets to see.
//!
//! The user types in the terminal as in any other. What happened there since the agent's last
//! turn travels with the user's next message, so the agent can act on a command it asked for
//! without the user pasting anything. Nothing gives an agent a way to type into it.
//!
//! **How its output is kept.** Each run of a terminal feeds what it prints to a headless
//! terminal emulator of its own (`terminal/screen.rs`): libghostty-vt, on a thread of its own,
//! since its handles may not leave the thread that made them. It lives in memory as long as the
//! run's terminal does, and is never written anywhere: output is published and never stored.
//! What it keeps is the screen as a person sees it, every mode a program set, and about as many
//! of the lines that scrolled off its top as the user's `scrollback` in `terminal.json` asked
//! for when the run started (`termconfig.rs`), or never much more than 16 MB of them if that
//! comes first, as it does in a wide terminal (libghostty drops them by whole pages of rows, so
//! up to a page more or fewer are kept). Raw output served both of its uses badly once a
//! program redraws:
//!
//! - **A front end that opens the terminal again** is sent a redraw of it as it stands, at
//!   the front end's size: its history, an inline frame as last drawn, and a full-screen
//!   program with the keys and mouse it asked for, the main screen and its history behind it
//!   for when the program ends.
//! - **The agent is told what the screen shows**, as text, from where it was last told: a
//!   frame a program redrew in place once, and rows it placed as rows.
//!
//! The emulator only watches: what a program asks of its terminal the front end answers, and
//! the emulator writes no clipboard and keeps no image.
//!
//! A session on Claude Code can also open Claude Code itself in a terminal of its own, on the
//! screen of a command that has one only there, such as `/vim`. It runs as the user would
//! start it, with their own sign-in, the session's account's if it has one (`accounts.rs`),
//! and nothing it shows is given to the agent: a screen such
//! as `/usage-credits` shows a balance and card digits. An interactive helper (`helpers.rs`)
//! runs in that same terminal of its session's, started by the core rather than opened by a
//! front end, and is kept with its last screen once it has ended, for the user to read. Neither
//! ever asks its screen for the agent's text.

mod screen;

use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pty_process::{Command, OwnedReadPty, OwnedWritePty, Pty};
use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Child;
use tokio::sync::{broadcast, mpsc, oneshot};

pub(crate) use self::screen::Grid;
use self::screen::Screen;
use crate::accounts::CONFIG_DIR_ENV;
use crate::error::{Error, Result};
use crate::{Core, lock};

/// How many chunks of output a slow front end may fall behind.
const OUTPUT_BUFFER: usize = 4096;
/// How long a program that has ended may be silent before all it printed counts as read.
const LAST_WORDS: Duration = Duration::from_millis(100);

/// A piece of what a session's terminal printed, as published to every front end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TerminalOutput {
    /// The session the terminal belongs to.
    pub session_id: i64,
    /// The text, with the escape sequences a terminal emulator expects.
    pub data: String,
    /// How many bytes the terminal had printed before this piece, since its shell started.
    pub offset: u64,
    /// What runs in it has ended: `data` is empty, and nothing follows.
    pub ended: bool,
    /// Which run of the terminal printed this, as [`TerminalOpened::run`] names it. A piece of
    /// a run that another has since taken the place of may still be on its way.
    pub run: u64,
}

/// A terminal as it stands when a front end opens it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TerminalOpened {
    /// Escape sequences that redraw the terminal as it stands, at the size it was opened at:
    /// its screen, its history and the modes its program set.
    pub replay: String,
    /// How many bytes it had printed when `replay` was taken. A piece of output whose
    /// `offset` is lower is already in the replay; any other came after it.
    pub end: u64,
    /// Which run of the terminal this is: only output of the same run belongs to it.
    pub run: u64,
    /// What ran there has ended: `replay` is all it printed, and nothing follows. Only a
    /// terminal kept once it ended says so (`Terminals::start`); any other is gone by then.
    pub ended: bool,
}

/// What a front end sends to a terminal.
enum Input {
    Typed(String),
    Resized(Grid),
}

/// What a terminal runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Program {
    /// The user's shell, as a login shell.
    Shell,
    /// Claude Code with its screen, opened on `command`, such as `/vim`.
    Claude {
        /// The `claude` executable.
        program: PathBuf,
        /// The command, slash and all.
        command: String,
        /// The configuration directory of the session's account, or `None` for Claude Code's
        /// own sign-in (`accounts.rs`).
        config_dir: Option<PathBuf>,
    },
}

/// What a run of a terminal is, apart from the program it starts.
struct Run {
    session_id: i64,
    program: Option<Program>,
    keeps_ended: bool,
    /// About how many lines that scrolled off its screen it keeps.
    history: usize,
}

/// A running shell: the way to reach it, and its screen.
struct Terminal {
    /// Tells this shell apart from one opened later for the same session.
    run: u64,
    /// What it runs; `None` for a program the core started (`Terminals::start`), which no
    /// front end opens.
    program: Option<Program>,
    /// Dropping this ends the shell.
    input: mpsc::UnboundedSender<Input>,
    screen: Screen,
    /// It stays once what runs there has ended, until it is closed, for its last screen.
    keeps_ended: bool,
    /// What ran there has ended, in one that stays.
    ended: bool,
}

/// Every session's terminal, and the channel their output is published on.
pub(crate) struct Terminals {
    open: Mutex<HashMap<i64, Terminal>>,
    runs: AtomicU64,
    bus: broadcast::Sender<TerminalOutput>,
}

impl Default for Terminals {
    fn default() -> Self {
        Self {
            open: Mutex::default(),
            runs: AtomicU64::new(0),
            bus: broadcast::Sender::new(OUTPUT_BUFFER),
        }
    }
}

impl fmt::Debug for Terminals {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sessions: Vec<i64> = lock(&self.open).keys().copied().collect();
        f.debug_struct("Terminals")
            .field("open", &sessions)
            .finish_non_exhaustive()
    }
}

fn failed(reason: impl fmt::Display) -> Error {
    Error::Terminal(reason.to_string())
}

pub(crate) fn size(cols: u16, rows: u16) -> Grid {
    Grid {
        cols: cols.max(10),
        rows: rows.max(2),
    }
}

/// What a terminal's shell is started with besides the user's own variables, and so an action
/// run in the background too (`action_runs.rs`): the terminal draws 24-bit colour, and tools on
/// macOS colour nothing unless asked.
pub(crate) const SHELL_VARIABLES: [(&str, &str); 3] = [
    ("TERM", "xterm-256color"),
    ("COLORTERM", "truecolor"),
    ("CLICOLOR", "1"),
];

/// Starts `command` in `cwd` on a new pseudo-terminal, and returns a hold on the program's
/// side of it too, for [`pump`] to keep open.
fn start_in(cwd: &Path, size: Grid, command: Command) -> Result<(Pty, OwnedFd, Child)> {
    let (pty, pts) = pty_process::open().map_err(failed)?;
    pty.resize(size.pty()).map_err(failed)?;
    let slave = pts.as_fd().try_clone_to_owned().map_err(failed)?;
    let child = command
        .current_dir(cwd)
        .envs(SHELL_VARIABLES)
        .kill_on_drop(true)
        .spawn(pts)
        .map_err(failed)?;
    Ok((pty, slave, child))
}

/// What starts `program`. Claude Code gets the `PATH` a shell would give it, and none of the
/// variables of Swarmed's own: no credential, and no mark of a Claude Code that Swarmed itself
/// may have been started from, so that it runs as the user's own does in a terminal.
fn command(program: &Program) -> Command {
    match program {
        Program::Shell => {
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
            Command::new(shell).arg("-l")
        }
        Program::Claude {
            program,
            command,
            config_dir,
        } => {
            let started = Command::new(program).arg(command);
            as_the_users(started, config_dir.as_deref())
        }
    }
}

/// `command` with the `PATH` a shell would give it, and none of the variables of Swarmed's
/// own that would decide how Claude Code signs in or behaves: no credential, and no mark of a
/// Claude Code that Swarmed itself may have been started from. With `config_dir`, the
/// configuration directory of an account (`accounts.rs`), it is then set to that one.
pub(crate) fn as_the_users(command: Command, config_dir: Option<&Path>) -> Command {
    let started = command.env("PATH", crate::shellenv::path());
    let started = claude_variables().fold(started, Command::env_remove);
    match config_dir {
        Some(dir) => started.env(CONFIG_DIR_ENV, dir),
        None => started,
    }
}

/// The variables of this process that would decide how Claude Code signs in or behaves.
fn claude_variables() -> impl Iterator<Item = OsString> {
    std::env::vars_os().map(|(name, _)| name).filter(|name| {
        let name = name.to_string_lossy();
        name.starts_with("ANTHROPIC_") || name.starts_with("CLAUDE")
    })
}

/// What a program started in a terminal holds until it has ended, such as a file it reads.
pub(crate) type Held = Box<dyn std::any::Any + Send>;

/// Passes on what is typed until the terminal is closed or the program has ended. Owns the
/// program, and what it holds: when this ends, it is killed if it is still there, and `gone`
/// is told its exit code if it ended by itself, or let go of, which tells [`pump`] either way.
async fn feed(
    mut writer: OwnedWritePty,
    mut input: mpsc::UnboundedReceiver<Input>,
    (mut child, _held): (Child, Held),
    gone: oneshot::Sender<Option<i32>>,
) {
    loop {
        let typed = tokio::select! {
            typed = input.recv() => typed,
            status = child.wait() => {
                // Nobody waiting only means the terminal is no longer followed.
                gone.send(status.ok().and_then(|status| status.code())).ok();
                return;
            }
        };
        let written = match typed {
            Some(Input::Typed(text)) => writer.write_all(text.as_bytes()).await.is_ok(),
            Some(Input::Resized(size)) => writer.resize(size.pty()).is_ok(),
            None => false,
        };
        if !written {
            break;
        }
    }
}

/// One run of a terminal, as [`pump`] publishes it.
struct Printing {
    terminals: Arc<Terminals>,
    session_id: i64,
    run: u64,
    screen: Screen,
    /// How many bytes it printed so far.
    end: u64,
    /// Bytes read that end in the middle of a character.
    pending: Vec<u8>,
    /// Who is told that the run ended, and its exit code if it ended by itself.
    ended: Option<oneshot::Sender<Option<i32>>>,
}

impl Printing {
    /// Feeds `bytes` to the screen and publishes them, as far as they are whole characters.
    fn print(&mut self, bytes: &[u8]) {
        self.pending.extend_from_slice(bytes);
        let data = take_text(&mut self.pending);
        let offset = self.end;
        self.end += data.len() as u64;
        // Counted as the screen counts what it is fed, so a redraw that ends past `offset`
        // holds this piece, and one that ends at it does not.
        self.screen.feed(data.clone());
        let output = TerminalOutput {
            session_id: self.session_id,
            data,
            offset,
            ended: false,
            run: self.run,
        };
        self.terminals.publish(output);
    }

    /// Publishes that the run has ended, and forgets the terminal, or keeps it ended if it is
    /// one that stays, unless another run has taken its place. Whoever follows the run is told
    /// either way, with `code`.
    fn end(mut self, code: Option<i32>) {
        if let Some(ended) = self.ended.take() {
            ended.send(code).ok();
        }
        let ended = TerminalOutput {
            session_id: self.session_id,
            data: String::new(),
            offset: self.end,
            ended: true,
            run: self.run,
        };
        let mut open = lock(&self.terminals.open);
        let current = open.get_mut(&self.session_id);
        let Some(terminal) = current.filter(|terminal| terminal.run == self.run) else {
            return;
        };
        if terminal.keeps_ended {
            terminal.ended = true;
        } else {
            open.remove(&self.session_id);
        }
        // An error only means nobody is listening right now.
        self.terminals.bus.send(ended).ok();
    }
}

/// Publishes what the program prints until it is gone, then that it ended, and forgets the
/// terminal. Once another run has taken the terminal's place, nothing more of this one is
/// published: it would be drawn as the new one's.
///
/// The program's side of the pseudo-terminal, `slave`, is held open until all it printed is
/// read. macOS throws away what is unread when the last holder of that side lets go, so a
/// program that prints and ends at once, with why it could not start for one, would be seen to
/// end without a word. Held open, the reading side never says it is over; `gone` does, and
/// what is printed by then can be read at once.
async fn pump(
    mut printing: Printing,
    (mut reader, slave): (OwnedReadPty, OwnedFd),
    mut gone: oneshot::Receiver<Option<i32>>,
) {
    let mut buffer = [0_u8; 8192];
    let mut code = None;
    loop {
        let read = tokio::select! {
            read = reader.read(&mut buffer) => read,
            ended = &mut gone => {
                code = Some(ended.ok().flatten());
                break;
            }
        };
        match read {
            Ok(read) if read > 0 => printing.print(&buffer[..read]),
            _ => break,
        }
    }
    while let Ok(Ok(read)) = tokio::time::timeout(LAST_WORDS, reader.read(&mut buffer)).await
        && read > 0
    {
        printing.print(&buffer[..read]);
    }
    drop(slave);
    // A terminal that stopped answering before its program was heard to end is given a
    // moment for its exit code.
    let code = match code {
        Some(code) => code,
        None => tokio::time::timeout(LAST_WORDS, gone)
            .await
            .ok()
            .and_then(std::result::Result::ok)
            .flatten(),
    };
    printing.end(code);
}

/// Takes the text at the start of `bytes`, leaving a character that is still arriving.
fn take_text(bytes: &mut Vec<u8>) -> String {
    let whole = bytes.len() - unfinished(bytes);
    let text = String::from_utf8_lossy(&bytes[..whole]).into_owned();
    bytes.drain(..whole);
    text
}

/// How many bytes at the end of `bytes` are the start of a character whose rest has not come
/// yet. A byte that can never be part of text is not waited for: it is passed on as it is.
fn unfinished(bytes: &[u8]) -> usize {
    let cut_short = |held: &usize| {
        let end = std::str::from_utf8(&bytes[bytes.len() - held..]);
        // No length for the error means the bytes ran out in the middle of a character.
        end.is_err_and(|error| error.valid_up_to() == 0 && error.error_len().is_none())
    };
    // A character is four bytes at most, so its start is three at most.
    (1..=bytes.len().min(3)).find(cut_short).unwrap_or(0)
}

impl Terminals {
    /// Publishes `output`, unless another run has taken its terminal's place.
    fn publish(&self, output: TerminalOutput) {
        let open = lock(&self.open);
        let current = open.get(&output.session_id);
        if current.is_some_and(|terminal| terminal.run == output.run) {
            // An error only means nobody is listening right now.
            self.bus.send(output).ok();
        }
    }

    /// The terminal of `session_id` running `program`, told its size, and redrawn as it stands.
    /// It is started in `cwd` if none runs, or if the one that runs runs something else, in
    /// whose place it then is, keeping about `history` lines that scroll off its screen.
    ///
    /// Must be called from within a tokio runtime.
    fn open(
        self: &Arc<Self>,
        session_id: i64,
        (cwd, size): (&Path, Grid),
        program: &Program,
        history: usize,
    ) -> Result<TerminalOpened> {
        let mut open = lock(&self.open);
        let running = open.get(&session_id);
        let same = |terminal: &&Terminal| terminal.program.as_ref() == Some(program);
        if let Some(terminal) = running.filter(same) {
            terminal.input.send(Input::Resized(size)).ok();
            let (screen, run) = (terminal.screen.clone(), terminal.run);
            // Asked with no lock held: its answer may take a moment.
            drop(open);
            let (replay, end) = screen.redraw(Some(size));
            return Ok(TerminalOpened {
                replay,
                end,
                run,
                ended: false,
            });
        }
        let run = Run {
            session_id,
            program: Some(program.clone()),
            keeps_ended: false,
            history,
        };
        let started = self.begin(
            &mut open,
            run,
            (cwd, size),
            (command(program), Box::new(())),
        )?;
        Ok(TerminalOpened {
            run: started.0,
            ..TerminalOpened::default()
        })
    }

    /// Starts `command` in `cwd` as the terminal of `session_id`, in the place of whatever
    /// runs there, holding `held` until it has ended, and keeping about `history` lines that
    /// scroll off its screen. Unlike one a front end opens, it is kept once it has ended, with
    /// its last screen, until it is closed ([`Terminals::close`]). Returns which run it is, and
    /// what is told once it has ended, with its exit code if it ended by itself.
    ///
    /// Must be called from within a tokio runtime.
    pub(crate) fn start(
        self: &Arc<Self>,
        session_id: i64,
        (cwd, size): (&Path, Grid),
        (command, held): (Command, Held),
        history: usize,
    ) -> Result<(u64, oneshot::Receiver<Option<i32>>)> {
        let mut open = lock(&self.open);
        let run = Run {
            session_id,
            program: None,
            keeps_ended: true,
            history,
        };
        self.begin(&mut open, run, (cwd, size), (command, held))
    }

    /// Starts a run of a terminal in the place of whatever runs there, under the lock on the
    /// open terminals, with a screen of its own, and sets it publishing what it prints.
    fn begin(
        self: &Arc<Self>,
        open: &mut HashMap<i64, Terminal>,
        what: Run,
        (cwd, size): (&Path, Grid),
        (command, held): (Command, Held),
    ) -> Result<(u64, oneshot::Receiver<Option<i32>>)> {
        // First, so that nothing starts without the screen it prints to.
        let screen = Screen::start(what.session_id, size, what.history).map_err(failed)?;
        let (pty, slave, child) = start_in(cwd, size, command)?;
        let (reader, writer) = pty.into_split();
        let (input, typed) = mpsc::unbounded_channel();
        let run = self.runs.fetch_add(1, Ordering::Relaxed);
        let terminal = Terminal {
            run,
            program: what.program,
            input,
            screen: screen.clone(),
            keeps_ended: what.keeps_ended,
            ended: false,
        };
        // One this takes the place of ends, as its way in is dropped.
        open.insert(what.session_id, terminal);
        let (gone, is_gone) = oneshot::channel();
        drop(tokio::spawn(feed(writer, typed, (child, held), gone)));
        let (ended, is_ended) = oneshot::channel();
        let printing = Printing {
            terminals: Arc::clone(self),
            session_id: what.session_id,
            run,
            screen,
            end: 0,
            pending: vec![],
            ended: Some(ended),
        };
        drop(tokio::spawn(pump(printing, (reader, slave), is_gone)));
        Ok((run, is_ended))
    }

    /// The terminal of `session_id` redrawn as it stands at `size`, and whether what ran there
    /// has ended; told its size too if it still runs. Starts nothing.
    pub(crate) fn attach(&self, session_id: i64, size: Grid) -> Result<TerminalOpened> {
        let open = lock(&self.open);
        let terminal = open
            .get(&session_id)
            .ok_or(Error::TerminalNotOpen(session_id))?;
        if !terminal.ended {
            terminal.input.send(Input::Resized(size)).ok();
        }
        let (screen, run, ended) = (terminal.screen.clone(), terminal.run, terminal.ended);
        drop(open);
        // Resized even once the run has ended, which nothing else resizes then.
        let (replay, end) = screen.redraw(Some(size));
        Ok(TerminalOpened {
            replay,
            end,
            run,
            ended,
        })
    }

    /// Whether the terminal of `session_id` runs something its front ends did not open
    /// (`Terminals::start`), still or ended.
    pub(crate) fn runs_started(&self, session_id: i64) -> bool {
        let open = lock(&self.open);
        open.get(&session_id)
            .is_some_and(|terminal| terminal.program.is_none())
    }

    /// What the session's terminal shows that the agent was not told yet, as plain text, which
    /// then counts as told. Empty if there is no terminal or nothing changed.
    pub(crate) fn take_unshared(&self, session_id: i64) -> String {
        let screen = lock(&self.open)
            .get(&session_id)
            .map(|terminal| terminal.screen.clone());
        screen.map_or_else(String::new, |screen| screen.unshared())
    }

    /// Ends the session's shell, by letting go of the only way to reach it.
    pub(crate) fn close(&self, session_id: i64) {
        lock(&self.open).remove(&session_id);
    }

    fn send(&self, session_id: i64, input: Input) -> Result<()> {
        let open = lock(&self.open);
        let terminal = open
            .get(&session_id)
            .ok_or(Error::TerminalNotOpen(session_id))?;
        let resized = match &input {
            Input::Resized(size) => Some(*size),
            Input::Typed(_) => None,
        };
        terminal
            .input
            .send(input)
            .map_err(|_| Error::TerminalNotOpen(session_id))?;
        // The screen is told in turn with what the run prints.
        if let Some(size) = resized {
            terminal.screen.resize(size);
        }
        Ok(())
    }
}

impl Core {
    /// Opens the session's terminal, starting the user's shell in the task's worktree if it is
    /// not running, and returns what redraws it as it stands.
    ///
    /// Output goes on being published while the answer travels. A front end that listens
    /// before it asks draws the replay and then every piece from `end` on, and so shows
    /// each piece once.
    ///
    /// Must be called from within a tokio runtime.
    pub fn terminal_open(&self, session_id: i64, cols: u16, rows: u16) -> Result<TerminalOpened> {
        let worktree = self.worktree_of(session_id)?;
        let size = size(cols, rows);
        let history = self.terminal_history();
        self.terminals
            .open(session_id, (&worktree, size), &Program::Shell, history)
    }

    /// The task's worktree, where a session's terminals start, and its actions run in the
    /// background.
    pub(crate) fn worktree_of(&self, session_id: i64) -> Result<PathBuf> {
        let session = self.session(session_id)?;
        let task = self.store().task_by_id(session.task_id)?;
        let task = task.ok_or(Error::SessionNotFound(session_id))?;
        Ok(task.worktree_path)
    }

    /// Types `data` into the session's terminal.
    pub fn terminal_write(&self, session_id: i64, data: &str) -> Result<()> {
        self.terminals
            .send(session_id, Input::Typed(data.to_string()))
    }

    /// Tells the session's terminal how much room it has.
    pub fn terminal_resize(&self, session_id: i64, cols: u16, rows: u16) -> Result<()> {
        self.terminals
            .send(session_id, Input::Resized(size(cols, rows)))
    }

    /// Ends the session's shell, and Claude Code if the session opened it in a terminal.
    /// Does nothing if there is neither.
    pub fn terminal_close(&self, session_id: i64) {
        self.terminals.close(session_id);
        self.claude_terminals.close(session_id);
    }

    /// Opens Claude Code with its screen, on `command`, in a terminal of the session's own:
    /// for a command whose screen Claude Code has only there, such as `vim`, named without its
    /// slash. One the session opened on the same command and that still runs is shown as it
    /// stands; any other is replaced. It starts in the task's worktree as the user would start
    /// it, with their own sign-in, or the session's account's (`accounts.rs`): refused when its
    /// account was removed. Nothing it shows is given to the agent.
    ///
    /// It is a new conversation, never the session's: resuming that would put two Claude Codes
    /// on one conversation. In a new worktree it first asks whether to trust the folder, which
    /// is the user's to answer.
    ///
    /// Must be called from within a tokio runtime.
    pub fn claude_terminal_open(
        &self,
        session_id: i64,
        command: &str,
        (cols, rows): (u16, u16),
    ) -> Result<TerminalOpened> {
        let session = self.session(session_id)?;
        let refused = || Error::NoClaudeScreen(command.to_string());
        // A helper's terminal is its own Claude Code, which a screen would take the place of.
        if session.interactive || !crate::commands::opens_its_screen(&session.agent, command) {
            return Err(refused());
        }
        let backend = self.agents_now().backend(&session.agent)?;
        let program = Program::Claude {
            program: backend.interactive().ok_or_else(refused)?,
            command: format!("/{command}"),
            config_dir: self.session_account_dir(&session)?,
        };
        let worktree = self.worktree_of(session_id)?;
        let size = size(cols, rows);
        let history = self.terminal_history();
        self.claude_terminals
            .open(session_id, (&worktree, size), &program, history)
    }

    /// Types `data` into the Claude Code the session opened.
    pub fn claude_terminal_write(&self, session_id: i64, data: &str) -> Result<()> {
        self.claude_terminals
            .send(session_id, Input::Typed(data.to_string()))
    }

    /// Tells the Claude Code the session opened how much room it has.
    pub fn claude_terminal_resize(&self, session_id: i64, cols: u16, rows: u16) -> Result<()> {
        self.claude_terminals
            .send(session_id, Input::Resized(size(cols, rows)))
    }

    /// Ends the Claude Code the session opened. Does nothing if there is none, or if what runs
    /// there is an interactive helper, which only closing its session ends (`helpers.rs`).
    pub fn claude_terminal_close(&self, session_id: i64) {
        if !self.claude_terminals.runs_started(session_id) {
            self.claude_terminals.close(session_id);
        }
    }

    /// What every Claude Code the sessions opened prints, from now on, and when each ends.
    #[must_use]
    pub fn subscribe_claude_terminals(&self) -> broadcast::Receiver<TerminalOutput> {
        self.claude_terminals.bus.subscribe()
    }

    /// What every session's terminal prints, from now on.
    #[must_use]
    pub fn subscribe_terminals(&self) -> broadcast::Receiver<TerminalOutput> {
        self.terminals.bus.subscribe()
    }
}

/// How many lines a test's terminal keeps that scrolled off its screen.
#[cfg(test)]
const HISTORY: usize = 1000;

/// What `rounds` runs of a program that prints `last words` and ends at once were each heard
/// to print by the time they said they ended.
#[cfg(test)]
async fn last_words_of_each(terminals: &Arc<Terminals>, rounds: i64) -> Vec<String> {
    let mut output = terminals.bus.subscribe();
    let echo = Program::Claude {
        program: PathBuf::from("/bin/echo"),
        command: "last words".to_string(),
        config_dir: None,
    };
    let at = (Path::new("/"), size(80, 24));
    let mut printed = vec![];
    for round in 0..rounds {
        let opened = terminals.open(round, at, &echo, HISTORY).expect("opens");
        printed.push(all_of_a_run(&mut output, (round, opened.run)).await);
    }
    printed
}

/// Everything the run printed, once it has said it ended. Nothing else may be published.
#[cfg(test)]
async fn all_of_a_run(output: &mut broadcast::Receiver<TerminalOutput>, run: (i64, u64)) -> String {
    let mut seen = String::new();
    loop {
        let heard = output.recv().await.expect("published");
        assert_eq!((heard.session_id, heard.run), run);
        seen.push_str(&heard.data);
        if heard.ended {
            return seen;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_split_across_two_reads_is_put_together() {
        let mut bytes = "né".as_bytes()[..2].to_vec();
        assert_eq!(take_text(&mut bytes), "n");
        bytes.push("é".as_bytes()[1]);
        assert_eq!(take_text(&mut bytes), "é");
        let mut binary = vec![0xff, 0xfe, 0xfd, 0xfc, b'a'];
        assert_eq!(take_text(&mut binary).chars().last(), Some('a'));
    }

    #[test]
    fn a_byte_that_is_not_text_does_not_hold_back_what_follows_it() {
        // Latin-1 for é, then a prompt: nothing more will come to complete it.
        let mut bytes = vec![0xe9, b'$', b' '];
        assert_eq!(take_text(&mut bytes), "\u{fffd}$ ");
        assert_eq!(bytes, Vec::<u8>::new());
        // A character cut short after such a byte is still waited for.
        let mut mixed = vec![0xe9, b'a', 0xc3];
        assert_eq!(take_text(&mut mixed), "\u{fffd}a");
        mixed.push(0xa9);
        assert_eq!(take_text(&mut mixed), "é");
    }

    /// A program that stays, as Claude Code does on a screen: `sleep`, for `seconds`.
    fn staying(seconds: &str) -> Program {
        Program::Claude {
            program: PathBuf::from("/bin/sleep"),
            command: seconds.to_string(),
            config_dir: None,
        }
    }

    #[tokio::test]
    async fn a_run_is_shown_again_on_the_same_command_and_replaced_on_another() {
        let terminals = Arc::<Terminals>::default();
        let mut output = terminals.bus.subscribe();
        let at = (Path::new("/"), size(80, 24));
        let first = terminals
            .open(7, at, &staying("60"), HISTORY)
            .expect("opens");
        let again = terminals
            .open(7, at, &staying("60"), HISTORY)
            .expect("is shown again");
        assert_eq!(again.run, first.run);
        let other = terminals
            .open(7, at, &staying("61"), HISTORY)
            .expect("takes its place");
        assert_ne!(other.run, first.run);
        // Another session's is its own.
        let apart = terminals
            .open(8, at, &staying("60"), HISTORY)
            .expect("opens");
        assert_ne!(apart.run, other.run);
        let typed = || Input::Typed("q".to_string());
        terminals.send(7, typed()).expect("types");

        terminals.close(7);
        let closed = terminals.send(7, typed());
        assert!(matches!(closed, Err(Error::TerminalNotOpen(7))));
        terminals.send(8, typed()).expect("types");
        // Neither the one replaced nor the one closed says it ended: whoever shows the
        // terminal by then shows another run, or none.
        tokio::time::sleep(LAST_WORDS * 4).await;
        let heard: Vec<TerminalOutput> = std::iter::from_fn(|| output.try_recv().ok()).collect();
        assert!(heard.iter().all(|piece| !piece.ended), "{heard:?}");
    }

    #[tokio::test]
    async fn what_a_program_prints_as_it_ends_is_published_before_its_end() {
        let terminals = Arc::<Terminals>::default();
        // Often, since what is lost is lost only when the program is gone before it is read.
        let printed = last_words_of_each(&terminals, 20).await;
        let whole = |seen: &String| seen.contains("last words");
        assert!(printed.iter().all(whole), "{printed:?}");
        assert_eq!(terminals.take_unshared(0), "");
    }

    #[tokio::test]
    async fn a_started_program_is_kept_with_its_last_screen_and_its_exit_code_once_it_ends() {
        let terminals = Arc::<Terminals>::default();
        let mut output = terminals.bus.subscribe();
        let script = Command::new("/bin/sh").args(["-c", "printf 'done here'; exit 4"]);
        let at = (Path::new("/"), size(80, 24));
        let (run, ended) = terminals
            .start(9, at, (script, Box::new(())), HISTORY)
            .expect("starts");
        assert_eq!(ended.await.expect("told"), Some(4));
        let printed = all_of_a_run(&mut output, (9, run)).await;
        assert!(printed.contains("done here"), "{printed}");
        assert!(terminals.runs_started(9));
        let opened = terminals.attach(9, size(100, 30)).expect("kept");
        assert!(opened.ended && opened.replay.contains("done here"));
        // A screen a front end opens does not take its place, nor is it typed into.
        let typed = terminals.send(9, Input::Typed("q".to_string()));
        assert!(matches!(typed, Err(Error::TerminalNotOpen(9))));
        terminals.close(9);
        assert!(matches!(
            terminals.attach(9, size(80, 24)),
            Err(Error::TerminalNotOpen(9))
        ));
    }

    #[tokio::test]
    async fn claude_code_in_a_terminal_runs_on_the_accounts_directory_and_nothing_inherited() {
        let terminals = Arc::<Terminals>::default();
        let mut output = terminals.bus.subscribe();
        let at = (Path::new("/"), size(80, 24));
        let printed = "printf '[%s]' \"${CLAUDE_CONFIG_DIR-unset}\"";
        let script = || Command::new("/bin/sh").args(["-c", printed]);
        let work = Path::new("/Users/me/.claude-work");
        let account = as_the_users(script(), Some(work));
        let (run, _) = terminals
            .start(5, at, (account, Box::new(())), HISTORY)
            .expect("starts");
        let said = all_of_a_run(&mut output, (5, run)).await;
        assert!(said.contains("[/Users/me/.claude-work]"), "{said}");
        // On Claude Code's own sign-in, one Swarmed itself was started with is not passed on.
        let (run, _) = terminals
            .start(6, at, (as_the_users(script(), None), Box::new(())), HISTORY)
            .expect("starts");
        let said = all_of_a_run(&mut output, (6, run)).await;
        assert!(said.contains("[unset]"), "{said}");
    }
}
