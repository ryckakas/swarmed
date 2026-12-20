//! A terminal run's screen, kept by a headless terminal emulator: libghostty-vt, Ghostty's
//! terminal core, through the `ghostty-vt` binding.
//!
//! Its handles may not leave the thread that made them (the C library is not thread-safe), so
//! each run's screen lives on a `std` thread of its own, made with it and fed through a channel
//! in the order the run printed. A handle ([`Screen`]) is that channel's sending end: the
//! thread ends once every handle is gone, the terminal's entry and the run's printing both. A
//! run whose screen's thread cannot start does not start either (`Terminals::begin`).
//! Questions travel the same channel, so an answer is about exactly what was fed before it,
//! and come back on a channel of their own, waited on for [`ANSWER`] at most: a screen that is
//! gone or stuck answers nothing, and whoever asked goes without rather than hangs.
//!
//! It only watches. What a program asks of its terminal (where the cursor is, what terminal
//! it is) the front end answers, so the screen's own answers are dropped with everything else
//! it would set off: a title, a bell, a notification. It refuses clipboard writes, reports no
//! size, and keeps no image sent by kitty's protocol: its storage for them is none, and the
//! front end would not draw one from a redraw anyway. Nothing here writes to disk: the
//! binding's `terminfo` and `shell_integration` modules, which write files into a cache folder,
//! are never called.
//!
//! It keeps about as many lines of history as asked, and never much more than
//! [`HISTORY_BYTES`] of them, whichever comes first: the default 10,000 lines at 80 or 120
//! columns, about 7,300 rows at 250. libghostty drops them a page of rows at a time (about 590
//! rows, or 400 KiB), so up to a page more or fewer are kept.
//!
//! **A redraw** is the formatter's VT output for the whole screen and its history, each line
//! whole so the front end wraps it at its own width, with the state a program set once: its
//! modes (the alternate screen, application keys, mouse reporting, bracketed paste, the hidden
//! cursor), the scrolling region, tab stops, keyboard modes, the cursor, the current style and
//! hyperlink, protection and character sets. Not the working directory, and not the palette:
//! the formatter writes all 256 colours even when no program set one (a test holds this), which
//! would put its defaults in the place of the user's theme.
//!
//! The formatter reaches only the screen that is shown. So while a full-screen program shows
//! the alternate screen, the main screen behind it is drawn first from a copy: a snapshot of
//! the screen, decoded on the same thread, that leaves the alternate screen as the program
//! entered it. Then come that program's switch to the alternate screen and the alternate
//! screen with its state, as above. The screen itself is not touched. Should the copy fail,
//! only the alternate screen is drawn, and the front end's main screen is empty once the
//! program ends. A redraw taken in the middle of an escape sequence ends with what of it was
//! fed (libghostty's continuation), so the piece that comes next completes it. One longer than
//! [`CONTINUATION`] is not kept: the rest of it then reaches the front end as text.
//!
//! **What the agent is told** is what the screen shows, as text, from where it was last told:
//! a tracked row (a mark) at the start of the line the cursor was on then, which follows its
//! line as the screen scrolls. With it are kept the rows above it on the screen and the text
//! from it on, as they were. Next time, the text runs from the mark to the end, starting higher
//! if a row above the mark that is still on the screen changed (a program redrew it), and is
//! nothing if it is what it was (a prompt drawn again). On the alternate screen it is the
//! screen as shown; with no mark, or one whose rows were dropped from the history, it is the
//! whole history. A long line wrapped onto several rows is one line, and only the last
//! [`SHARED_BYTES`] of the text are told, from the start of a line. A resize moves rows and
//! wraps them anew: before it, a row above the mark that changed moves the mark up to it, and
//! after it the rows above the mark are taken again, so a resize alone tells the agent nothing
//! twice. One made while the alternate screen hides them leaves them uncompared until the mark
//! is set again.

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use ghostty_vt::fmt::{Format, Formatter, FormatterOptions};
use ghostty_vt::screen::{Row, Screen as Shown, TrackedGridRef};
use ghostty_vt::selection::Selection;
use ghostty_vt::snapshot;
use ghostty_vt::terminal::{ClipboardWritePolicy, Mode, Point, PointCoordinate, PointSpace};
use ghostty_vt::{Terminal, TerminalOptions};
use pty_process::Size;

