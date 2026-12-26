//! `swarmed device pair --app`: pairs the phone app, which is not released, with a QR code and the
//! user's yes. What pairing is, and all its logic, is the core's (`phone_pairing.rs` there); this
//! looks at it every second, which is also what keeps it open, says what changed and asks.
//!
//! - **Refused before anything is changed** in an agent's shell, as every pairing is
//!   (`pairing.rs`), and where standard input is no terminal: it has to ask somebody.
//! - **`remote_phone` is turned on,** and said so. `remote_access` is left alone: that one also
//!   opens the server for browsers.
//! - **What stands in the way is said, not decided.** The command goes on until Ctrl-C, since the
//!   user may set it right meanwhile. Each thing is said once until the way is clear again. No relay
//!   yet, or no word from the Swarmed that answers phones, is said only after [`PATIENCE`], since
//!   both take a moment always.
//! - **The code is printed once,** when a relay answers. Its time goes on whatever happens after
//!   that, so a second one on the screen would only look like a new one.
//! - **The question makes the user compare.** It shows the number first and says when no is the
//!   right answer. What the phone calls itself is anyone's choice, and is said to be.
//! - **Only a yes typed under the question counts** ([`Typed`]). What was typed before it is thrown
//!   away, half a line too. Anything but a yes is a no, Enter alone and the end of input among it.
//! - **The question goes when what it asks for has:** its time is over, another pairing was
//!   started, or phones are not answered any more. The command then says so without waiting for
//!   Enter.
//! - **A yes while phones are not answered pairs nobody,** and is not said to be late: it is said
//!   not to have counted, and the question comes again once they are.
//! - **Whatever ends the command without a phone voids the code,** Ctrl-C, SIGTERM, SIGHUP and an
//!   error among it, and it ends with an error that says why. Killed, it cannot: the core then ends
//!   the pairing within half a minute, since nobody looks at it. So it does when this computer
//!   sleeps or the command is paused, which is the first thing to name when a pairing is over.

use std::fs::File;
use std::io::{BufRead, BufReader, IsTerminal};
use std::mem::{Discriminant, discriminant, replace, take};
use std::os::fd::AsFd;
use std::pin::pin;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use jiff::tz::TimeZone;
use rustix::termios::{QueueSelector, tcflush, tcgetwinsize};
use swarmed_core::{
    Core, PairedDevice, PhoneConnection, PhonePairing, PhonePairingStage as Stage, PhoneUnserved,
    Settings,
};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::MissedTickBehavior;

use crate::limits::seconds_now;
use crate::pairing::{QUIET_ZONE, qr_lines};
use crate::times::local;
use crate::{printable, say, serve};

/// How often the pairing is looked at.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// For how many seconds no relay, or no word from the Swarmed that answers phones, is nothing to
/// speak of.
const PATIENCE: i64 = 10;

/// Said when there is nobody to ask.
const NO_TERMINAL: &str = "pairing the phone app asks you to compare a number, and standard input \
                           is no terminal: run it in a terminal of your own";

/// Said first of all.
const NOT_RELEASED: &str = "The phone app is not released: it can only be built from Swarmed's \
                            source, and it is not supported.";

/// Said when this turned the phone app on.
const SWITCHED_ON: &str = "The phone app was off: it is on now. While a phone is paired or a \
                           pairing code waits, this Mac connects to relays on the internet and \
                           listens for phones on every network it is on. Turn it off with \
                           remote_phone = false in settings.toml.";

/// Said once the pairing has begun.
const BEGUN: &str = "The code appears here once a relay answers. Ctrl-C ends this.";

const REMOTE_ACCESS_OFF: &str = "Remote access is off, so no phone can reach this Mac: turn it on \
                                 in Settings → Remote access, or run swarmed serve in another \
                                 terminal, which turns it on.";

const PHONE_APP_OFF: &str = "The phone app was turned off, so no phone can reach this Mac: put \
                             remote_phone = true into settings.toml to go on.";

const NO_HOUSE: &str = "No Swarmed is open to answer the phone: open the app, or run swarmed serve \
                        in another terminal.";

const UNHEARD: &str = "The Swarmed that is open has not noticed this pairing. It is probably an \
                       older version, which cannot pair phones: update it, or quit it and open it \
                       again if it was updated while it ran.";

const CONNECTING: &str = "No relay has answered yet, so no phone can connect: this Mac may be \
                          offline, or its network may block relays. It is tried again by itself.";

/// Said after what stands in the way, once the code is on the screen.
const TIME_GOES_ON: &str = "The code's time goes on meanwhile.";

