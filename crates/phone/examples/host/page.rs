//! The page and all that it asks for, as a real host gives them to a phone that it has paired with
//! (`crates/serve/src/phone/requests`): the UI's files, the answers to calls, and what happens.
//!
//! **What a phone sends is only ever looked up,** in what was read as this started. A path at the
//! door for files is a name among the UI's files. A command is a name among the made-up answers, or
//! one of the few that [`Page::does`] itself, all of which change something in memory at most. So
//! nothing that a phone can ask for leads to the disk, or to a program. A view that it hands over is
//! kept in memory, and given back to that phone alone (`views.rs`).

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::future::pending;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use iroh::endpoint::Connection;
use serde_json::{Value, json};
use swarmed_protocol::{
    CameOf, CloseCode, Door, EventLine, Method, PRESS_PATH, Press, RequestHead, VIEWS_ADDRESS,
    frame,
};
use tokio::sync::broadcast::{Receiver, error::RecvError};
use tokio::sync::{oneshot, watch};
use tokio::task::JoinSet;
use tokio::time::{interval, sleep};

use crate::life::{Life, seconds};
use crate::made_up::MadeUp;
use crate::moods::Mood;
use crate::pictures;
use crate::presses::{self, Presses};
use crate::reply::{Reply, head_of_events};
use crate::talk::Talk;
use crate::ui::{Ui, name_of};
use crate::views::{self, Views};
use crate::way_out::WayOut;
use crate::{Key, VERSION, Went, say};

pub(crate) const USAGE: &str = "it takes no argument, or --name NAME, or --ui FOLDER --calls \
                                FOLDER, and then --next-ui FOLDER too";

/// The headers that a request is refused for, as they would say who asks.
const NEVER_COUNT: [&str; 3] = ["origin", "cookie", "authorization"];

/// The largest body that a call may have.
const MOST_BODY: usize = 8 * 1024 * 1024;

const PING_EVERY: Duration = Duration::from_secs(15);

/// How long the answer to a press takes once the stand-in is slow: long enough to put the app away
/// and have Android end it.
const SLOW: Duration = Duration::from_secs(20);

/// How long it then takes to say what came of a press: long enough to read what the page says
/// meanwhile.
const FINDS_OUT: Duration = Duration::from_secs(6);

/// The commands that are answered from what goes on or is sent, and not from a file.
const LIVE: [&str; 11] = [
    "overview",
    "session_events",
    "session_allow",
    "session_deny",
    "session_send",
    "session_enqueue",
    "session_images_keep",
    "task_start",
    "view_put",
    "view_rule",
    "session_app_call",
];

/// In what a call is answered with that waits for the user, the field that says for what: the
/// session, the permission request and the tool. No phone is told it ([`Page::settled`]).
const WAITS_FOR: &str = "waits_for";

/// The commands that a real host runs one after another (`crates/serve/src/table.rs`), so that the
/// page sends the next only once the one before is answered.
pub(crate) const ORDERED: [&str; 24] = [
    "roles",
    "session_enqueue",
    "session_queue_edit",
    "session_queue_hold",
    "session_queue_let_go",
    "session_tell_now",
    "session_mark_read",
    "session_allow",
    "session_deny",
    "session_answer",
    "config_answer",
    "session_interrupt",
    "session_configure",
    "session_new",
    "session_rename",
    "session_pin",
    "session_snooze",
    "session_close",
    "session_reopen",
    "task_undone",
    "view_put",
    "view_rule",
    "app_put",
    "attachments_root",
];

/// What a phone can see and do.
pub(crate) struct Page {
    /// The UI, and the one that takes its place when the host is updated.
    uis: Vec<Arc<Ui>>,
    made_up: MadeUp,
    life: Life,
    presses: Presses,
    views: Views,
    links: watch::Sender<Links>,
    /// Whether every link ends as soon as a phone asks for the overview.
    drops_early: AtomicBool,
}