/// How much terminal output one message carries to the agent; older output is dropped.
const SHARED_BYTES: usize = 16_000;
/// How long a screen may take to answer before whoever asked goes without.
const ANSWER: Duration = Duration::from_secs(2);
/// The size of a cell in pixels the screen is told. Nothing it keeps depends on it, and the
/// size reports it would answer with are off.
const CELL: (u32, u32) = (8, 16);
/// The longest unfinished escape sequence whose start a redraw can carry. Past it libghostty
/// keeps none of it until it ends, and a redraw taken meanwhile ends without it.
const CONTINUATION: usize = 64 * 1024;
/// The most bytes of history a screen keeps, whatever the lines: every open terminal keeps its
/// own in memory, and a wide one's rows cost much more (10,000 at 250 columns, some 26 MB).
const HISTORY_BYTES: usize = 16_000_000;
/// The modes a program enters the alternate screen with, as they are looked for: the one that
/// saves the cursor first.
const ALTERNATE_MODES: [Mode; 3] = [
    Mode::ALT_SCREEN_SAVE,
    Mode::ALT_SCREEN,
    Mode::ALT_SCREEN_LEGACY,
];

/// How many columns and rows a terminal has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Grid {
    pub(crate) cols: u16,
    pub(crate) rows: u16,
}

impl Grid {
    /// The same size, as a pseudo-terminal is told it.
    pub(crate) fn pty(self) -> Size {
        Size::new(self.rows, self.cols)
    }
}

/// One run's screen: the way to its thread.
#[derive(Debug, Clone)]
pub(super) struct Screen {
    requests: mpsc::Sender<Request>,
}

/// What a screen is fed or asked, in the order it was sent.
enum Request {
    Feed(String),
    Resize(Grid),
    Redraw {
        size: Option<Grid>,
        reply: mpsc::Sender<(String, u64)>,
    },
    Unshared {
        reply: mpsc::Sender<String>,
    },
}

impl Screen {
    /// Starts the screen of a run of `session_id`'s terminal at `size`, on a thread of its own,
    /// keeping about `history` lines that scrolled off its top. An error if the thread cannot
    /// be started.
    pub(super) fn start(session_id: i64, size: Grid, history: usize) -> std::io::Result<Self> {
        let (requests, asked) = mpsc::channel();
        let named = thread::Builder::new().name(format!("screen-{session_id}"));
        // Not joined: the thread ends by itself once every handle is gone.
        drop(named.spawn(move || serve(&asked, size, history))?);
        Ok(Self { requests })
    }

    /// Feeds it what the run printed.
    pub(super) fn feed(&self, text: String) {
        self.send(Request::Feed(text));
    }

    /// Tells it how much room it has.
    pub(super) fn resize(&self, size: Grid) {
        self.send(Request::Resize(size));
    }

    /// Escape sequences that redraw it as it stands, told `size` first if given, and how many
    /// bytes it had been fed when they were taken. Nothing, and none fed, if it does not answer.
    pub(super) fn redraw(&self, size: Option<Grid>) -> (String, u64) {
        let (reply, answer) = mpsc::channel();
        self.send(Request::Redraw { size, reply });
        answer.recv_timeout(ANSWER).unwrap_or_default()
    }

    /// What it shows that the agent was not told yet, as text, which then counts as told.
    /// Nothing if it does not answer.
    pub(super) fn unshared(&self) -> String {
        let (reply, answer) = mpsc::channel();
        self.send(Request::Unshared { reply });
        answer.recv_timeout(ANSWER).unwrap_or_default()
    }

    fn send(&self, request: Request) {
        // An error only means the screen is gone: a reply waited on then never comes.
        self.requests.send(request).ok();
    }
}

/// Keeps a screen until every handle to it is gone, doing what it is asked in turn.
fn serve(asked: &mpsc::Receiver<Request>, size: Grid, history: usize) {
    let Ok(mut screen) = Emulator::new(size, history, HISTORY_BYTES) else {
        return;
    };
    for request in asked {
        screen.answer(request);
    }
}

/// A screen, and where the agent was last told of it, on the screen's own thread.
struct Emulator {
    vt: Terminal,
    /// How many bytes it was fed.
    end: u64,
    /// Whether it was fed anything since the agent was last told.
    fed: bool,
    /// Where what the agent was last told ends.
    mark: Option<Mark>,
}