/// Said in place of that while a question was open.
const QUESTION_GONE: &str = "The question above does not count any more.";

/// Said in place of that when the question had a yes already.
const YES_WAITS: &str = "Your yes did not count: you are asked again once phones can reach this \
                         Mac.";

/// Said before the question that comes again, when what stood in the way was gone by then.
const YES_ASKED_AGAIN: &str = "Your yes did not count, because phones could not reach this Mac at \
                               that moment. So you are asked again.";

const FOR_YOU_ALONE: &str = "The code is for your own phone alone: show it to nobody.";

const KNOWN_ALREADY: &str = "A phone that is paired with this Mac already only takes over its \
                             relays by the code. Nothing is asked here then: press Ctrl-C.";

/// How to try again.
const ANEW: &str = "Run swarmed device pair --app for a new code.";

const REPLACED: &str =
    "another pairing was started, which ended this one: only the newest code counts";

/// Why the command ended when it was told to.
const STOPPED: &str = "ended before a new phone was paired. The code pairs nobody any more";

/// The terminal the pairing is shown and answered in.
struct Terminal {
    /// Where the answer is typed.
    input: File,
    screen: Screen,
    look_every: Duration,
}

/// Where the pairing is shown.
#[derive(Clone, Copy)]
struct Screen {
    /// How many columns and rows it has, if that can be told.
    size: fn() -> Option<(usize, usize)>,
    /// Whether what is printed may have colours.
    coloured: bool,
}

/// Pairs a phone app in this terminal. The caller has made sure that it is the user who asks.
pub(crate) async fn run(core: &Core) -> Result<()> {
    let terminal = Terminal {
        input: File::from(std::io::stdin().as_fd().try_clone_to_owned()?),
        screen: Screen {
            size: size_of_stdout,
            coloured: std::io::stdout().is_terminal(),
        },
        look_every: LOOK_EVERY,
    };
    pair(core, terminal, serve::ended(), say).await
}

fn size_of_stdout() -> Option<(usize, usize)> {
    let size = tcgetwinsize(std::io::stdout()).ok()?;
    let (columns, rows) = (usize::from(size.ws_col), usize::from(size.ws_row));
    // A terminal that does not know its size says none.
    (columns > 0 && rows > 0).then_some((columns, rows))
}

/// Pairs a phone app in `terminal`, printing with `tell`, until a phone is paired, the pairing has
/// ended or `stop` is done.
async fn pair(
    core: &Core,
    terminal: Terminal,
    stop: impl Future<Output = ()>,
    tell: impl Fn(&str),
) -> Result<()> {
    if !terminal.input.is_terminal() {
        bail!(NO_TERMINAL);
    }
    tell(NOT_RELEASED);
    switched_on(core, &tell)?;
    let pairing = core.phone_pairing_start()?;
    let id = pairing.id;
    tell(BEGUN);
    match conducted(core, pairing, terminal, stop, &tell).await {
        Ok(device) => {
            tell(&paired(&device));
            Ok(())
        }
        Err(why) => {
            // Does nothing to one that has ended already.
            core.phone_pairing_end(id).with_context(|| {
                format!(
                    "{why}, but the code could not be voided: it ends by itself within half a minute"
                )
            })?;
            Err(why)
        }
    }
}

/// Turns the phone app on if it is off, and says so.
fn switched_on(core: &Core, tell: &impl Fn(&str)) -> Result<()> {
    let settings = core.settings()?;
    if settings.remote_phone {
        return Ok(());
    }
    core.set_settings(&Settings {
        remote_phone: true,
        ..settings
    })?;
    tell(SWITCHED_ON);
    Ok(())
}

/// Looks at `pairing` until it has ended, says how it stands and asks the user. Gives the phone that
/// was paired, or an error that says why none was.
async fn conducted(
    core: &Core,
    pairing: PhonePairing,
    terminal: Terminal,
    stop: impl Future<Output = ()>,
    tell: &impl Fn(&str),
) -> Result<PairedDevice> {
    let id = pairing.id;
    let mut stop = pin!(stop);
    let mut looks = tokio::time::interval(terminal.look_every);
    looks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut dialogue = Dialogue::of(pairing, terminal.screen);
    let mut typed = Typed::on(terminal.input);
    loop {
        let answer = tokio::select! {
            biased;
            () = &mut stop => bail!(STOPPED),
            line = typed.line(), if dialogue.asks() => Some(is_yes(line.as_deref())),
            _ = looks.tick() => None,
        };
        if let Some(yes) = answer
            && let Some(device) = answered(core, &mut dialogue, yes)?
        {
            return Ok(device);
        }
        let said = match core.phone_pairing_look(id) {
            Ok(stage) => dialogue.at(stage, seconds_now()),
            Err(error) => dialogue.unread(&error),
        };
        for line in &said.lines {
            tell(line);
        }
        match said.next {
            Next::Look => {}
            // Only now that the question is on the screen.
            Next::Hear => typed.forget()?,
            Next::Paired(device) => return Ok(device),
            Next::Over(why) => bail!(why),
        }
    }
}