/// What every link follows, and ends with as soon as it is another.
#[derive(Default)]
struct Links {
    /// Which of the UIs is given out.
    ui: usize,
}

/// One link of a phone that is in.
pub(crate) struct Visit {
    page: Arc<Page>,
    phone: Key,
    /// The UI that the phone was told of as it came, which stays the same for all of the link.
    ui: Arc<Ui>,
    links: watch::Receiver<Links>,
    /// How the stand-in is for as long as this link lasts.
    mood: Mood,
    way_out: WayOut,
    /// Dropped to end the events that the phone follows, of which a link has one stream.
    follows: Mutex<Option<oneshot::Sender<()>>>,
}

/// What a request comes to.
enum Given {
    Whole(Reply),
    Events,
    /// The phone goes off the list.
    Off,
}

impl Page {
    /// The page from the folders that `arguments` name, or none if there are no arguments.
    pub(crate) fn asked_for(
        mut arguments: impl Iterator<Item = OsString>,
    ) -> Result<Option<Self>, String> {
        let (mut ui, mut calls, mut next_ui) = (None, None, None);
        while let Some(name) = arguments.next() {
            let folder = match name.to_str() {
                Some("--ui") => &mut ui,
                Some("--calls") => &mut calls,
                Some("--next-ui") => &mut next_ui,
                _ => return Err(USAGE.to_owned()),
            };
            *folder = Some(PathBuf::from(arguments.next().ok_or(USAGE)?));
        }
        match (ui, calls) {
            (None, None) if next_ui.is_none() => Ok(None),
            (Some(ui), Some(calls)) => {
                let next = next_ui.map(|folder| Ui::read(&folder)).transpose()?;
                let made_up = MadeUp::read(&calls, seconds())?;
                Self::new(Ui::read(&ui)?, next, made_up).map(Some)
            }
            _ => Err(USAGE.to_owned()),
        }
    }

    pub(crate) fn new(ui: Ui, next: Option<Ui>, mut made_up: MadeUp) -> Result<Self, String> {
        if next
            .as_ref()
            .is_some_and(|next| next.fingerprint() == ui.fingerprint())
        {
            return Err("Both UIs have the same fingerprint, so that neither is another".into());
        }
        let life = Life::new(made_up.takes("overview"), &made_up.takes("session_events"))?;
        Ok(Self {
            uis: [Some(ui), next]
                .into_iter()
                .flatten()
                .map(Arc::new)
                .collect(),
            made_up,
            life,
            presses: Presses::new(),
            views: Views::default(),
            links: watch::Sender::default(),
            drops_early: AtomicBool::new(false),
        })
    }