/// Where what the agent was last told ends, and what the screen showed around it then.
struct Mark {
    /// The first cell of the line the cursor was on, which follows it as the screen scrolls.
    row: TrackedGridRef,
    /// The text of each row above it on the screen; none to compare with once a resize moved
    /// them while the alternate screen hid them.
    above: Option<Vec<String>>,
    /// The text from it to the end.
    tail: String,
}

impl Emulator {
    /// A screen of `size` keeping about `history` lines of history, or `bytes` of them if that
    /// comes first.
    fn new(size: Grid, history: usize, bytes: usize) -> Result<Self, ghostty_vt::Error> {
        let options = TerminalOptions {
            cols: size.cols,
            rows: size.rows,
            max_scrollback: bytes,
        };
        let mut vt = Terminal::new(options)?;
        vt.set_scrollback_max_lines(Some(history))?;
        vt.set_continuation_max_bytes(CONTINUATION)?;
        vt.set_kitty_image_storage_limit(0)?;
        vt.set_clipboard_write_policy(ClipboardWritePolicy::Deny);
        vt.set_size_reports(false);
        Ok(Self {
            vt,
            end: 0,
            fed: false,
            mark: None,
        })
    }

    fn answer(&mut self, request: Request) {
        match request {
            Request::Feed(text) => self.feed(&text),
            Request::Resize(size) => self.resize(size),
            Request::Redraw { size, reply } => {
                // Nobody waiting only means whoever asked gave up.
                reply.send(self.redrawn_at(size)).ok();
            }
            Request::Unshared { reply } => {
                reply.send(self.unshared()).ok();
            }
        }
    }

    fn feed(&mut self, text: &str) {
        self.vt.vt_write(text.as_bytes());
        // Answers to queries and the like: the front end answers for itself.
        self.vt.events().for_each(drop);
        self.end += text.len() as u64;
        self.fed = true;
    }

    /// Tells it `size`, keeping what the agent is told as the module's documentation says.
    fn resize(&mut self, size: Grid) {
        let now = Grid {
            cols: self.vt.cols().unwrap_or(0),
            rows: self.vt.rows().unwrap_or(0),
        };
        if now == size {
            return;
        }
        self.settle_mark();
        // A size it refuses leaves it at the one it had.
        self.vt.resize(size.cols, size.rows, CELL.0, CELL.1).ok();
        self.vt.events().for_each(drop);
        self.retake_above();
    }

    /// Moves the mark up to the topmost row above it that changed since it was set, which a
    /// resize would move and wrap anew, hiding the change.
    fn settle_mark(&mut self) {
        if self.on_alternate() {
            return;
        }
        let Some(mut mark) = self.mark.take() else {
            return;
        };
        let changed = self.changed_above(&mark);
        if changed > 0
            && let Ok(Some(at)) = mark.row.point(PointSpace::Active)
        {
            let point = Point::Active(PointCoordinate {
                x: 0,
                y: at.y - changed,
            });
            // A mark that cannot move stays where it was.
            mark.row.set(&mut self.vt, point).ok();
        }
        self.mark = Some(mark);
    }

    /// Takes the rows above the mark again, where a resize left them; none while the alternate
    /// screen hides them.
    fn retake_above(&mut self) {
        let Some(mark) = &self.mark else {
            return;
        };
        let above = (!self.on_alternate()).then(|| {
            let at = mark.row.point(PointSpace::Active).ok().flatten();
            at.map_or_else(Vec::new, |at| self.rows_above(at.y))
        });
        if let Some(mark) = &mut self.mark {
            mark.above = above;
        }
    }

    /// A redraw, told `size` first if given, with how many bytes it was fed.
    fn redrawn_at(&mut self, size: Option<Grid>) -> (String, u64) {
        if let Some(size) = size {
            self.resize(size);
        }
        (self.redraw(), self.end)
    }

    /// Escape sequences that redraw it as it stands, as the module's documentation says.
    fn redraw(&self) -> String {
        let options = FormatterOptions::new()
            .with_format(Format::Vt)
            .with_unwrap(true)
            .with_modes(true)
            .with_scrolling_region(true)
            .with_tabstops(true)
            .with_keyboard(true)
            .with_cursor(true)
            .with_style(true)
            .with_hyperlink(true)
            .with_protection(true)
            .with_kitty_keyboard(true)
            .with_charsets(true);
        let mut redraw = self.behind_full_screen().unwrap_or_default();
        redraw.push_str(&format(&self.vt, options));
        // Fed whole characters only, so what is unfinished is a sequence's own bytes.
        let unfinished = self.vt.continuation().unwrap_or_default();
        redraw.push_str(&String::from_utf8_lossy(&unfinished));
        redraw
    }