/// Hands the user's answer on, and gives the phone a yes paired.
fn answered(core: &Core, dialogue: &mut Dialogue, yes: bool) -> Result<Option<PairedDevice>> {
    dialogue.answered(yes);
    Ok(core.phone_pairing_answer(dialogue.pairing.id, yes)?)
}

/// Whether the line typed under the question, if input has not ended, is a yes.
fn is_yes(line: Option<&str>) -> bool {
    line.is_some_and(|line| ["y", "yes"].contains(&line.trim().to_lowercase().as_str()))
}

/// What the user types, heard only from a question on.
struct Typed {
    terminal: File,
    /// None before the first question: until then nothing is read, so that the terminal still has
    /// all of it to throw away.
    lines: Option<UnboundedReceiver<String>>,
}

impl Typed {
    const fn on(terminal: File) -> Self {
        Self {
            terminal,
            lines: None,
        }
    }

    /// Throws away what was typed until now. If it cannot, that is an error, so that nothing typed
    /// earlier is ever taken for an answer.
    fn forget(&mut self) -> Result<()> {
        tcflush(&self.terminal, QueueSelector::IFlush)
            .context("what was typed before the question could not be thrown away")?;
        if let Some(lines) = &mut self.lines {
            std::iter::from_fn(|| lines.try_recv().ok()).for_each(drop);
        } else {
            self.lines = Some(lines_of(self.terminal.try_clone()?));
        }
        Ok(())
    }

    /// The next line, or none once input has ended.
    async fn line(&mut self) -> Option<String> {
        match &mut self.lines {
            Some(lines) => lines.recv().await,
            None => std::future::pending().await,
        }
    }
}

/// The lines typed into `terminal`, read on a plain thread: the command ends without waiting for
/// it, as it would for one of the runtime's.
fn lines_of(terminal: File) -> UnboundedReceiver<String> {
    let (says, lines) = unbounded_channel();
    std::thread::spawn(move || {
        let mut terminal = BufReader::new(terminal);
        while let Some(line) = line_of(&mut terminal)
            && says.send(line).is_ok()
        {}
    });
    lines
}

/// The next line typed, or none once input has ended. One that ends within a line, as by Ctrl-D
/// twice, answers nothing.
fn line_of(terminal: &mut impl BufRead) -> Option<String> {
    let mut line = Vec::new();
    terminal.read_until(b'\n', &mut line).ok()?;
    line.ends_with(b"\n")
        .then(|| String::from_utf8_lossy(&line).into_owned())
}

/// What a look at the pairing comes to.
#[derive(Debug, PartialEq, Eq)]
struct Said {
    lines: Vec<String>,
    next: Next,
}

/// What comes after the lines are printed.
#[derive(Debug, PartialEq, Eq)]
enum Next {
    /// The next look.
    Look,
    /// An answer counts from now on, and the next look comes all the same.
    Hear,
    Paired(PairedDevice),
    /// It has ended without a phone: why.
    Over(String),
}

/// What was said of the code so far.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Code {
    /// It was not printed yet.
    Unseen,
    Shown,
    /// That a phone used it up.
    Scanned,
}

/// What became of the question.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Question {
    /// None is open.
    None,
    Open,
    /// The user said yes to it, and that paired nobody: it came too late, or while phones were not
    /// answered, which the next look says.
    SaidYes,
}

/// What was said of a pairing so far, and so what is new at a look.
struct Dialogue {
    pairing: PhonePairing,
    screen: Screen,
    code: Code,
    question: Question,
    /// What stands in the way, as it was said since the way was last clear.
    in_the_way: Vec<String>,
    /// What stands in the way now, and since when, in seconds since 1970.
    since: Option<(Discriminant<Stage>, i64)>,
}

impl Dialogue {
    const fn of(pairing: PhonePairing, screen: Screen) -> Self {
        Self {
            pairing,
            screen,
            code: Code::Unseen,
            question: Question::None,
            in_the_way: Vec::new(),
            since: None,
        }
    }

    /// Whether a question is open.
    fn asks(&self) -> bool {
        self.question == Question::Open
    }