    /// Does what `word` says, if it is one for the page, and gives what there is to say of it.
    pub(crate) fn hears(&self, word: &str) -> Option<&'static str> {
        match word {
            "ask" => Some(self.asks()),
            "update" => Some(self.updates()),
            "drop" => Some(self.drops()),
            "early" => Some(self.drops_early()),
            "large" => Some(self.has_a_past()),
            "many" => Some(self.says_much()),
            _ => None,
        }
    }

    fn asks(&self) -> &'static str {
        if self.life.asks() {
            "A session asks for permission."
        } else {
            "No session is idle, so none asks."
        }
    }

    /// Goes over to the other UI, as a host does that was updated and has started again.
    fn updates(&self) -> &'static str {
        if self.uis.len() < 2 {
            return "There is no other UI. Start this with --next-ui to have one.";
        }
        self.presses.begins_anew();
        self.links
            .send_modify(|links| links.ui = (links.ui + 1) % self.uis.len());
        "Every link is ended, and the phones find the other UI as they come again."
    }

    fn drops(&self) -> &'static str {
        // It is taken for another state, though it is the same.
        self.links.send_modify(|_| {});
        "Every link is ended. The phones come again by themselves."
    }

    fn drops_early(&self) -> &'static str {
        self.drops_early.store(true, Ordering::Relaxed);
        "Every link ends as a phone next asks for the overview, which is among the first it reads."
    }

    fn has_a_past(&self) -> &'static str {
        if self.life.has_a_past() {
            // Whoever has read the conversation reads it anew.
            self.drops();
            "The first conversation has a long past, and every link is ended, so that it is read anew."
        } else {
            "There is no conversation."
        }
    }

    fn says_much(&self) -> &'static str {
        if self.life.says_much() {
            "The first session has said a great deal at once."
        } else {
            "There is no session."
        }
    }

    /// Has the made-up conversation go on, for as long as this is polled.
    pub(crate) async fn goes_on(&self) {
        self.life.goes_on().await;
    }

    /// Begins a link of `phone`, which can leave by `way_out`, while the stand-in is in this `mood`.
    pub(crate) fn visited_by(self: &Arc<Self>, phone: Key, way_out: WayOut, mood: Mood) -> Visit {
        let mut links = self.links.subscribe();
        // Seen at the same moment as the UI is, so that no update in between is missed.
        let ui = links.borrow_and_update().ui;
        Visit {
            page: Arc::clone(self),
            phone,
            ui: Arc::clone(&self.uis[ui]),
            links,
            mood,
            way_out,
            follows: Mutex::default(),
        }
    }

    pub(crate) fn commands(&self) -> BTreeSet<&str> {
        self.made_up.commands().chain(LIVE).collect()
    }

    /// Does `command` for `phone`, or gives its made-up answer.
    fn does(&self, phone: Key, command: &str, asked: &Value) -> Reply {
        let id = asked["id"].as_i64().unwrap_or_default();
        let text = |name: &str| asked[name].as_str().unwrap_or_default();
        let answer = match command {
            "overview" => Ok(self.life.overview()),
            "session_events" => self.life.history(id, asked["waiting"] == true),
            "session_allow" | "session_deny" => {
                let allowed = command == "session_allow";
                let done = self.life.answers(id, text("requestId"), allowed);
                done.map(|()| Value::Null)
            }
            "session_send" => self.life.hears(id, text("text")).map(|()| Value::Null),
            // With what waits after it: nothing, since the message is in the conversation at once.
            "session_enqueue" => self.life.hears(id, text("text")).map(|()| json!([])),
            "session_images_keep" => self.measures(id, asked),
            "task_start" => {
                let prompt = asked["start"]["prompt"].as_str().unwrap_or_default();
                self.life.starts(text("project"), text("name"), prompt)
            }
            "view_put" => self.views.puts_a_view(phone, &asked["document"]),
            "view_rule" => self.views.rules(phone, &asked["found"]),
            "app_put" => self.views.puts_an_app(phone, asked, &self.made_up),
            "session_app_call" => self.asks_for_an_app(id, text("tool"), &asked["arguments"]),
            _ => {
                let made_up = self.made_up.answer(command, asked);
                made_up.unwrap_or_else(|| Err("Nothing is made up for this.".to_owned()))
            }
        };
        answered(answer)
    }

    /// Has the session `id` ask whether its app may call `tool`, and gives what the call waits for.
    fn asks_for_an_app(&self, id: i64, tool: &str, input: &Value) -> Result<Value, String> {
        // Refused before anybody is asked, if it is no tool of the app's.
        views::called(tool, true)?;
        let named = format!("mcp__tides__{tool}");
        let request = self.life.asks_for_an_app(id, &named, input)?;
        Ok(json!({ WAITS_FOR: { "session": id, "request": request, "tool": tool } }))
    }

    /// The same as `reply`, or, if that waits for the user, what comes of it once they have answered.
    async fn settled(&self, reply: Reply) -> Reply {
        let said = reply.said();
        let waits_for = &said[WAITS_FOR];
        let (Some(id), Some(request)) =
            (waits_for["session"].as_i64(), waits_for["request"].as_str())
        else {
            return reply;
        };
        let allowed = self.life.decided(id, request).await;
        let tool = waits_for["tool"].as_str().unwrap_or_default();
        answered(views::called(tool, allowed))
    }

    /// Says how large the pictures are for a message to the session `id`, and gives where they would
    /// be if they were kept.
    fn measures(&self, id: i64, asked: &Value) -> Result<Value, String> {
        let sizes = pictures::sizes(asked)?;
        self.life.history(id, true)?;
        if !sizes.is_empty() {
            say(&pictures::said(&sizes));
        }
        Ok(json!(pictures::paths(id, sizes.len())))
    }
}