    /// The main screen behind a full-screen program, drawn from a copy that leaves the
    /// alternate screen as the program entered it, then that program's switch to it. None
    /// while the main screen is shown, or if the copy cannot be made.
    fn behind_full_screen(&self) -> Option<String> {
        if !self.on_alternate() {
            return None;
        }
        let entered = ALTERNATE_MODES
            .into_iter()
            .find(|mode| self.vt.mode(*mode) == Ok(true))?;
        let number = entered.value();
        let bytes = snapshot::encode(&self.vt).ok()?;
        let mut copy = snapshot::Decoder::from_slice(&bytes).decode().ok()?;
        // An escape sequence left unfinished would take in what is written next: cancelled.
        if copy.is_vt_ground() != Ok(true) {
            copy.vt_write(b"\x18");
        }
        copy.vt_write(format!("\u{1b}[?{number}l").as_bytes());
        let options = FormatterOptions::new()
            .with_format(Format::Vt)
            .with_unwrap(true)
            .with_cursor(true)
            .with_style(true);
        Some(format(&copy, options) + &format!("\u{1b}[?{number}h"))
    }

    fn on_alternate(&self) -> bool {
        self.vt.active_screen().ok() == Some(Shown::Alternate)
    }

    /// What the agent was not told yet, as the module's documentation says, and marks where
    /// it ends.
    fn unshared(&mut self) -> String {
        if !std::mem::take(&mut self.fed) {
            return String::new();
        }
        if self.on_alternate() {
            return shared(&self.text_from(None));
        }
        let (start, at_mark) = self.news_start();
        let text = self.text_from(Some(start));
        let again = at_mark && self.mark.as_ref().is_some_and(|mark| mark.tail == text);
        self.mark = self.mark_here();
        if again { String::new() } else { shared(&text) }
    }

    /// The row, counted from the top of the history, where what the agent was not told starts,
    /// and whether that is the mark's.
    fn news_start(&self) -> (u32, bool) {
        let Some(mark) = &self.mark else {
            return (0, false);
        };
        let Ok(Some(at)) = mark.row.point(PointSpace::Screen) else {
            return (0, false);
        };
        let changed = self.changed_above(mark);
        (at.y.saturating_sub(changed), changed == 0)
    }

    /// How far above the mark the topmost row on the screen is that changed since it was set,
    /// comparing each row with the one that was as far above it then; none, if none did or
    /// there is nothing to compare with. A row that was not there then changed if it holds
    /// anything. Only while the main screen is shown, whose rows these are.
    fn changed_above(&self, mark: &Mark) -> u32 {
        let Some(above) = &mark.above else {
            return 0;
        };
        let Ok(Some(at)) = mark.row.point(PointSpace::Active) else {
            return 0;
        };
        let then = |distance: usize| {
            let index = above.len().checked_sub(distance)?;
            above.get(index).map(String::as_str)
        };
        let changed = |distance: &u32| {
            let now = self.row_text(at.y - distance);
            then(*distance as usize).unwrap_or_default() != now
        };
        (1..=at.y).filter(changed).max().unwrap_or(0)
    }

    /// A mark at the start of the line the cursor is on, with the rows above it and the text
    /// from it on. None if the screen will not say where its cursor is.
    fn mark_here(&self) -> Option<Mark> {
        let row = self.line_start(u32::from(self.vt.cursor_y().ok()?));
        let point = Point::Active(PointCoordinate { x: 0, y: row });
        let tracked = self.vt.track_grid_ref(point).ok()?;
        let at = tracked.point(PointSpace::Screen).ok()??;
        Some(Mark {
            above: Some(self.rows_above(row)),
            tail: self.text_from(Some(at.y)),
            row: tracked,
        })
    }

    /// The text of each row of the screen above `row`.
    fn rows_above(&self, row: u32) -> Vec<String> {
        (0..row).map(|row| self.row_text(row)).collect()
    }

