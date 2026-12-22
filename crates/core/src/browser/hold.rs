//! Holding agents' navigations to sites on no list until the user answers (#712).
//!
//! - **On the browser's own session.** While `browser_sites` asks and this Swarmed serves
//!   agents' tools (`Browsers::home`), Swarmed's connection has `Fetch.enable` with no
//!   `sessionId` and one pattern: every document, before it is asked for. Chrome then pauses
//!   every navigation of every tab and frame, a tab's first among them even when it was
//!   created with an address, and tells of a new tab (`Target.targetCreated`, with `openerId`)
//!   before its first pause. On a tab's session, `Fetch` would miss that first navigation, as
//!   tried in Chrome 160 (`browser.rs`); and it sees a request after every tab's own `Fetch`,
//!   at the address it really goes to. Nothing is auto-attached.
//! - **Who is held.** Only a top-level navigation (its `frameId` is its tab's target id) in a tab
//!   one of this Swarmed's sessions acted in (`watch.rs`, on the browser's WebSocket or the
//!   page's own), opened (`Target.createTarget` or `/json/new` through its address, or
//!   `show_browser`), or that a page of such a tab opened (`openerId`). A frame loads as part
//!   of its page. A tab only the user used is never held, and a tab another Swarmed's sessions
//!   act in is that one's to hold: each continues at once what it does not hold. A navigation
//!   within [`USER_WINDOW`] of the user's own click, key, text or address in the pane passes,
//!   and lets the tab stay on that site as Allow once does; so does the first navigation of a
//!   tab opened from it in that moment. A window of Chrome's own gives Swarmed no such input.
//! - **The verdict** (`sites.rs`) lets it go on, refuses it (`Fetch.failRequest` with
//!   `BlockedByClient`, which the agent's tool reads as `net::ERR_BLOCKED_BY_CLIENT`), or asks:
//!   the navigation stays paused and the session that last acted in the tab is asked
//!   ([`AgentEvent::SiteAsked`]), for up to [`HOLD_LIMIT`], after which it fails as not
//!   answered. Chrome itself never lets a paused request go. A task that cannot be read asks,
//!   never more open than the lists. Every redirect hop pauses again, as a request of its own,
//!   and is judged again. A navigation of the same tab to the same site while it is asked
//!   joins the question; to another site, the question goes, since the newer navigation took
//!   the place of the one held. Allow once lets the tab stay on that site until it goes to
//!   another, allowed by the lists or by an answer; a site refused on a list is refused there
//!   all the same.
//! - **An answer** takes its question before keeping anything, so one that comes too late
//!   keeps nothing; one whose site cannot be kept opens the question again. A question no
//!   browser here holds that the stored events still have open is closed as gone when the
//!   user answers it, so that its card never waits for good.
//! - **Service workers off in agents' tabs.** A navigation a service worker answers never
//!   pauses, so while the setting asks, Swarmed's own session on an agent's tab bypasses them
//!   (`Network.setBypassServiceWorker`, which needs `Network` on), and the user's tabs keep
//!   theirs. A tab's first navigation can come before Swarmed has attached to it, so one a
//!   service worker answers there is not held.
//! - **Nobody to ask.** A Swarmed that has not arrived as a front end that stays (the app, or
//!   `swarmed serve`, whose paired browsers answer), such as the rest of the command line,
//!   fails such a navigation at once, and the conversation says why.
//! - **Every question closes** with an [`AgentEvent::SiteAnswered`]: the user's answer; not
//!   answered in time; gone, when its tab closes, its browser stops or the connection ends, a
//!   newer navigation of the tab takes its place, or Chrome no longer knows its request; or the
//!   setting turned off, and then it goes on. Chrome lets a paused request go when the
//!   connection that holds it ends (it fails open), so a Swarmed that leaves fails what it
//!   holds first, waits for Chrome no longer than [`LEAVE_WAIT`] in all, and asks nothing
//!   more. One that crashed lets its navigations through, and its questions are closed as gone
//!   when its sessions are settled, or when the user answers them.
//! - **Not a sandbox.** It guards against an agent wandering or being led off by a page, not
//!   one set on getting around it: an agent's own `Fetch` can answer a navigation itself, and
//!   a tab its tools only read and ran scripts in is no agent's tab.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::cdp::{Cdp, Event};
use super::sites::{Address, SiteChoice, Verdict};
use super::{Browser, Browsers};
use crate::agent::{AgentEvent, SiteAnswer};
use crate::error::{Error, Result};
use crate::settings::BrowserSites;
use crate::store::Store;
use crate::{Core, lock};

/// How long a navigation waits for the user's answer before it fails.
pub(crate) const HOLD_LIMIT: Duration = Duration::from_mins(5);

/// How long after the user's own input in a tab its navigations pass.
pub(crate) const USER_WINDOW: Duration = Duration::from_secs(3);

/// How long a Swarmed that leaves waits for Chrome to have taken in what it failed.
const LEAVE_WAIT: Duration = Duration::from_secs(2);

/// How long a tab a session's tools asked for is waited for, to be that session's.
const OPEN_WAIT: Duration = Duration::from_secs(10);

/// The most tabs asked for that are kept waiting to be told of.
const MAX_OPENING: usize = 64;

/// What the ids of a connection's questions start with: its task, this process and the time,
/// so that no two connections, here or in another Swarmed, give the same id.
pub(super) fn stem(task: i64) -> String {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let nanos = since.map_or(0, |since| since.as_nanos());
    format!("site-{task}-{}-{nanos}-", std::process::id())
}

/// What `Fetch` holds: every document, before it is asked for.
fn patterns() -> Value {
    json!([{ "resourceType": "Document", "requestStage": "Request" }])
}

/// A navigation held until the user answers, as its card asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Question {
    /// What its events name it by.
    pub(crate) id: String,
    /// The session asked: the one whose tools last acted in the tab.
    pub(crate) session: i64,
    /// The tab, by its target id.
    pub(crate) tab: String,
    /// The site, as the lists name it.
    pub(crate) host: String,
    /// The address as the card shows it, without query or fragment.
    pub(crate) url: String,
    /// Whether the site is on the local network.
    pub(crate) local: bool,
    /// The requests it holds, by `Fetch`'s id; only the latest of a tab is still alive.
    pub(crate) requests: Vec<String>,
}

/// What becomes of a paused request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Act {
    /// It goes on at once.
    Continue(String),
    /// It fails at once.
    Fail(String),
    /// It stays held, with the question open for its tab and site.
    Joined,
    /// It stays held, and this question is asked.
    Ask(Question),
    /// Nobody can answer this question: it is said, and the request fails at once.
    NobodyToAsk(Question),
}

/// What a paused request led to: what becomes of it, and the questions it closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Taken {
    pub(crate) act: Act,
    /// Questions whose navigation this newer one of their tab took the place of.
    pub(crate) gone: Vec<Question>,
}

/// A top-level navigation of an agent's tab, as far as it is judged.
struct Held {
    request: String,
    tab: String,
    session: i64,
    url: String,
    address: Option<Address>,
}