/// What a call is answered with that came to `answer`.
fn answered(answer: Result<Value, String>) -> Reply {
    answer.map_or_else(
        |refused| Reply::refused(422, &refused, None),
        |answer| Reply::json(200, &answer),
    )
}

impl Visit {
    /// The fingerprint of the UI that this link's phone is given.
    pub(crate) fn fingerprint(&self) -> String {
        self.ui.fingerprint().to_owned()
    }

    /// Answers what the phone asks for until it is gone, or the link is to end.
    pub(crate) async fn serves(self, connection: &Connection) -> Went<()> {
        let mut links = self.links.clone();
        let visit = Arc::new(self);
        // Dropped with this, which ends them all.
        let mut at_work = JoinSet::new();
        loop {
            tokio::select! {
                biased;
                _ = links.changed() => return Err(CloseCode::Going),
                Some(_) = at_work.join_next() => {}
                asked = Talk::asked(connection) => {
                    at_work.spawn(Arc::clone(&visit).answers(asked?));
                }
            }
        }
    }

    async fn answers(self: Arc<Self>, mut talk: Talk) -> Went<()> {
        let head = talk.hears(frame::REQUEST_HEAD).await?;
        let given = if let Ok(head) = RequestHead::read(&head) {
            self.given(head, &mut talk).await
        } else {
            let said = "This Swarmed cannot read what the phone app asked for.";
            Err(Reply::refused(400, said, None))
        };
        match given {
            Ok(Given::Whole(reply)) | Err(reply) => talk.gives(reply).await,
            Ok(Given::Events) => {
                self.tells(talk).await;
                Ok(())
            }
            Ok(Given::Off) => {
                self.way_out.clone().lets_out(talk);
                Ok(())
            }
        }
    }

    async fn given(&self, head: RequestHead, talk: &mut Talk) -> Result<Given, Reply> {
        let for_a_view = head.door == Door::View;
        let given = self.at_its_door(head, talk).await;
        let lists_nothing = self.mood == Mood::ListsNothing;
        match given {
            Err(refused) if for_a_view && !lists_nothing => Err(views::refused(refused)),
            Ok(Given::Whole(view)) if for_a_view && lists_nothing => {
                Ok(Given::Whole(views::without_a_list(view)))
            }
            given => given,
        }
    }

    async fn at_its_door(&self, head: RequestHead, talk: &mut Talk) -> Result<Given, Reply> {
        if head.headers.keys().any(|name| never_counts(name)) {
            let said = "A phone is known by its key alone: a request with an origin, a cookie or \
                        a token is refused.";
            return Err(Reply::refused(403, said, None));
        }
        match (head.door, head.method) {
            (Door::File, Method::Get) => {
                let file = self.ui.file(&head.path).ok_or_else(Reply::nothing_here)?;
                let is_huge =
                    self.mood == Mood::Huge && self.ui.first_script() == Some(name_of(&head.path));
                Ok(Given::Whole(file.huge_if(is_huge)))
            }
            (Door::File | Door::View, Method::Post | Method::Unknown) => Err(other_way("GET")),
            (Door::Call, _) => self.called(head, talk).await,
            (Door::Leave, _) => self.way_out.takes(&head).map(|()| Given::Off),
            (Door::View, Method::Get) => {
                let view = self.page.views.given(&self.phone, &head.path);
                view.map(Given::Whole).ok_or_else(Reply::nothing_here)
            }
            (Door::Push | Door::Unknown, _) => Err(Reply::nothing_here()),
        }
    }