    /// The user answered the question that is open. After a yes that paired somebody, nothing more
    /// is said here.
    const fn answered(&mut self, yes: bool) {
        self.question = if yes {
            Question::SaidYes
        } else {
            Question::None
        };
    }

    /// What is new now that the pairing stands at `stage`.
    fn at(&mut self, stage: Stage, now: i64) -> Said {
        let (lines, next) = match stage {
            Stage::NotServed(why) => (self.blocked(&stage, unserved(why), 0, now), Next::Look),
            Stage::Unheard => {
                let why = UNHEARD.to_string();
                (self.blocked(&stage, why, PATIENCE, now), Next::Look)
            }
            Stage::NoRelay(ref stands) => {
                let why = no_way_in(stands).unwrap_or_else(|| CONNECTING.to_string());
                (self.blocked(&stage, why, PATIENCE, now), Next::Look)
            }
            Stage::Waits { until } => (self.waits(until - now), Next::Look),
            Stage::Scanned { name, .. } => (self.scanned(&name), Next::Look),
            Stage::Asks {
                name,
                number,
                until,
            } => self.question(&name, &number, until - now),
            Stage::Paired(device) => (Vec::new(), Next::Paired(device)),
            ended => (Vec::new(), Next::Over(self.why_none(&ended))),
        };
        Said { lines, next }
    }

    /// What is new now that how the pairing stands cannot be read. A question that is open stays.
    fn unread(&mut self, error: &swarmed_core::Error) -> Said {
        let why = format!("How the pairing stands cannot be read, which is tried again: {error}");
        let lines = self.once(why).into_iter().collect();
        Said {
            lines,
            next: Next::Look,
        }
    }

    /// Notes that `why` stands in the way at `stage`, and says so once that has lasted for
    /// `patience` seconds. A question that is open is one no more, and a yes to it did not count.
    fn blocked(&mut self, stage: &Stage, why: String, patience: i64, now: i64) -> Vec<String> {
        let kind = discriminant(stage);
        let since = match self.since {
            Some((before, since)) if before == kind => since,
            _ => now,
        };
        self.since = Some((kind, since));
        let what_of_it = match replace(&mut self.question, Question::None) {
            Question::Open => Some(QUESTION_GONE),
            Question::SaidYes => Some(YES_WAITS),
            Question::None if now - since < patience => return Vec::new(),
            Question::None => (self.code == Code::Shown).then_some(TIME_GOES_ON),
        };
        let Some(why) = self.once(why) else {
            return Vec::new();
        };
        std::iter::once(why)
            .chain(what_of_it.map(String::from))
            .collect()
    }

    /// `why`, unless it was said since the way was last clear.
    fn once(&mut self, why: String) -> Option<String> {
        if self.in_the_way.contains(&why) {
            return None;
        }
        self.in_the_way.push(why.clone());
        Some(why)
    }

    /// Notes that nothing stands in the way, and gives whether it was said that something did.
    fn cleared(&mut self) -> bool {
        self.since = None;
        !take(&mut self.in_the_way).is_empty()
    }

    /// The code waits for a phone, for another `left` seconds.
    fn waits(&mut self, left: i64) -> Vec<String> {
        let was_blocked = self.cleared();
        if self.code == Code::Unseen {
            self.code = Code::Shown;
            return self.code(left);
        }
        let again = format!(
            "Phones can reach this Mac again. The code above can be used for {}.",
            lasting(left)
        );
        was_blocked.then_some(again).into_iter().collect()
    }

    /// The code, to be printed once, and what the user has to know of it.
    fn code(&self, left: i64) -> Vec<String> {
        let mut lines = self.qr();
        lines.push(self.pairing.code.clone());
        lines.push(format!(
            "{FOR_YOU_ALONE} It can be used once, within {}.",
            lasting(left)
        ));
        lines.push(KNOWN_ALREADY.to_string());
        lines
    }

    /// The QR code, if the terminal is wide enough for it, and what leads to the text below it.
    fn qr(&self) -> Vec<String> {
        let mut lines = qr_lines(&self.pairing.qr, self.screen.coloured);
        let (wide, high) = (self.pairing.qr.len() + 2 * QUIET_ZONE, lines.len());
        let (columns, rows) = (self.screen.size)().unwrap_or((usize::MAX, usize::MAX));
        if columns < wide {
            return vec![format!(
                "The QR code needs {wide} columns and this terminal has {columns}, so it is left \
                 out. Give the app this text instead:"
            )];
        }
        if rows <= high {
            lines.push(format!(
                "The QR code is {high} lines high: make this window higher to see all of it."
            ));
        }
        lines.push("Scan the QR code with the app, or give it this text:".to_string());
        lines
    }