    /// The first row of the line that `row` of the screen is part of, going back over the rows
    /// a long line wrapped onto.
    fn line_start(&self, mut row: u32) -> u32 {
        let continues = |row: u32| {
            let point = Point::Active(PointCoordinate { x: 0, y: row });
            let found = self.vt.grid_ref(point).and_then(|cell| cell.row());
            found.and_then(Row::is_wrap_continuation) == Ok(true)
        };
        while row > 0 && continues(row) {
            row -= 1;
        }
        row
    }

    /// The text of `row` of the screen.
    fn row_text(&self, row: u32) -> String {
        let last = self.vt.cols().unwrap_or(1).saturating_sub(1);
        let first = self
            .vt
            .grid_ref(Point::Active(PointCoordinate { x: 0, y: row }));
        let end = self
            .vt
            .grid_ref(Point::Active(PointCoordinate { x: last, y: row }));
        let (Ok(first), Ok(end)) = (first, end) else {
            return String::new();
        };
        let selection = Selection::new(first, end, false);
        let options = FormatterOptions::new()
            .with_trim(true)
            .with_selection(&selection);
        format(&self.vt, options)
    }

    /// The text from row `start`, counted from the top of the history, to the end of the
    /// screen; or the screen as shown, with `None`. Wrapped lines are whole, and nothing
    /// trails.
    fn text_from(&self, start: Option<u32>) -> String {
        let options = || FormatterOptions::new().with_unwrap(true).with_trim(true);
        let Some(start) = start else {
            return format(&self.vt, options()).trim_end().to_string();
        };
        let first = self
            .vt
            .grid_ref(Point::Screen(PointCoordinate { x: 0, y: start }));
        let end = self.vt.grid_ref(self.last_cell());
        let (Ok(first), Ok(end)) = (first, end) else {
            return String::new();
        };
        let selection = Selection::new(first, end, false);
        format(&self.vt, options().with_selection(&selection))
            .trim_end()
            .to_string()
    }

    /// The bottom right cell of the screen.
    fn last_cell(&self) -> Point {
        let cols = self.vt.cols().unwrap_or(1);
        let rows = self.vt.rows().unwrap_or(1);
        Point::Active(PointCoordinate {
            x: cols.saturating_sub(1),
            y: u32::from(rows.saturating_sub(1)),
        })
    }
}

/// What `options` make of the screen, or nothing if the formatter fails.
fn format<'t>(vt: &'t Terminal, options: FormatterOptions<'t, '_>) -> String {
    Formatter::new(vt, options)
        .and_then(|mut formatter| formatter.format_alloc())
        .map_or_else(
            |_| String::new(),
            |bytes| String::from_utf8_lossy(&bytes).into_owned(),
        )
}

/// What of `text` the agent is told: its end, from the start of a line.
fn shared(text: &str) -> String {
    last_lines(text.to_string(), SHARED_BYTES)
        .trim()
        .to_string()
}

/// The last `limit` bytes of `text`, starting at a line.
fn last_lines(mut text: String, limit: usize) -> String {
    if text.len() <= limit {
        return text;
    }
    keep_end(&mut text, limit);
    let first_whole_line = text.find('\n').map_or(0, |at| at + 1);
    text.split_off(first_whole_line)
}