    async fn called(&self, head: RequestHead, talk: &mut Talk) -> Result<Given, Reply> {
        let command = head.path.strip_prefix("/api/call/");
        let reply = match (head.method, head.path.as_str(), command) {
            (Method::Post, _, Some(command)) => {
                let reply = self.runs(command, (head.length, head.press), talk).await?;
                // Not the listing, by which a phone looks whether its link still works.
                reply.huge_if(self.mood == Mood::Huge)
            }
            (Method::Get, "/api", _) => self.listing(),
            (Method::Get, "/api/events", _) => return Ok(Given::Events),
            (Method::Post, PRESS_PATH, _) => self.came_of(head.press).await?,
            (Method::Unknown, ..) => return Err(other_way("GET and POST")),
            _ => return Err(Reply::nothing_here()),
        };
        Ok(Given::Whole(reply.packed()))
    }

    /// What a phone may ask for, as `GET /api` says it.
    fn listing(&self) -> Reply {
        let commands = self.page.commands().into_iter();
        let commands: Value = commands
            .map(|name| json!({ "name": name, "ordered": ORDERED.contains(&name) }))
            .collect();
        let listing = json!({
            "version": VERSION, "commands": commands, "max_body_bytes": MOST_BODY,
            "ui": self.ui.fingerprint(), "run": self.page.presses.run(), "views": null,
            "views_address": VIEWS_ADDRESS,
        });
        Reply::json(200, &listing)
    }

    async fn came_of(&self, press: Option<Press>) -> Result<Reply, Reply> {
        let press = press.filter(Press::key_fits);
        let press = press.ok_or_else(presses::unreadable)?;
        if self.mood == Mood::Slow {
            sleep(FINDS_OUT).await;
        }
        let mut came = self.page.presses.came_of(self.phone, &press);
        if let CameOf::Done { status, answer } = &mut came {
            let reply = self.page.settled(Reply::json(*status, answer)).await;
            (*status, *answer) = (reply.status(), reply.said());
        }
        Ok(Reply::json(200, &json!(came)))
    }

    /// Runs `command`, only once if the request names the press it is.
    async fn runs(
        &self,
        command: &str,
        (length, press): (u64, Option<Press>),
        talk: &mut Talk,
    ) -> Result<Reply, Reply> {
        if !self.page.commands().contains(command) {
            let said = format!("There is no command `{command}`.");
            return Err(Reply::refused(404, &said, None));
        }
        if press.as_ref().is_some_and(|press| !press.key_fits()) {
            return Err(presses::unreadable());
        }
        let body = body(length, talk).await?;
        let asked = arguments(&body)?;
        if command == "overview" && self.page.drops_early.swap(false, Ordering::Relaxed) {
            self.page.drops();
            // It is never answered: this goes with the link.
            return pending().await;
        }
        let does = || self.page.does(self.phone, command, &asked);
        let Some(press) = press else {
            return Ok(self.page.settled(does()).await);
        };
        let what = (command, body.as_slice());
        let pressed = self.page.presses.once(self.phone, &press, what, does);
        if let Some(done) = pressed.done {
            say(&done.said(command));
        }
        if self.mood == Mood::Slow {
            // It can be asked after by now, and is found done.
            sleep(SLOW).await;
        }
        Ok(self.page.settled(pressed.reply).await)
    }

    /// Tells the phone what happens, until it is gone or asks for the events anew.
    async fn tells(&self, mut talk: Talk) {
        let (goes_on, anew) = oneshot::channel();
        let before = self
            .follows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(goes_on);
        drop(before);
        let events = self.page.life.listens();
        tokio::select! {
            biased;
            _ = anew => {}
            _ = told(&mut talk, events) => {}
        }
        talk.breaks_off();
    }
}