    /// A phone used the code up. Its number comes once it has called with its own key.
    fn scanned(&mut self, name: &str) -> Vec<String> {
        self.cleared();
        if replace(&mut self.code, Code::Scanned) == Code::Scanned {
            return Vec::new();
        }
        vec![format!(
            "A phone has scanned the code. A number to compare appears here in a moment. The phone \
             calls itself: {}",
            printable(name)
        )]
    }

    /// A phone asks to be paired, and shows `number`. The user can answer for `left` seconds.
    fn question(&mut self, name: &str, number: &str, left: i64) -> (Vec<String>, Next) {
        self.cleared();
        self.code = Code::Scanned;
        let before = replace(&mut self.question, Question::Open);
        if before == Question::Open {
            return (Vec::new(), Next::Look);
        }
        let again = (before == Question::SaidYes).then(|| YES_ASKED_AGAIN.to_string());
        let question = [
            String::new(),
            format!("A phone asks to be paired. Its number is {number}."),
            format!("It calls itself: {}", printable(name)),
            "Anyone can choose that name, so go by the number alone. It has to be on your own phone \
             right now."
                .to_string(),
            "If your phone shows another number, or none, answer no: then somebody else has used \
             the code."
                .to_string(),
            format!(
                "Is {number} on your phone? Type yes and press Enter within {}. Enter alone, or \
                 anything else, is a no. [y/N]",
                lasting(left)
            ),
        ];
        (again.into_iter().chain(question).collect(), Next::Hear)
    }

    /// Why no phone was paired, now that the pairing has ended as `ended`.
    fn why_none(&self, ended: &Stage) -> String {
        let why = match ended {
            Stage::Refused => {
                format!("you said no, so the phone was refused. The code is used up. {ANEW}")
            }
            Stage::Expired => format!("no phone used the code in time. {ANEW}"),
            Stage::Unanswered { name } => format!(
                "a phone scanned the code, and nobody said yes in time. {ANEW} The phone called \
                 itself: {}",
                printable(name)
            ),
            Stage::Replaced => REPLACED.to_string(),
            _ => format!(
                "the pairing is over. This Mac probably slept, or this command was paused, for \
                 about half a minute or longer. It can also be that this Mac's host key is gone. \
                 {ANEW}"
            ),
        };
        let late = if self.question == Question::SaidYes {
            "your yes came too late: "
        } else {
            ""
        };
        format!("no phone was paired: {late}{why}")
    }
}

/// Why nobody answers phones, and what to do about it.
fn unserved(why: PhoneUnserved) -> String {
    match why {
        PhoneUnserved::RemoteAccessOff => REMOTE_ACCESS_OFF,
        PhoneUnserved::PhoneAppOff => PHONE_APP_OFF,
        PhoneUnserved::NoHouse => NO_HOUSE,
    }
    .to_string()
}

/// Why no phone can connect while the way in stands like this, or none if one can or if it is only
/// not known yet.
pub(crate) fn no_way_in(stands: &PhoneConnection) -> Option<String> {
    let when = |since: &i64| local(*since, TimeZone::system());
    match stands {
        PhoneConnection::Off | PhoneConnection::Connecting | PhoneConnection::Relay { .. } => None,
        PhoneConnection::NoRelay { since, why } => Some(format!(
            "No relay has answered since {}, so no phone can connect: {why}. It is tried again by \
             itself.",
            when(since)
        )),
        PhoneConnection::RelayRefuses { since, relay } => Some(format!(
            "The relay {relay} has refused this version of Swarmed since {}, so no phone can \
             connect: update Swarmed. It is tried again by itself.",
            when(since)
        )),
        PhoneConnection::HostKey(why) => Some(format!("No phone can connect: {why}.")),
        PhoneConnection::CouldNotOpen(why) => Some(format!(
            "No phone can connect: {why}. It is tried again every few seconds."
        )),
    }
}

/// How long `seconds` are, as a person reads it: in minutes, and the last one in seconds.
fn lasting(seconds: i64) -> String {
    match seconds {
        ..=1 => "1 second".to_string(),
        2..60 => format!("{seconds} seconds"),
        60 => "1 minute".to_string(),
        // One that has begun counts: the first look comes a moment after the time began.
        _ => format!("{} minutes", (seconds + 59) / 60),
    }
}

/// What is said of the phone that was paired.
fn paired(device: &PairedDevice) -> String {
    let id = device.id;
    format!(
        "Paired, as device {id}: {}\nIf you lose the phone, run swarmed device revoke {id} at once.",
        printable(&device.name)
    )
}

#[cfg(test)]
mod tests;