/// What one Swarmed holds of one Chrome, and what it knows to hold it by. Pure: Chrome's events
/// and what sessions and the user did go in, and what to do comes out.
#[derive(Debug)]
pub(crate) struct Hold {
    /// Whether `Fetch` is on.
    on: bool,
    /// Each tab, and the session of this Swarmed whose tools last acted in it, if any.
    tabs: HashMap<String, Option<i64>>,
    /// Tabs sessions' tools asked for that Chrome has not told of yet, oldest first.
    opening: VecDeque<(i64, Instant)>,
    /// When the user last gave each tab input in the pane.
    touched: HashMap<String, Instant>,
    /// The site each tab may stay on, allowed once.
    once: HashMap<String, String>,
    questions: Vec<Question>,
    /// The tabs whose service workers Swarmed's session bypasses.
    bypassed: HashSet<String>,
    /// What every question's id starts with: this hold's own.
    stem: String,
    asked: u64,
    /// Whether every question was taken because the connection ends or Swarmed leaves: nothing
    /// is asked from then on.
    left: bool,
}

impl Hold {
    /// A hold whose questions' ids start with `stem`.
    pub(crate) fn new(stem: String) -> Self {
        Self {
            on: false,
            tabs: HashMap::new(),
            opening: VecDeque::new(),
            touched: HashMap::new(),
            once: HashMap::new(),
            questions: Vec::new(),
            bypassed: HashSet::new(),
            stem,
            asked: 0,
            left: false,
        }
    }

    /// Whether `Fetch` is on.
    pub(crate) fn is_on(&self) -> bool {
        self.on
    }

    /// Chrome told of target `info`: a page is a tab, which is a session's if a page of that
    /// session's opened it, or, opened by no page, if the session's tools asked for a tab just
    /// before. Returns that session. A tab opened from one the user just gave input is the
    /// user's doing too: its first navigation passes as the user's.
    pub(crate) fn created(&mut self, info: &Value, now: Instant) -> Option<i64> {
        let id = text(info, "targetId");
        if text(info, "type") != "page" || id.is_empty() || self.tabs.contains_key(id) {
            return None;
        }
        let opener = info.get("openerId").and_then(Value::as_str);
        let actor = match opener {
            Some(opener) => self.tabs.get(opener).copied().flatten(),
            None => self.opened(now),
        };
        let by_user = opener.and_then(|opener| self.touched.get(opener)).copied();
        if let Some(at) = by_user.filter(|at| now.saturating_duration_since(*at) < USER_WINDOW) {
            self.touched.insert(id.to_string(), at);
        }
        self.tabs.insert(id.to_string(), actor);
        actor
    }

    /// The session that asked for a tab first, among those still waited for.
    fn opened(&mut self, now: Instant) -> Option<i64> {
        let stale = |at: &Instant| now.saturating_duration_since(*at) >= OPEN_WAIT;
        while self.opening.front().is_some_and(|(_, at)| stale(at)) {
            self.opening.pop_front();
        }
        self.opening.pop_front().map(|(session, _)| session)
    }

    /// Session `session`'s tools asked for a tab.
    pub(crate) fn opens(&mut self, session: i64, now: Instant) {
        if self.opening.len() >= MAX_OPENING {
            self.opening.pop_front();
        }
        self.opening.push_back((session, now));
    }

    /// Session `session`'s tools acted in `tab`.
    pub(crate) fn acted(&mut self, tab: &str, session: i64) {
        self.tabs.insert(tab.to_string(), Some(session));
    }

    /// The user gave `tab` input in the pane.
    pub(crate) fn touched(&mut self, tab: &str, now: Instant) {
        self.touched.insert(tab.to_string(), now);
    }

    /// Tab `tab` closed: its questions are returned, gone.
    pub(crate) fn destroyed(&mut self, tab: &str) -> Vec<Question> {
        self.tabs.remove(tab);
        self.touched.remove(tab);
        self.once.remove(tab);
        self.bypassed.remove(tab);
        self.take(|question| question.tab == tab)
    }

    /// Takes in `Fetch.requestPaused` with `params`, at `now`. `can_ask` says whether anyone
    /// can answer a question here, and `verdict` judges an address, asked only when needed.
    pub(crate) fn paused(
        &mut self,
        params: &Value,
        now: Instant,
        can_ask: bool,
        verdict: impl FnOnce(&str) -> Verdict,
    ) -> Taken {
        let request = text(params, "requestId").to_string();
        let tab = text(params, "frameId").to_string();
        // A frame, or a target that is no tab: it loads as part of its page.
        let Some(actor) = self.tabs.get(&tab).copied() else {
            return taken(Act::Continue(request), vec![]);
        };
        let url = params["request"]["url"].as_str().unwrap_or_default();
        let address = Address::of(url);
        let host = address.as_ref().map(|address| address.host.clone());
        // A newer navigation of the tab: one held there for another site went with it.
        let gone =
            self.take(|question| question.tab == tab && Some(&question.host) != host.as_ref());
        let Some(session) = actor else {
            return taken(Act::Continue(request), gone);
        };
        let by_user = self
            .touched
            .get(&tab)
            .is_some_and(|at| now.saturating_duration_since(*at) < USER_WINDOW);
        if by_user {
            return self.by_user(request, &tab, host, gone);
        }
        let held = Held {
            request,
            tab,
            session,
            url: url.to_string(),
            address,
        };
        taken(self.judged(held, can_ask, verdict), gone)
    }

    /// A navigation the user made: it goes on, and the tab may stay on its site.
    fn by_user(
        &mut self,
        request: String,
        tab: &str,
        host: Option<String>,
        mut gone: Vec<Question>,
    ) -> Taken {
        gone.extend(self.take(|question| question.tab == tab));
        match host {
            Some(host) => self.once.insert(tab.to_string(), host),
            None => self.once.remove(tab),
        };
        taken(Act::Continue(request), gone)
    }

    /// What becomes of an agent's tab's navigation the user did not make.
    fn judged(&mut self, held: Held, can_ask: bool, verdict: impl FnOnce(&str) -> Verdict) -> Act {
        // Any question still open for the tab is for this site by now.
        if let Some(question) = self.questions.iter_mut().find(|one| one.tab == held.tab) {
            question.requests.push(held.request);
            return Act::Joined;
        }
        let host = held.address.as_ref().map(|address| address.host.as_str());
        let stays = host.is_some() && self.once.get(&held.tab).map(String::as_str) == host;
        match verdict(&held.url) {
            // A site refused on a list is refused even where it was allowed once.
            Verdict::Refuse => Act::Fail(held.request),
            _ if stays => Act::Continue(held.request),
            Verdict::Allow => {
                self.went(&held.tab, host);
                Act::Continue(held.request)
            }
            Verdict::Ask { local } => self.ask(held, local, can_ask),
        }
    }

    /// Tab `tab` goes to `host`, if it has one: a stay allowed once on another site ends.
    fn went(&mut self, tab: &str, host: Option<&str>) {
        let elsewhere = |stay: &String| host.is_some_and(|host| stay != host);
        if self.once.get(tab).is_some_and(elsewhere) {
            self.once.remove(tab);
        }
    }

    /// Opens a question for `held`, or says nobody can answer one. Once the hold has left, it
    /// fails at once.
    fn ask(&mut self, held: Held, local: bool, can_ask: bool) -> Act {
        let Some(address) = held.address.filter(|_| !self.left) else {
            return Act::Fail(held.request);
        };
        self.asked += 1;
        let question = Question {
            id: format!("{}{}", self.stem, self.asked),
            session: held.session,
            tab: held.tab,
            host: address.host.clone(),
            url: address.shown(),
            local,
            requests: vec![held.request],
        };
        if !can_ask {
            return Act::NobodyToAsk(question);
        }
        self.questions.push(question.clone());
        Act::Ask(question)
    }

    /// Question `id` of session `session`, while it is open.
    pub(crate) fn question(&self, id: &str, session: i64) -> Option<&Question> {
        let found = self.questions.iter().find(|question| question.id == id)?;
        (found.session == session).then_some(found)
    }