/// Drops the start of `text` so that at most `limit` bytes remain.
fn keep_end(text: &mut String, limit: usize) {
    if text.len() <= limit {
        return;
    }
    let mut cut = text.len() - limit;
    while !text.is_char_boundary(cut) {
        cut += 1;
    }
    text.drain(..cut);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emulator(cols: u16, rows: u16) -> Emulator {
        Emulator::new(Grid { cols, rows }, 10_000, HISTORY_BYTES).expect("a screen")
    }

    /// A fresh screen of the same size fed `screen`'s redraw.
    fn restored(screen: &Emulator) -> Emulator {
        let cols = screen.vt.cols().expect("columns");
        let rows = screen.vt.rows().expect("rows");
        let mut fresh = emulator(cols, rows);
        fresh.feed(&screen.redraw());
        fresh
    }

    /// One line ending in a new line for each of `count`, as `line` writes it.
    fn lines(count: usize, line: impl Fn(usize) -> String) -> String {
        (0..count).map(|at| line(at) + "\r\n").collect()
    }

    fn cursor(screen: &Emulator) -> (u16, u16) {
        let vt = &screen.vt;
        (vt.cursor_x().expect("x"), vt.cursor_y().expect("y"))
    }

    fn whole(screen: &Emulator) -> String {
        let options = FormatterOptions::new().with_unwrap(true).with_trim(true);
        format(&screen.vt, options)
    }

    #[test]
    fn a_full_screen_programs_modes_survive_a_redraw() {
        let mut screen = emulator(40, 10);
        screen.feed("$ vim notes\r\n");
        // Alternate screen, application cursor keys, hidden cursor, mouse reporting (SGR) and
        // bracketed paste, then something drawn.
        screen.feed("\u{1b}[?1049h\u{1b}[?1h\u{1b}[?25l\u{1b}[?1000h\u{1b}[?1006h\u{1b}[?2004h");
        screen.feed("\u{1b}[2;5Hhello from vim");
        let fresh = restored(&screen);
        let vt = &fresh.vt;
        assert_eq!(vt.active_screen().expect("a screen"), Shown::Alternate);
        assert!(vt.mode(Mode::DECCKM).expect("a mode"));
        assert!(!vt.is_cursor_visible().expect("the cursor"));
        assert!(vt.mode(Mode::NORMAL_MOUSE).expect("a mode"));
        assert!(vt.mode(Mode::SGR_MOUSE).expect("a mode"));
        assert!(vt.mode(Mode::BRACKETED_PASTE).expect("a mode"));
        assert_eq!(whole(&fresh), whole(&screen));
        assert_eq!(fresh.redraw(), screen.redraw());
    }

    #[test]
    fn history_and_a_frame_redrawn_in_place_survive_a_redraw() {
        let mut screen = emulator(40, 10);
        for line in 0..200 {
            screen.feed(&format!("built {line}\r\n"));
        }
        // An inline frame, drawn again in place inside synchronized output, as Claude Code does.
        screen.feed("\u{1b}[?2026hstatus: frame 0\r\n> \u{1b}[?2026l");
        for frame in 1..30 {
            let redrawn = format!("\u{1b}[?2026h\r\u{1b}[1A\u{1b}[Jstatus: frame {frame}\r\n> ");
            screen.feed(&(redrawn + "\u{1b}[?2026l"));
        }
        let fresh = restored(&screen);
        let shown = whole(&fresh);
        assert_eq!(shown, whole(&screen));
        assert!(shown.starts_with("built 0\nbuilt 1\n"), "{shown}");
        assert_eq!(shown.matches("status: frame").count(), 1, "{shown}");
        assert!(shown.contains("status: frame 29"), "{shown}");
    }

    #[test]
    fn history_is_kept_to_about_the_lines_asked_for() {
        for asked in [100, 1000, 5000] {
            let size = Grid { cols: 80, rows: 24 };
            let mut screen = Emulator::new(size, asked, HISTORY_BYTES).expect("a screen");
            screen.feed(&lines(asked * 3, |line| format!("line {line}")));
            // Dropped a page of rows at a time (about 590 at 80 columns), so up to a page more
            // or fewer than asked.
            let kept = screen.vt.scrollback_rows().expect("rows");
            assert!(kept.abs_diff(asked) <= 600, "{asked}: {kept}");
        }
    }

    #[test]
    fn a_wide_terminals_history_stops_at_the_bytes_asked_for_before_its_lines() {
        let size = Grid {
            cols: 250,
            rows: 24,
        };
        let mut screen = Emulator::new(size, 100_000, 2_000_000).expect("a screen");
        let long = "y".repeat(240);
        screen.feed(&lines(20_000, |line| format!("{line:05} {long}")));
        // Some 2,200 bytes a row at 250 columns, so 2 MB holds about 900 rows, less what is
        // dropped by pages of about 400 KiB.
        let kept = screen.vt.scrollback_rows().expect("rows");
        assert!((300..=1_000).contains(&kept), "{kept}");
    }

    #[test]
    fn a_redraw_ends_where_the_bytes_fed_before_it_end() {
        let screen = Screen::start(1, Grid { cols: 80, rows: 24 }, 1000).expect("a screen");
        screen.feed("$ ls\r\n".to_string());
        // Counted in bytes, as the text is published: "é" is two.
        screen.feed("né".to_string());
        let (replay, end) = screen.redraw(None);
        assert_eq!(end, 9);
        assert!(
            replay.contains("$ ls") && replay.contains("né"),
            "{replay:?}"
        );
        screen.feed("late".to_string());
        let (_, later) = screen.redraw(Some(Grid {
            cols: 100,
            rows: 30,
        }));
        assert_eq!(later, 13);
    }

    #[test]
    fn what_a_program_asks_of_its_terminal_is_not_answered_and_the_clipboard_not_written() {
        let mut screen = emulator(40, 10);
        // Where is the cursor, what terminal is this, and a write to the clipboard.
        screen.feed("\u{1b}[6n\u{1b}[c\u{1b}]52;c;c2VjcmV0\u{7}");
        assert!(!screen.vt.has_events());
        assert_eq!(whole(&screen), "");
        let redraw = screen.redraw();
        assert!(
            !redraw.contains("52;") && !redraw.contains('R'),
            "{redraw:?}"
        );
        assert_eq!(screen.unshared(), "");
    }

    #[test]
    fn a_redraw_leaves_the_palette_to_the_users_theme() {
        let mut screen = emulator(40, 10);
        screen.feed("plain text\r\n");
        // With the palette, all 256 colours are written though no program set one.
        let with_palette = format(
            &screen.vt,
            FormatterOptions::new()
                .with_format(Format::Vt)
                .with_palette(true),
        );
        assert!(with_palette.contains("\u{1b}]4;"), "{with_palette:?}");
        assert!(!screen.redraw().contains("\u{1b}]4;"));
        // Nor one a program set.
        screen.feed("\u{1b}]4;1;rgb:ff/00/00\u{1b}\\");
        assert!(!screen.redraw().contains("\u{1b}]4;"));
    }

    #[test]
    fn a_command_and_its_output_reach_the_agent_once() {
        let mut screen = emulator(80, 24);
        let raw = "\u{1b}]0;title\u{7}\u{1b}[1;32m$\u{1b}[0m ls\r\nDownloading 10%\rDownloading \
                   100%\r\ndone\u{8}\u{8}ne\r\n$ ";
        screen.feed(raw);
        assert_eq!(screen.unshared(), "$ ls\nDownloading 100%\ndone\n$");
        assert_eq!(screen.unshared(), "");
        // Only the prompt drawn again.
        screen.feed("\r\u{1b}[K\u{1b}[1;32m$\u{1b}[0m ");
        assert_eq!(screen.unshared(), "");
        screen.feed("echo hi\r\nhi\r\n$ ");
        assert_eq!(screen.unshared(), "$ echo hi\nhi\n$");
    }

    #[test]
    fn a_frame_redrawn_in_place_reaches_the_agent_once() {
        let mut screen = emulator(80, 24);
        screen.feed("$ build\r\n");
        for step in 0..50 {
            let frame = format!("\u{1b}[?2026h\r\u{1b}[J[{step:02}/49] compiling\r\n");
            screen.feed(&format!("{frame}\u{1b}[1A\u{1b}[?2026l"));
        }
        let told = screen.unshared();
        assert_eq!(told.matches("compiling").count(), 1, "{told}");
        assert!(told.starts_with("$ build\n[49/49] compiling"), "{told}");
    }

    #[test]
    fn rows_a_program_positions_reach_the_agent_as_rows() {
        let mut screen = emulator(40, 6);
        screen.feed("$ top\r\n");
        assert_eq!(screen.unshared(), "$ top");
        screen.feed("\u{1b}[?1049h\u{1b}[H\u{1b}[2J");
        for (row, text) in ["PID  CPU  COMMAND", "101  12%  cargo", "202   3%  zsh"]
            .iter()
            .enumerate()
        {
            screen.feed(&format!("\u{1b}[{};1H{text}", row + 1));
        }
        assert_eq!(
            screen.unshared(),
            "PID  CPU  COMMAND\n101  12%  cargo\n202   3%  zsh"
        );
        // Leaving it, the main screen takes up from where it was last told.
        screen.feed("\u{1b}[?1049l$ ");
        assert_eq!(screen.unshared(), "$");
    }

    #[test]
    fn rows_redrawn_above_the_mark_while_on_the_screen_are_told_again() {
        let mut screen = emulator(40, 10);
        screen.feed("task one: waiting\r\ntask two: waiting\r\n$ ");
        assert_eq!(screen.unshared(), "task one: waiting\ntask two: waiting\n$");
        // The first row changes in place; the second stays.
        screen.feed("\u{1b}7\u{1b}[1;1H\u{1b}[Ktask one: done\u{1b}8");
        assert_eq!(screen.unshared(), "task one: done\ntask two: waiting\n$");
        assert_eq!(screen.unshared(), "");
    }

    #[test]
    fn a_resize_alone_tells_the_agent_nothing_again() {
        let long = format!(" {}", "x".repeat(40));
        let taller = (Grid { cols: 40, rows: 16 }, String::new());
        // Lines wrapped onto two rows at 40 columns fit on one at 60.
        let wider = (Grid { cols: 60, rows: 8 }, long);
        for (size, tail) in [taller, wider] {
            let mut screen = emulator(40, 8);
            screen.feed(&lines(20, |line| format!("line {line:02}{tail}")));
            screen.feed("$ ");
            let told = screen.unshared();
            assert!(told.ends_with(&format!("line 19{tail}\n$")), "{told}");
            screen.resize(size);
            // The prompt drawn again, as a shell does on a resize.
            screen.feed("\r\u{1b}[K$ ");
            assert_eq!(screen.unshared(), "", "{size:?}");
            screen.feed("echo hi\r\nhi\r\n$ ");
            assert_eq!(screen.unshared(), "$ echo hi\nhi\n$", "{size:?}");
        }
    }

    #[test]
    fn a_row_redrawn_above_the_mark_before_a_resize_is_told_after_it() {
        let mut screen = emulator(40, 10);
        screen.feed("task one: waiting\r\ntask two: waiting\r\n$ ");
        assert_eq!(screen.unshared(), "task one: waiting\ntask two: waiting\n$");
        screen.feed("\u{1b}7\u{1b}[1;1H\u{1b}[Ktask one: done\u{1b}8");
        screen.resize(Grid { cols: 50, rows: 12 });
        assert_eq!(screen.unshared(), "task one: done\ntask two: waiting\n$");
        assert_eq!(screen.unshared(), "");
    }

    #[test]
    fn a_redraw_taken_inside_an_escape_sequence_lets_the_next_piece_finish_it() {
        let mut screen = emulator(40, 10);
        screen.feed("hello \u{1b}[38;2;10");
        let mut fresh = restored(&screen);
        let rest = ";20;30mred\u{1b}[0m";
        fresh.feed(rest);
        screen.feed(rest);
        assert_eq!(whole(&fresh), "hello red");
        assert_eq!(whole(&fresh), whole(&screen));
    }

    #[test]
    fn long_output_is_cut_from_a_line_start_and_wrapped_lines_arrive_whole() {
        let mut screen = emulator(20, 5);
        let long = "x".repeat(50);
        screen.feed(&format!("{long}\r\n$ "));
        assert_eq!(screen.unshared(), format!("{long}\n$"));
        for line in 0..2000 {
            screen.feed(&format!("output line {line:04}\r\n"));
        }
        let told = screen.unshared();
        assert!(told.len() <= SHARED_BYTES, "{}", told.len());
        assert!(told.starts_with("output line "), "{told}");
        assert!(told.ends_with("output line 1999"), "{told}");
    }

    #[test]
    fn leaving_the_alternate_screen_after_a_redraw_brings_back_the_main_screen() {
        for mode in ALTERNATE_MODES.map(Mode::value) {
            let mut screen = emulator(40, 6);
            screen.feed(&lines(20, |line| format!("history {line}")));
            screen.feed("$ vim");
            screen.feed(&format!("\u{1b}[?{mode}h\u{1b}[H\u{1b}[2Jfull screen"));
            let mut fresh = restored(&screen);
            assert_eq!(whole(&fresh), "full screen", "{mode}");
            assert_eq!(fresh.redraw(), screen.redraw(), "{mode}");
            let leave = format!("\u{1b}[?{mode}l");
            fresh.feed(&leave);
            screen.feed(&leave);
            let shown = whole(&fresh);
            assert_eq!(shown, whole(&screen), "{mode}");
            assert!(
                shown.starts_with("history 0\nhistory 1\n"),
                "{mode}: {shown}"
            );
            assert!(shown.ends_with("history 19\n$ vim"), "{mode}: {shown}");
            assert_eq!(cursor(&fresh), cursor(&screen), "{mode}");
        }
    }

    #[test]
    fn only_the_end_of_long_output_is_shared_from_a_line_start() {
        let text = "first line\nsecond line\nthird line\n".to_string();
        assert_eq!(last_lines(text.clone(), 14), "third line\n");
        assert_eq!(last_lines(text.clone(), 1000), text);
    }
}