/// Writes a line for each of `events`, and a ping now and then. It ends once the phone is gone.
async fn told(talk: &mut Talk, mut events: Receiver<Value>) -> Went<()> {
    talk.says(head_of_events().framed()).await?;
    let mut pings = interval(PING_EVERY);
    loop {
        let line = tokio::select! {
            biased;
            _ = pings.tick() => EventLine::Ping(milliseconds()),
            event = events.recv() => match event {
                Ok(event) => EventLine::Session(event),
                Err(RecvError::Lagged(_)) => EventLine::Lagged(true),
                Err(RecvError::Closed) => return Ok(()),
            },
        };
        talk.writes(format!("{}\n", json!(line)).as_bytes()).await?;
    }
}

/// The body of a call, `length` bytes as its head says.
async fn body(length: u64, talk: &mut Talk) -> Result<Vec<u8>, Reply> {
    let length = usize::try_from(length)
        .ok()
        .filter(|length| *length <= MOST_BODY);
    let length = length.ok_or_else(|| {
        let said = "That is more than this server takes at once: 8 MB.";
        Reply::refused(413, said, None)
    })?;
    talk.reads(length).await.map_err(|_| {
        let said = "Not all of this arrived, so nothing was done.";
        Reply::refused(400, said, None)
    })
}

fn arguments(body: &[u8]) -> Result<Value, Reply> {
    if body.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(body).map_err(|error| {
        let said = format!("The arguments are not JSON: {error}");
        Reply::refused(400, &said, None)
    })
}

/// `405`: only `taken` is.
fn other_way(taken: &str) -> Reply {
    Reply::refused(405, &format!("Only {taken} is taken here."), None)
}

fn never_counts(name: &str) -> bool {
    let name = name.trim();
    let mut never = NEVER_COUNT.iter();
    never.any(|never| name.eq_ignore_ascii_case(never))
}

fn milliseconds() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    u64::try_from(since.unwrap_or_default().as_millis()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::Path;

    use super::{Page, never_counts};
    use crate::alike::{made_up, ui};

    fn asked_for(arguments: &[&Path]) -> Result<Option<Page>, String> {
        Page::asked_for(arguments.iter().map(OsString::from))
    }

    #[test]
    fn it_takes_both_folders_or_none() {
        let (ui, next) = (ui("a"), ui("b"));
        let [dir, next_dir] = [Path::new("--ui"), Path::new("--next-ui")];
        let (calls, answers) = (Path::new("--calls"), made_up());
        assert!(matches!(asked_for(&[]), Ok(None)));
        let page = asked_for(&[dir, ui.path(), calls, &answers]);
        assert!(matches!(page, Ok(Some(_))));
        let page = asked_for(&[dir, ui.path(), calls, &answers, next_dir, next.path()]);
        assert!(matches!(page, Ok(Some(_))));
        for wrong in [
            &[dir][..],
            &[dir, ui.path()],
            &[calls, &answers],
            &[next_dir, next.path()],
            &[Path::new("--data"), ui.path()],
        ] {
            let said = asked_for(wrong).err().expect("a refusal");
            assert!(said.starts_with("it takes no argument"), "{said}");
        }
    }

    #[test]
    fn an_update_has_to_bring_another_ui() {
        let (first, same, answers) = (ui("a"), ui("a"), made_up());
        let [dir, calls, next] = ["--ui", "--calls", "--next-ui"].map(Path::new);
        let asked = [dir, first.path(), calls, &answers, next, same.path()];
        let said = asked_for(&asked).err().expect("a refusal");
        assert!(said.contains("the same fingerprint"), "{said}");
    }

    #[test]
    fn a_header_that_would_say_who_asks_never_counts() {
        for name in ["Origin", "cookie", "AUTHORIZATION", " origin "] {
            assert!(never_counts(name), "{name}");
        }
        assert!(!never_counts("accept"));
    }
}