    /// The ids of the questions open.
    pub(crate) fn asking(&self) -> Vec<String> {
        self.questions
            .iter()
            .map(|question| question.id.clone())
            .collect()
    }

    /// The user answered question `id` of session `session`: it is taken, and returned, while
    /// what the answer does is done ([`Hold::chosen`], or [`Hold::restore`] when it cannot be).
    pub(crate) fn answered(&mut self, id: &str, session: i64) -> Option<Question> {
        self.question(id, session)?;
        self.take(|question| question.id == id).pop()
    }

    /// The user's `choice` on `question` was done. Allowed once, its tab may stay on its site;
    /// allowed on a list, the tab goes there, and a stay allowed once on another site ends.
    pub(crate) fn chosen(&mut self, question: &Question, choice: SiteChoice) {
        match choice {
            SiteChoice::Once => self.stays(question),
            SiteChoice::Refuse => {}
            _ => self.went(&question.tab, Some(&question.host)),
        }
    }

    /// The tab of `question` may stay on its site.
    fn stays(&mut self, question: &Question) {
        let (tab, host) = (question.tab.clone(), question.host.clone());
        self.once.insert(tab, host);
    }

    /// Opens `question` again, whose answer could not be done: it waits for another.
    pub(crate) fn restore(&mut self, question: Question) {
        self.questions.push(question);
    }

    /// Takes the open questions `allows` lets go on now: their tabs go to their sites, which
    /// ends a stay allowed once on another.
    pub(crate) fn released(&mut self, mut allows: impl FnMut(&Question) -> bool) -> Vec<Question> {
        let allowed = self.questions.extract_if(.., |question| allows(question));
        let released: Vec<Question> = allowed.collect();
        for question in &released {
            self.went(&question.tab, Some(&question.host));
        }
        released
    }

    /// Takes question `id`, whose time is up, if it is still open.
    pub(crate) fn expired(&mut self, id: &str) -> Option<Question> {
        self.take(|question| question.id == id).pop()
    }

    /// Takes every open question: the connection ends, or Swarmed leaves. `Fetch` goes with it,
    /// and nothing is asked from then on.
    pub(crate) fn all(&mut self) -> Vec<Question> {
        self.on = false;
        self.left = true;
        self.bypassed.clear();
        std::mem::take(&mut self.questions)
    }

    /// `Fetch` goes on or off. Off, every open question is taken.
    pub(crate) fn turned(&mut self, on: bool) -> Vec<Question> {
        self.on = on;
        if on {
            return vec![];
        }
        std::mem::take(&mut self.questions)
    }

    /// The tabs of this Swarmed's sessions.
    pub(crate) fn agents_tabs(&self) -> Vec<String> {
        let own = self.tabs.iter().filter(|(_, actor)| actor.is_some());
        own.map(|(tab, _)| tab.clone()).collect()
    }

    /// Whether `tab`'s service workers are to be bypassed now, which then counts as done: the
    /// hold is on, the tab is an agent's, and they are not yet.
    pub(crate) fn bypassing(&mut self, tab: &str) -> bool {
        let agents = self.tabs.get(tab).is_some_and(Option::is_some);
        self.on && agents && self.bypassed.insert(tab.to_string())
    }

    /// Takes the tabs whose service workers are bypassed, to give them back.
    pub(crate) fn unbypassed(&mut self) -> Vec<String> {
        self.bypassed.drain().collect()
    }

    /// Takes the open questions `which` picks.
    fn take(&mut self, which: impl Fn(&Question) -> bool) -> Vec<Question> {
        self.questions
            .extract_if(.., |question| which(question))
            .collect()
    }
}

fn taken(act: Act, gone: Vec<Question>) -> Taken {
    Taken { act, gone }
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The core that serves agents' tools here, if one does.
fn home(browsers: &Browsers) -> Option<Arc<Core>> {
    browsers.home.get()?.upgrade()
}

/// Takes in what Chrome says that the hold follows, before the pane does.
pub(super) fn heard(browser: &Arc<Browser>, browsers: &Arc<Browsers>, event: &Event) {
    if event.session.is_some() {
        return;
    }
    let params = &event.params;
    match event.method.as_str() {
        "Target.targetCreated" => created(browser, &params["targetInfo"]),
        "Target.targetDestroyed" => destroyed(browser, browsers, text(params, "targetId")),
        "Fetch.requestPaused" => paused(browser, browsers, params),
        _ => {}
    }
}

/// A new target: a tab a session opened is that session's, in the pane too.
fn created(browser: &Browser, info: &Value) {
    let opened = lock(&browser.hold).created(info, Instant::now());
    if let Some(session) = opened {
        lock(&browser.pane).acted(text(info, "targetId"), session);
    }
}

/// A tab closed: what it asked about is gone.
fn destroyed(browser: &Browser, browsers: &Browsers, tab: &str) {
    let gone = lock(&browser.hold).destroyed(tab);
    closed(browsers, &gone, SiteAnswer::Gone);
}

/// A paused request: judged, and what becomes of it done.
fn paused(browser: &Arc<Browser>, browsers: &Arc<Browsers>, params: &Value) {
    let core = home(browsers);
    let can_ask = core
        .as_ref()
        .is_some_and(|core| core.live.stays.load(Ordering::Relaxed));
    // Read only when a navigation is judged, not for every document of every tab.
    let verdict = |url: &str| {
        let Some(core) = &core else {
            return Verdict::Allow;
        };
        // A task that cannot be read asks: never more open than the lists.
        let task = core.store().task_by_id(browser.task).ok().flatten();
        task.map_or(Verdict::Ask { local: false }, |task| {
            core.browser_site_verdict(&task, url)
        })
    };
    let Taken { act, gone } = lock(&browser.hold).paused(params, Instant::now(), can_ask, verdict);
    closed(browsers, &gone, SiteAnswer::Gone);
    match act {
        Act::Continue(request) => go_on(&browser.cdp, &request),
        Act::Fail(request) => refuse(&browser.cdp, &request),
        Act::Joined => {}
        Act::Ask(question) => asked(browser, browsers, core.as_deref(), &question),
        Act::NobodyToAsk(question) => {
            if let Some(core) = &core {
                said(core, question.session, site_asked(&question));
                answered(core, &question, SiteAnswer::NobodyToAsk);
            }
            refuse_all(&browser.cdp, &question);
        }
    }
}

/// Asks `question`, and fails it once its time is up. One that cannot be said fails at once.
fn asked(
    browser: &Arc<Browser>,
    browsers: &Arc<Browsers>,
    core: Option<&Core>,
    question: &Question,
) {
    let told = core.is_some_and(|core| said(core, question.session, site_asked(question)));
    if !told {
        lock(&browser.hold).expired(&question.id);
        refuse_all(&browser.cdp, question);
        return;
    }
    let waiting = timer(
        Arc::downgrade(browser),
        Arc::clone(browsers),
        question.id.clone(),
    );
    drop(tokio::spawn(waiting));
}

/// Fails question `id` once [`HOLD_LIMIT`] is up, if it is still open then.
async fn timer(browser: Weak<Browser>, browsers: Arc<Browsers>, id: String) {
    tokio::time::sleep(HOLD_LIMIT).await;
    let Some(browser) = browser.upgrade() else {
        return;
    };
    let expired = lock(&browser.hold).expired(&id);
    let Some(question) = expired else {
        return;
    };
    let held = release(&browser.cdp, &question, false).await;
    let answer = if held {
        SiteAnswer::NotAnswered
    } else {
        SiteAnswer::Gone
    };
    closed(&browsers, std::slice::from_ref(&question), answer);
}

/// The connection to the browser ended: every question it held is gone, and Chrome let its
/// navigations go.
pub(super) fn ended(browser: &Browser, browsers: &Browsers) {
    let gone = lock(&browser.hold).all();
    closed(browsers, &gone, SiteAnswer::Gone);
}

/// Says `answer` for each of `questions`, in its own session.
fn closed(browsers: &Browsers, questions: &[Question], answer: SiteAnswer) {
    if questions.is_empty() {
        return;
    }
    let Some(core) = home(browsers) else {
        return;
    };
    for question in questions {
        answered(&core, question, answer);
    }
}

fn site_asked(question: &Question) -> AgentEvent {
    AgentEvent::SiteAsked {
        request_id: question.id.clone(),
        host: question.host.clone(),
        url: question.url.clone(),
        tab: question.tab.clone(),
        local: question.local,
    }
}

/// Records `answer` to `question` in its session.
fn answered(core: &Core, question: &Question, answer: SiteAnswer) {
    let event = AgentEvent::SiteAnswered {
        request_id: question.id.clone(),
        answer,
    };
    said(core, question.session, event);
}

/// Records `event` in session `session`; whether it could be.
fn said(core: &Core, session: i64, event: AgentEvent) -> bool {
    core.live.note(&core.store, session, event).is_ok()
}

/// What the card's answer is recorded as.
fn answer_of(choice: SiteChoice) -> SiteAnswer {
    match choice {
        SiteChoice::Once => SiteAnswer::Once,
        SiteChoice::Task => SiteAnswer::Task,
        SiteChoice::Repository => SiteAnswer::Repository,
        SiteChoice::Everywhere => SiteAnswer::Everywhere,
        SiteChoice::Refuse => SiteAnswer::Refused,
    }
}

/// Lets every request of `question` go on, without waiting for Chrome.
fn go_on_all(cdp: &Cdp, question: &Question) {
    for request in &question.requests {
        go_on(cdp, request);
    }
}

/// Fails every request of `question`, without waiting for Chrome.
fn refuse_all(cdp: &Cdp, question: &Question) {
    for request in &question.requests {
        refuse(cdp, request);
    }
}

fn go_on(cdp: &Cdp, request: &str) {
    cdp.send(
        None,
        "Fetch.continueRequest",
        json!({ "requestId": request }),
    );
}

fn refuse(cdp: &Cdp, request: &str) {
    let failed = json!({ "requestId": request, "errorReason": "BlockedByClient" });
    cdp.send(None, "Fetch.failRequest", failed);
}

/// Waits until each of `browsers` has taken in what was sent it: Chrome answers in order, so an
/// answer to a command sent after them means it has.
async fn taken_in(browsers: &[Arc<Browser>]) {
    for browser in browsers {
        let asked = browser.cdp.call(None, "Browser.getVersion", json!({}));
        asked.await.ok();
    }
}

/// Lets `question`'s requests go on, or fails them, as `go` says, and waits for Chrome: whether
/// it still held any of them.
async fn release(cdp: &Cdp, question: &Question, go: bool) -> bool {
    let mut held = false;
    for request in &question.requests {
        let done = if go {
            let on = json!({ "requestId": request });
            cdp.call(None, "Fetch.continueRequest", on).await
        } else {
            let failed = json!({ "requestId": request, "errorReason": "BlockedByClient" });
            cdp.call(None, "Fetch.failRequest", failed).await
        };
        held |= done.is_ok();
    }
    held
}

impl Browser {
    /// Session `session`'s tools acted in `tab`, as far as the hold goes: an agent's tab, whose
    /// service workers go off while the hold is on.
    pub(super) fn hold_acted(&self, tab: &str, session: i64) {
        lock(&self.hold).acted(tab, session);
        self.bypass(tab);
    }

    /// Session `session`'s tools asked for a tab, which is theirs once Chrome tells of it.
    pub(super) fn opens(&self, session: i64) {
        lock(&self.hold).opens(session, Instant::now());
    }

    /// The user gave `tab` input in the pane: its navigations pass for a moment.
    pub(super) fn touched(&self, tab: &str) {
        lock(&self.hold).touched(tab, Instant::now());
    }

    /// Bypasses the service workers of `tab` on Swarmed's own session, if it is an agent's, the
    /// hold is on, and Swarmed has attached to it; once.
    pub(super) fn bypass(&self, tab: &str) {
        let Some(session) = self.session_of(tab) else {
            return;
        };
        if !lock(&self.hold).bypassing(tab) {
            return;
        }
        let on = Some(session.as_str());
        self.cdp.send(on, "Network.enable", json!({}));
        let bypass = json!({ "bypass": true });
        self.cdp.send(on, "Network.setBypassServiceWorker", bypass);
    }

    /// Gives `tab` its service workers back.
    fn unbypass(&self, tab: &str) {
        let Some(session) = self.session_of(tab) else {
            return;
        };
        let on = Some(session.as_str());
        let bypass = json!({ "bypass": false });
        self.cdp.send(on, "Network.setBypassServiceWorker", bypass);
        self.cdp.send(on, "Network.disable", json!({}));
    }

    /// Holds agents' navigations from now on, with the service workers of `tabs`, the agents'
    /// tabs, bypassed.
    fn held_from_now(&self, tabs: &[String]) {
        let fetch = json!({ "patterns": patterns() });
        self.cdp.send(None, "Fetch.enable", fetch);
        for tab in tabs {
            self.bypass(tab);
        }
    }

    /// Puts the hold on or takes it off, if it is not so already. Off, what it held goes on.
    fn hold_turned(&self, browsers: &Browsers, on: bool) {
        let mut hold = lock(&self.hold);
        if hold.is_on() == on {
            return;
        }
        let questions = hold.turned(on);
        let tabs = hold.agents_tabs();
        let unbypassed = if on { Vec::new() } else { hold.unbypassed() };
        drop(hold);
        if on {
            self.held_from_now(&tabs);
            return;
        }
        for question in &questions {
            go_on_all(&self.cdp, question);
        }
        closed(browsers, &questions, SiteAnswer::SettingOff);
        for tab in &unbypassed {
            self.unbypass(tab);
        }
        self.cdp.send(None, "Fetch.disable", json!({}));
    }
}

impl Core {
    /// Whether this Swarmed holds agents' navigations: it serves their tools, and the setting
    /// asks. Settings that cannot be read ask, as the verdict does.
    fn holds_navigations(&self) -> bool {
        let asks = self
            .settings()
            .map_or(true, |settings| settings.browser_sites == BrowserSites::Ask);
        self.browsers.home.get().is_some() && asks
    }

    /// The browsers this Swarmed is connected to.
    fn browsers_connected(&self) -> Vec<Arc<Browser>> {
        let connected = lock(&self.browsers.connected);
        let open = connected.values().filter(|browser| browser.cdp.is_open());
        open.cloned().collect()
    }

    /// Puts the hold on every browser this Swarmed is connected to, or takes it off, as the
    /// setting says now: when this Swarmed saves the settings, or hears that they changed.
    /// Needs no Tokio runtime.
    pub(crate) fn browsers_hold_follow(&self) {
        let on = self.holds_navigations();
        for browser in self.browsers_connected() {
            browser.hold_turned(&self.browsers, on);
        }
    }

    /// Puts the hold on a browser just connected to, before anyone else uses it, if the
    /// setting asks.
    pub(super) async fn hold_set_up(&self, browser: &Browser) -> std::result::Result<(), String> {
        if !self.holds_navigations() {
            return Ok(());
        }
        let fetch = json!({ "patterns": patterns() });
        browser.cdp.call(None, "Fetch.enable", fetch).await?;
        lock(&browser.hold).turned(true);
        Ok(())
    }

    /// Fails every navigation this Swarmed holds, and closes its question as gone, before the
    /// connections go: Chrome would let them through. The fails are sent without waiting on
    /// each, then Chrome is given [`LEAVE_WAIT`] in all to have taken them in, so that a Chrome
    /// that hangs does not hold up quitting.
    pub(crate) async fn browsers_hold_leave(&self) {
        let failed: Vec<Arc<Browser>> = self
            .browsers_connected()
            .into_iter()
            .filter(|browser| self.hold_left(browser))
            .collect();
        tokio::time::timeout(LEAVE_WAIT, taken_in(&failed))
            .await
            .ok();
    }

    /// Takes every question of `browser`, fails its navigations without waiting, and closes it
    /// as gone; whether there was any.
    fn hold_left(&self, browser: &Browser) -> bool {
        let questions = lock(&browser.hold).all();
        for question in &questions {
            refuse_all(&browser.cdp, question);
            answered(self, question, SiteAnswer::Gone);
        }
        !questions.is_empty()
    }

    /// Lets `questions`' requests go on, or fails them, as `go` says, and closes each question
    /// with `answer`.
    async fn released_saying(
        &self,
        browser: &Browser,
        questions: &[Question],
        go: bool,
        answer: SiteAnswer,
    ) {
        for question in questions {
            release(&browser.cdp, question, go).await;
            answered(self, question, answer);
        }
    }

    /// Answers question `request_id` of session `session_id`, a site its navigation waits on:
    /// allowed once, for the task, its repository or everywhere, which is kept on that list, or
    /// refused. Allowed on a list, every other navigation this Swarmed holds that the lists
    /// allow now goes on too, its question answered the same. Each question closed says so in
    /// its own session.
    ///
    /// The question is taken before anything is kept, so that an answer that comes too late
    /// keeps nothing; one whose site cannot be kept is opened again, to be answered again. A
    /// question no browser here holds and the stored events still have open is closed as gone,
    /// so that its card does not wait for good: one a Swarmed that crashed left, or whose
    /// answer could not be written.
    ///
    /// # Errors
    ///
    /// `Error::RunsElsewhere` when another Swarmed runs the session, which holds its questions;
    /// `Error::Browser` when the question is no longer open here; `Error::SiteInvalid` for a
    /// site the lists cannot keep; and the store's errors.
    pub async fn browser_site_answer(
        &self,
        session_id: i64,
        request_id: &str,
        choice: SiteChoice,
    ) -> Result<()> {
        let Some(browser) = self.question_held(session_id, request_id) else {
            return Err(self.site_question_left(session_id, request_id));
        };
        let taken = lock(&browser.hold).answered(request_id, session_id);
        let question = taken.ok_or_else(|| self.site_question_closed(session_id))?;
        let kept = matches!(
            choice,
            SiteChoice::Task | SiteChoice::Repository | SiteChoice::Everywhere
        );
        if kept && let Err(error) = self.site_kept(&browser, &question, choice) {
            lock(&browser.hold).restore(question);
            return Err(error);
        }
        lock(&browser.hold).chosen(&question, choice);
        let held = release(&browser.cdp, &question, choice != SiteChoice::Refuse).await;
        let answer = answer_of(choice);
        // Nothing kept, a navigation that went is gone whatever was answered.
        answered(
            self,
            &question,
            if held || kept {
                answer
            } else {
                SiteAnswer::Gone
            },
        );
        if kept {
            self.questions_released(answer).await;
        }
        Ok(())
    }

    /// The browser that holds question `request_id` of session `session_id`.
    fn question_held(&self, session_id: i64, request_id: &str) -> Option<Arc<Browser>> {
        let holds = |browser: &Arc<Browser>| {
            let hold = lock(&browser.hold);
            hold.question(request_id, session_id).is_some()
        };
        self.browsers_connected().into_iter().find(holds)
    }

    /// Keeps `question`'s site as `choice` says, on the list of its browser's task.
    fn site_kept(&self, browser: &Browser, question: &Question, choice: SiteChoice) -> Result<()> {
        let task = self.browser_task(browser.task)?;
        self.browser_site_keep(&task, &question.host, choice)
    }

    /// Lets go on every navigation this Swarmed holds that the lists allow now, and answers its
    /// question with `answer`.
    async fn questions_released(&self, answer: SiteAnswer) {
        for browser in self.browsers_connected() {
            let released = self.allowed_now(&browser);
            self.released_saying(&browser, &released, true, answer)
                .await;
        }
    }

    /// Takes the questions of `browser` the lists allow now.
    fn allowed_now(&self, browser: &Browser) -> Vec<Question> {
        let Ok(task) = self.browser_task(browser.task) else {
            return Vec::new();
        };
        let allows =
            |question: &Question| self.browser_site_verdict(&task, &question.url) == Verdict::Allow;
        lock(&browser.hold).released(allows)
    }

    /// Why question `request_id` of session `session_id`, which no browser here holds, is not
    /// answered, as [`Core::site_question_closed`] says. Unless another Swarmed runs the session
    /// and holds it, one the stored events still have open is closed as gone first.
    fn site_question_left(&self, session_id: i64, request_id: &str) -> Error {
        if !self.runs_elsewhere(session_id) {
            self.site_closed_gone(session_id, request_id);
        }
        self.site_question_closed(session_id)
    }

    /// Records question `request_id` of session `session_id` as gone, if the stored events
    /// still have it open.
    fn site_closed_gone(&self, session_id: i64, request_id: &str) {
        let open = self.store().sites_unanswered().unwrap_or_default();
        let left = open
            .iter()
            .any(|(session, id)| *session == session_id && id == request_id);
        if !left {
            return;
        }
        let gone = AgentEvent::SiteAnswered {
            request_id: request_id.to_string(),
            answer: SiteAnswer::Gone,
        };
        self.live.note(&self.store, session_id, gone).ok();
    }

    /// Why a site question is not answered here: another Swarmed runs its session, or it is no
    /// longer open.
    fn site_question_closed(&self, session_id: i64) -> Error {
        if self.runs_elsewhere(session_id) {
            return Error::RunsElsewhere(session_id);
        }
        let task = self
            .session(session_id)
            .ok()
            .and_then(|session| self.task_of(&session).ok());
        Error::Browser {
            task: task.map_or_else(|| format!("session {session_id}"), |task| task.name),
            reason: "it no longer waits on that site: the navigation was answered or went"
                .to_string(),
        }
    }

    /// Closes as gone every site question left open by a Swarmed that went without closing
    /// it, among the sessions settled: all but those in `running`, whose agent runs here or in
    /// another Swarmed, and the questions this one holds.
    pub(crate) fn sites_settle(&self, running: &[i64]) -> Result<()> {
        let held: HashSet<String> = self
            .browsers_connected()
            .iter()
            .flat_map(|browser| lock(&browser.hold).asking())
            .collect();
        let open = self.store().sites_unanswered()?;
        let left = open
            .into_iter()
            .filter(|(session, id)| !running.contains(session) && !held.contains(id));
        for (session, request_id) in left {
            let gone = AgentEvent::SiteAnswered {
                request_id,
                answer: SiteAnswer::Gone,
            };
            self.live.note(&self.store, session, gone)?;
        }
        Ok(())
    }
}

impl Store {
    /// The site questions asked and never answered, by session and id, oldest first.
    fn sites_unanswered(&self) -> Result<Vec<(i64, String)>> {
        // The event's type is the first thing in its JSON, which keeps these prefix matches.
        let mut statement = self.conn.prepare(
            "SELECT session_id, event FROM session_events
             WHERE event LIKE '{\"type\":\"site_asked\"%'
                OR event LIKE '{\"type\":\"site_answered\"%'
             ORDER BY id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        let rows = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let events = rows.into_iter().filter_map(|(session, event)| {
            let event = serde_json::from_str::<AgentEvent>(&event).ok();
            event.map(|event| (session, event))
        });
        let mut open = Vec::new();
        for (session, event) in events {
            follow_question(&mut open, session, event);
        }
        Ok(open)
    }
}

/// Follows what is open of the site questions in `open` with `event` of session `session`.
fn follow_question(open: &mut Vec<(i64, String)>, session: i64, event: AgentEvent) {
    match event {
        AgentEvent::SiteAsked { request_id, .. } => open.push((session, request_id)),
        AgentEvent::SiteAnswered { request_id, .. } => {
            open.retain(|(asked_in, id)| *asked_in != session || *id != request_id);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAB: &str = "E5802EA95F3496DF66FC88344657478D";
    const FRAME: &str = "C276A045124589DDDEA3AF5F2ADB1D28";

    /// `Target.targetCreated`'s `targetInfo` for a page, opened by `opener` if given, as Chrome
    /// 160 sent it.
    fn page(id: &str, opener: Option<&str>) -> Value {
        let mut info = json!({ "targetId": id, "type": "page", "title": "", "url": "",
            "attached": false, "canAccessOpener": false, "browserContextId": "B" });
        if let Some(opener) = opener {
            info["openerId"] = json!(opener);
            info["openerFrameId"] = json!(opener);
        }
        info
    }

    /// `Fetch.requestPaused`'s parameters, as Chrome 160 sent them on the browser's session.
    fn paused_at(request: &str, frame: &str, url: &str) -> Value {
        json!({ "requestId": request, "frameId": frame, "resourceType": "Document",
            "networkId": "A6F61634623B58CBE40C419A09B0A613",
            "request": { "url": url, "method": "GET", "headers": {} } })
    }

    /// A hold with tab [`TAB`] that session 7's tools acted in.
    fn agents_tab() -> Hold {
        let mut hold = Hold::new("q".into());
        hold.created(&page(TAB, None), Instant::now());
        hold.acted(TAB, 7);
        hold
    }

    /// The verdict the lists give: `allowed.test` allowed, `refused.test` refused, anything
    /// else asked about.
    fn lists(url: &str) -> Verdict {
        match Address::of(url).map(|address| address.host).as_deref() {
            Some("allowed.test") => Verdict::Allow,
            Some("refused.test") => Verdict::Refuse,
            _ => Verdict::Ask { local: false },
        }
    }

    fn act(hold: &mut Hold, request: &str, frame: &str, url: &str) -> Act {
        let taken = hold.paused(&paused_at(request, frame, url), Instant::now(), true, lists);
        assert!(taken.gone.is_empty(), "{taken:?}");
        taken.act
    }

    fn asked(id: &str, host: &str, url: &str, requests: &[&str]) -> Question {
        Question {
            id: id.into(),
            session: 7,
            tab: TAB.into(),
            host: host.into(),
            url: url.into(),
            local: false,
            requests: requests
                .iter()
                .map(|request| (*request).to_string())
                .collect(),
        }
    }

    #[test]
    fn a_frame_and_a_tab_no_session_acted_in_go_on_without_a_look_at_the_lists() {
        let mut hold = Hold::new("q".into());
        hold.created(&page(TAB, None), Instant::now());
        let never = |_: &str| -> Verdict { panic!("not judged") };
        let user_tab = hold.paused(
            &paused_at("r1", TAB, "https://new.test/"),
            Instant::now(),
            true,
            never,
        );
        assert_eq!(user_tab.act, Act::Continue("r1".into()));
        hold.acted(TAB, 7);
        let frame = hold.paused(
            &paused_at("r2", FRAME, "https://ads.test/"),
            Instant::now(),
            true,
            never,
        );
        assert_eq!(
            frame.act,
            Act::Continue("r2".into()),
            "a frame of an agent's tab"
        );
        let unknown = hold.paused(
            &paused_at("r3", "T9", "https://new.test/"),
            Instant::now(),
            true,
            never,
        );
        assert_eq!(
            unknown.act,
            Act::Continue("r3".into()),
            "another Swarmed's tab"
        );
    }

    #[test]
    fn an_agents_navigation_goes_on_fails_or_is_asked_about_by_the_lists() {
        let mut hold = agents_tab();
        assert_eq!(
            act(&mut hold, "r1", TAB, "https://allowed.test/a"),
            Act::Continue("r1".into())
        );
        assert_eq!(
            act(&mut hold, "r2", TAB, "https://refused.test/"),
            Act::Fail("r2".into())
        );
        let question = asked("q1", "new.test", "https://new.test/path", &["r3"]);
        assert_eq!(
            act(
                &mut hold,
                "r3",
                TAB,
                "https://user:pw@New.test/path?code=secret#x"
            ),
            Act::Ask(question.clone()),
            "asked in the session that acted, without a query, a fragment or who signs in"
        );
        assert_eq!(hold.question("q1", 7), Some(&question));
        assert_eq!(hold.question("q1", 8), None, "another session's question");
        assert_eq!(hold.asking(), ["q1"]);
        // Not http or https: the page's own.
        assert_eq!(
            act(&mut hold, "r4", "T2", "about:blank"),
            Act::Continue("r4".into())
        );
    }

    #[test]
    fn nobody_to_ask_is_said_and_keeps_nothing_open() {
        let mut hold = agents_tab();
        let taken = hold.paused(
            &paused_at("r1", TAB, "https://new.test/"),
            Instant::now(),
            false,
            lists,
        );
        let question = asked("q1", "new.test", "https://new.test/", &["r1"]);
        assert_eq!(taken.act, Act::NobodyToAsk(question));
        assert_eq!(hold.asking(), Vec::<String>::new());
    }

    #[test]
    fn the_same_site_again_joins_its_question_and_another_site_takes_its_place() {
        let mut hold = agents_tab();
        assert!(matches!(
            act(&mut hold, "r1", TAB, "https://new.test/a"),
            Act::Ask(_)
        ));
        // The agent's tool gave up and went there again: Chrome dropped the first.
        assert_eq!(act(&mut hold, "r2", TAB, "https://new.test/b"), Act::Joined);
        assert_eq!(
            hold.question("q1", 7)
                .map(|question| question.requests.clone()),
            Some(vec!["r1".into(), "r2".into()])
        );
        let taken = hold.paused(
            &paused_at("r3", TAB, "https://other.test/"),
            Instant::now(),
            true,
            lists,
        );
        let gone = asked("q1", "new.test", "https://new.test/a", &["r1", "r2"]);
        assert_eq!(taken.gone, [gone]);
        assert_eq!(
            taken.act,
            Act::Ask(asked("q2", "other.test", "https://other.test/", &["r3"]))
        );
        // A refused one in the tab takes the place of what was asked too.
        let taken = hold.paused(
            &paused_at("r4", TAB, "https://refused.test/"),
            Instant::now(),
            true,
            lists,
        );
        assert_eq!(taken.gone.len(), 1);
        assert_eq!(taken.act, Act::Fail("r4".into()));
    }

    #[test]
    fn allowed_once_the_tab_stays_on_the_site_until_it_goes_to_another() {
        let mut hold = agents_tab();
        assert!(matches!(
            act(&mut hold, "r1", TAB, "https://new.test/"),
            Act::Ask(_)
        ));
        let answered = hold.answered("q1", 7).expect("open");
        hold.chosen(&answered, SiteChoice::Once);
        assert_eq!(answered.requests, ["r1"]);
        assert_eq!(hold.answered("q1", 7), None, "answered once");
        // A redirect on the same site, then a click on it: a request of its own each time.
        let hop = json!({ "requestId": "interception-job-1.1", "frameId": TAB,
            "redirectedRequestId": "interception-job-1.0", "resourceType": "Document",
            "request": { "url": "https://new.test/signed-in" } });
        let taken = hold.paused(&hop, Instant::now(), true, lists);
        assert_eq!(taken.act, Act::Continue("interception-job-1.1".into()));
        assert_eq!(
            act(&mut hold, "r3", TAB, "http://new.test:8080/page"),
            Act::Continue("r3".into())
        );
        // Gone to another site, allowed by the lists, the stay ends.
        assert_eq!(
            act(&mut hold, "r5", TAB, "https://allowed.test/"),
            Act::Continue("r5".into())
        );
        assert!(matches!(
            act(&mut hold, "r6", TAB, "https://new.test/"),
            Act::Ask(_)
        ));
        // Allowed once again, then let go to another site for the task: the stay ends there.
        let again = hold.answered("q2", 7).expect("open");
        hold.chosen(&again, SiteChoice::Once);
        assert!(matches!(
            act(&mut hold, "r7", TAB, "https://other.test/"),
            Act::Ask(_)
        ));
        let other = hold.answered("q3", 7).expect("open");
        hold.chosen(&other, SiteChoice::Task);
        assert!(matches!(
            act(&mut hold, "r8", TAB, "https://new.test/"),
            Act::Ask(_)
        ));
    }

    #[test]
    fn a_stay_allowed_once_covers_its_tab_alone() {
        let mut hold = agents_tab();
        assert!(matches!(
            act(&mut hold, "r1", TAB, "https://new.test/"),
            Act::Ask(_)
        ));
        let once = hold.answered("q1", 7).expect("open");
        hold.chosen(&once, SiteChoice::Once);
        hold.created(&page("T2", None), Instant::now());
        hold.acted("T2", 7);
        assert!(matches!(
            act(&mut hold, "r2", "T2", "https://new.test/"),
            Act::Ask(_)
        ));
    }

    #[test]
    fn a_stay_allowed_once_gives_way_to_a_refusal_and_to_its_tab_let_go_elsewhere() {
        let mut hold = agents_tab();
        assert!(matches!(
            act(&mut hold, "r1", TAB, "https://new.test/"),
            Act::Ask(_)
        ));
        let once = hold.answered("q1", 7).expect("open");
        hold.chosen(&once, SiteChoice::Once);
        // Refused on a list since, the site is refused in the tab all the same.
        let refused = |_: &str| Verdict::Refuse;
        let then = hold.paused(
            &paused_at("r2", TAB, "https://new.test/b"),
            Instant::now(),
            true,
            refused,
        );
        assert_eq!(then.act, Act::Fail("r2".into()));
        // Asked about another site, then let go there by a list: the stay ends.
        assert!(matches!(
            act(&mut hold, "r3", TAB, "https://other.test/"),
            Act::Ask(_)
        ));
        assert_eq!(hold.released(|_| true).len(), 1);
        assert!(matches!(
            act(&mut hold, "r4", TAB, "https://new.test/"),
            Act::Ask(_)
        ));
        // An answer that could not be done opens its question again.
        let taken = hold.answered("q3", 7).expect("open");
        hold.restore(taken);
        assert_eq!(hold.asking(), ["q3"]);
    }

    #[test]
    fn a_redirect_hop_to_a_new_site_is_asked_about_again() {
        let mut hold = agents_tab();
        assert_eq!(
            act(
                &mut hold,
                "interception-job-1.0",
                TAB,
                "https://allowed.test/login"
            ),
            Act::Continue("interception-job-1.0".into())
        );
        let hop = json!({ "requestId": "interception-job-1.1", "frameId": TAB,
            "redirectedRequestId": "interception-job-1.0", "resourceType": "Document",
            "request": { "url": "https://idp.test/authorize?state=1" } });
        let taken = hold.paused(&hop, Instant::now(), true, lists);
        let question = asked(
            "q1",
            "idp.test",
            "https://idp.test/authorize",
            &["interception-job-1.1"],
        );
        assert_eq!(taken.act, Act::Ask(question));
    }

    #[test]
    fn the_users_own_navigation_passes_for_a_moment_and_lets_the_tab_stay() {
        let mut hold = agents_tab();
        let start = Instant::now();
        assert!(matches!(
            act(&mut hold, "r1", TAB, "https://new.test/"),
            Act::Ask(_)
        ));
        hold.touched(TAB, start);
        let soon = start + Duration::from_secs(1);
        let taken = hold.paused(
            &paused_at("r2", TAB, "https://typed.test/"),
            soon,
            true,
            lists,
        );
        assert_eq!(taken.act, Act::Continue("r2".into()));
        assert_eq!(
            taken.gone.len(),
            1,
            "what was asked went with the user's navigation"
        );
        // A tab the user opened from it then: its first navigation is the user's too.
        assert_eq!(hold.created(&page("P9", Some(TAB)), soon), Some(7));
        let opened = hold.paused(
            &paused_at("r5", "P9", "https://linked.test/"),
            soon,
            true,
            lists,
        );
        assert_eq!(opened.act, Act::Continue("r5".into()));
        // The agent goes on on the site the user went to; later another site is asked.
        let later = start + USER_WINDOW + Duration::from_secs(1);
        let on = hold.paused(
            &paused_at("r3", TAB, "https://typed.test/next"),
            later,
            true,
            lists,
        );
        assert_eq!(on.act, Act::Continue("r3".into()));
        let off = hold.paused(
            &paused_at("r4", TAB, "https://away.test/"),
            later,
            true,
            lists,
        );
        assert!(matches!(off.act, Act::Ask(_)), "{off:?}");
    }

    #[test]
    fn a_tab_a_session_asked_for_or_its_page_opened_is_that_sessions() {
        let mut hold = agents_tab();
        let start = Instant::now();
        // Opened by a page of the agent's tab (window.open, a target=_blank link).
        assert_eq!(hold.created(&page("P1", Some(TAB)), start), Some(7));
        assert!(matches!(
            act(&mut hold, "r1", "P1", "https://new.test/"),
            Act::Ask(_)
        ));
        // Opened by a page of the user's own tab.
        hold.created(&page("U1", None), start);
        assert_eq!(hold.created(&page("P2", Some("U1")), start), None);
        // Asked for by a session's tools (`Target.createTarget`), told of before its first pause.
        hold.opens(8, start);
        assert_eq!(
            hold.created(&page("N1", None), start + Duration::from_millis(5)),
            Some(8)
        );
        assert_eq!(
            hold.created(&page("N2", None), start),
            None,
            "asked for once"
        );
        hold.opens(8, start);
        let late = start + OPEN_WAIT + Duration::from_secs(1);
        assert_eq!(
            hold.created(&page("N3", None), late),
            None,
            "asked for too long ago"
        );
        // A worker is no tab, and a tab told of again keeps its session.
        let worker = json!({ "targetId": "W1", "type": "service_worker" });
        assert_eq!(hold.created(&worker, start), None);
        hold.opens(9, start);
        assert_eq!(hold.created(&page("N1", None), start), None);
        assert_eq!(hold.agents_tabs().len(), 3, "{:?}", hold.agents_tabs());
    }

    #[test]
    fn an_answer_on_a_list_releases_what_the_lists_allow_now() {
        let mut hold = agents_tab();
        hold.created(&page("T2", None), Instant::now());
        hold.acted("T2", 8);
        assert!(matches!(
            act(&mut hold, "r1", TAB, "https://new.test/"),
            Act::Ask(_)
        ));
        assert!(matches!(
            act(&mut hold, "r2", "T2", "https://new.test/x"),
            Act::Ask(_)
        ));
        assert!(matches!(
            act(&mut hold, "r3", "T3", "https://new.test/"),
            Act::Continue(_)
        ));
        let answered = hold.answered("q1", 7).expect("open");
        hold.chosen(&answered, SiteChoice::Task);
        assert_eq!(answered.host, "new.test");
        let released = hold.released(|question| question.host == "new.test");
        assert_eq!(
            released
                .iter()
                .map(|question| question.id.as_str())
                .collect::<Vec<_>>(),
            ["q2"]
        );
        assert_eq!(hold.asking(), Vec::<String>::new());
        // Not once: the tab does not stay on the site by it.
        assert!(matches!(
            act(&mut hold, "r4", TAB, "https://new.test/"),
            Act::Ask(_)
        ));
    }

    #[test]
    fn every_question_closes_by_time_or_with_its_tab() {
        let mut hold = agents_tab();
        assert!(matches!(
            act(&mut hold, "r1", TAB, "https://new.test/"),
            Act::Ask(_)
        ));
        assert_eq!(
            hold.expired("q1").map(|question| question.id),
            Some("q1".into())
        );
        assert_eq!(hold.expired("q1"), None, "answered meanwhile");
        assert!(matches!(
            act(&mut hold, "r2", TAB, "https://new.test/"),
            Act::Ask(_)
        ));
        assert_eq!(hold.destroyed(TAB).len(), 1);
        let never = |_: &str| -> Verdict { panic!("a closed tab is no agent's") };
        let after = hold.paused(
            &paused_at("r3", TAB, "https://new.test/"),
            Instant::now(),
            true,
            never,
        );
        assert_eq!(after.act, Act::Continue("r3".into()));
    }

    #[test]
    fn every_question_closes_when_the_setting_turns_off_or_the_connection_ends() {
        let mut hold = agents_tab();
        assert!(matches!(
            act(&mut hold, "r4", TAB, "https://new.test/"),
            Act::Ask(_)
        ));
        assert_eq!(hold.turned(false).len(), 1, "the setting turned off");
        assert!(matches!(
            act(&mut hold, "r5", TAB, "https://new.test/"),
            Act::Ask(_)
        ));
        assert_eq!(hold.all().len(), 1, "the connection ended");
        assert!(!hold.is_on());
        // Left, what would be asked about fails at once.
        assert_eq!(
            act(&mut hold, "r6", TAB, "https://new.test/"),
            Act::Fail("r6".into())
        );
    }

    #[test]
    fn an_agents_tab_has_its_service_workers_bypassed_once_while_the_hold_is_on() {
        let mut hold = agents_tab();
        hold.created(&page("U1", None), Instant::now());
        assert!(!hold.bypassing(TAB), "the hold is off");
        hold.turned(true);
        assert!(hold.bypassing(TAB));
        assert!(!hold.bypassing(TAB), "once");
        assert!(!hold.bypassing("U1"), "the user's tab keeps them");
        assert_eq!(hold.unbypassed(), [TAB.to_string()]);
        assert!(hold.bypassing(TAB), "given back, bypassed again");
    }

    /// A core with repository `p`, its task `t` and a session of it, in `dir`.
    fn core_with_session(dir: &std::path::Path) -> (Core, i64) {
        let paths = crate::Paths {
            data_dir: dir.join("data"),
            worktrees_root: dir.join("worktrees"),
            claude_config: dir.join("claude.json"),
            codex_config: dir.join("codex.toml"),
            opencode_config_dir: dir.join("opencode"),
            grok_config: dir.join("grok/config.toml"),
            cursor_mcp: dir.join("cursor/mcp.json"),
            chrome_caches: None,
        };
        let backend = Arc::new(crate::agent::FakeBackend::default());
        let core = Core::with_backend(paths, backend).expect("opens");
        let task = {
            let store = core.store();
            let project = store.project_insert("p", dir).expect("inserts");
            let task = crate::store::NewTask {
                project_id: project.id,
                name: "t",
                branch: "b",
                base_ref: "main",
                worktree_path: dir,
                slot: 1,
                environment: None,
                branch_made: true,
                issue: None,
                tracker_issue: None,
                fetched_head: None,
                account: None,
                group_task: None,
            };
            store.task_insert(&task).expect("inserts")
        };
        let options = crate::SessionOptions::default();
        let session = core.session_insert(task.id, &options).expect("inserts");
        (core, session.id)
    }

    /// The site answers recorded in `session`, by question.
    fn site_answers(core: &Core, session: i64) -> Vec<(String, SiteAnswer)> {
        let events = core.session_events(session).expect("reads");
        let answers = events.into_iter().filter_map(|event| match event {
            AgentEvent::SiteAnswered { request_id, answer } => Some((request_id, answer)),
            _ => None,
        });
        answers.collect()
    }

    #[tokio::test]
    async fn a_question_no_browser_holds_is_closed_as_gone_when_answered() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (core, session) = core_with_session(dir.path());
        let question = Question {
            id: "site-1-2-3-1".into(),
            session,
            tab: TAB.into(),
            host: "new.test".into(),
            url: "https://new.test/".into(),
            local: false,
            requests: vec!["r1".into()],
        };
        // Asked by a Swarmed that crashed since, or whose answer could not be written.
        assert!(said(&core, session, site_asked(&question)));
        let late = core.browser_site_answer(session, &question.id, SiteChoice::Once);
        let said_why = match late.await {
            Err(Error::Browser { reason, .. }) => reason,
            other => panic!("not refused: {other:?}"),
        };
        assert!(said_why.contains("no longer waits"), "{said_why}");
        assert_eq!(
            site_answers(&core, session),
            [(question.id.clone(), SiteAnswer::Gone)]
        );
        // Closed once: answered again, nothing more is said.
        let again = core.browser_site_answer(session, &question.id, SiteChoice::Task);
        assert!(again.await.is_err());
        assert_eq!(site_answers(&core, session).len(), 1);
    }

    #[test]
    fn what_was_asked_and_never_answered_is_left_open() {
        let mut open = Vec::new();
        let asked = |id: &str| AgentEvent::SiteAsked {
            request_id: id.into(),
            host: "new.test".into(),
            url: "https://new.test/".into(),
            tab: TAB.into(),
            local: false,
        };
        let answered = |id: &str| AgentEvent::SiteAnswered {
            request_id: id.into(),
            answer: SiteAnswer::Once,
        };
        follow_question(&mut open, 1, asked("a"));
        follow_question(&mut open, 1, asked("b"));
        follow_question(&mut open, 2, asked("a"));
        follow_question(&mut open, 1, answered("a"));
        follow_question(&mut open, 3, answered("b"));
        follow_question(&mut open, 1, AgentEvent::Text { text: "on".into() });
        assert_eq!(open, [(1, "b".to_string()), (2, "a".to_string())]);
    }
}
