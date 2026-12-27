//! Which relay the host is found at, what is said when none takes it, and how it goes over to others
//! while phones are connected.

use std::sync::Arc;
use std::time::Duration;

use iroh::{RelayConfig, RelayMap, SecretKey};
use swarmed_core::phone_words::NO_USABLE_RELAY;
use swarmed_core::{PHONE_RELAYS, PhoneConnection};
use swarmed_phone::{Code, Host, Kept, Pair, Phone, PhoneKey, Request, Standing, Way};
use tokio::time::{sleep, timeout};

use super::phone_cut_off::{all_heard, view};
use super::phone_raw::{HeldUp, RawPhone, call, press};
use super::phone_world::{
    Http, PATIENCE, Relay, Running, StandIn, Ui, Valve, World, beside, hurried, limited, opened,
    phone, raw, relay, through, until, ways, world,
};
use crate::LOOK_EVERY;
use crate::desk::Desk;
use crate::phone::{Limits, Serving, Wanted, Ways};

/// Long enough for the host to have looked at its settings again.
const A_LOOK: Duration = LOOK_EVERY.saturating_add(Duration::from_millis(500));

/// Long enough for iroh to have gone over to another relay, had it a reason to: it did within three
/// seconds.
const GOES_OVER: Duration = Duration::from_secs(4);

/// A host with a phone of `key` paired.
fn paired(key: &PhoneKey) -> World {
    let host = world();
    host.pair(key);
    host
}

/// A phone knows all of a host's relays, and the host is at whichever is nearest to it.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_knows_several_relays_finds_the_host_at_the_one_it_is_on() {
    let key = PhoneKey::generate();
    let host = paired(&key);
    let (here, elsewhere) = (relay().await, relay().await);
    let _up = host.up(ways(&here.map)).await;
    let orders = [[&here.url, &elsewhere.url], [&elsewhere.url, &here.url]];
    for relays in orders {
        let app = phone(&key);
        app.reach(&host.host(&relays)).await.expect("gets in");
        app.close().await;
    }

    // The other one no longer runs at all.
    let gone = elsewhere.url.clone();
    elsewhere.stop().await;
    for relays in [[&here.url, &gone], [&gone, &here.url]] {
        let app = phone(&key);
        app.reach(&host.host(&relays)).await.expect("gets in");
        app.close().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_relay_that_takes_no_version_of_this_iroh_is_told_apart() {
    let host = paired(&PhoneKey::generate());
    let old = Http::answering("426 Upgrade Required").await;
    let _follows = host.follow(ways(&old.url.clone().into()));
    let stands = host.stands(|now| matches!(now, PhoneConnection::RelayRefuses { .. }));
    let PhoneConnection::RelayRefuses { since, relay } = stands.await else {
        unreachable!("waited for it");
    };
    assert!(since > 0);
    assert_eq!(relay, old.url.to_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn once_its_relay_has_gone_it_says_so_and_since_when() {
    let host = paired(&PhoneKey::generate());
    let relay = relay().await;
    let _up = host.up(ways(&relay.map)).await;
    let url = relay.url.clone();
    relay.stop().await;
    let stands = host.stands(|now| matches!(now, PhoneConnection::NoRelay { .. }));
    let PhoneConnection::NoRelay { since, why } = stands.await else {
        unreachable!("waited for it");
    };
    assert!(since > 0);
    // iroh's own words for it would name addresses, this machine's among them.
    assert_eq!(why, format!("the relay {url} could not be reached"));
}

/// A host at one relay with a phone paired, whose user may name another one.
struct Moves {
    host: World,
    desk: Arc<Desk>,
    key: PhoneKey,
    device: i64,
    old: Relay,
    new: Relay,
    up: Running,
}

impl Moves {
    async fn new() -> Self {
        Self::with(&[], |ways| ways).await
    }

    /// The same, where the user may name any of `others` too, and the endpoint opens as `changed`
    /// says.
    ///
    /// The old relay is one the user may name again, so it is known as well: by its address alone it
    /// would come back with address discovery at iroh's own port, where nobody listens here.
    async fn with(others: &[&RelayMap], changed: impl FnOnce(Ways) -> Ways) -> Self {
        let host = world();
        let key = PhoneKey::generate();
        let device = host.pair(&key);
        let (old, new) = (relay().await, relay().await);
        let named = [others, &[&old.map, &new.map]].concat();
        let ways = Ways {
            limits: hurried(),
            ..beside(&old.map, &named)
        };
        let desk = host.desk(Ui);
        let up = host.up_with(&desk, changed(ways)).await;
        Self {
            host,
            desk,
            key,
            device,
            old,
            new,
            up,
        }
    }

    /// The host as a phone knows it that was paired at the old relay.
    fn before(&self) -> Host {
        self.host.host(&[&self.old.url])
    }

    fn after(&self) -> Host {
        self.host.host(&[&self.new.url])
    }

    /// The app of its phone, which keeps a link up, and has one that is direct by now.
    async fn kept(&self) -> (Phone, Kept) {
        let app = phone(&self.key);
        let kept = app.keep(&self.before());
        let direct =
            |now: &Standing| matches!(now, Standing::Up { way, .. } if *way == Way::Direct);
        until("a direct link", || direct(&kept.standing()).then_some(())).await;
        (app, kept)
    }

    /// Another paired phone, which has no way to the host but through the old relay.
    async fn through_the_old(&self) -> RawPhone {
        let key = PhoneKey::generate();
        self.host.pair(&key);
        // The place it has of its own comes with the next check, and a shared one does too.
        let caller = raw(SecretKey::from_bytes(&key.to_bytes()), Some(&self.old.map));
        let caller = opened(caller.clear_ip_transports()).await;
        RawPhone::with(caller, through(&self.old, self.host.id())).await
    }

    /// Has the user name the new relay alone.
    fn go_over(&self) {
        self.host.name_relays(&[self.new.url.as_str()]);
    }

    /// Waits until the host is at `relay`; `when` says which wait this is, should it be in vain.
    async fn is_at(&self, relay: &Relay, when: &str) {
        let wanted = relay.url.to_string();
        let there = |now: &_| matches!(now, PhoneConnection::Relay { relay } if *relay == wanted);
        let is_new = relay.url == self.new.url;
        let which = if is_new { "new" } else { "old" };
        let what = format!("the host to be at the {which} relay {when}");
        until(&what, || {
            there(&self.host.core.phone_connection()).then_some(())
        })
        .await;
    }

    /// Waits until the endpoint has no other relay than the new one: without that it has none.
    async fn has_only(self) {
        self.is_at(&self.new, "before it is the only one").await;
        sleep(hurried().relays_overlap * 2).await;
        self.new.stop().await;
        self.host
            .stands(|now| matches!(now, PhoneConnection::NoRelay { .. }))
            .await;
        sleep(Duration::from_secs(1)).await;
        let now = self.host.core.phone_connection();
        assert!(matches!(now, PhoneConnection::NoRelay { .. }), "{now:?}");
    }
}

/// Waits until `kept` was told that the host is found elsewhere than `known` says: where. `what`
/// says which wait this is, should it be in vain.
async fn told(kept: &Kept, known: &Host, what: &str) -> Host {
    let told = timeout(PATIENCE, kept.host_after(known)).await;
    let told = told.unwrap_or_else(|_| panic!("waited too long for the phone to be told {what}"));
    told.unwrap_or_else(|| panic!("the link was over before the phone was told {what}"))
}

fn overview() -> Request {
    Request::call("overview", "{}")
}

#[tokio::test(flavor = "multi_thread")]
async fn with_every_relay_swapped_a_phone_stays_connected_and_later_finds_the_host_at_the_new_one()
{
    let moves = Moves::with(&[], |ways| Ways {
        limits: Limits {
            of_one_phone: 1,
            ..ways.limits
        },
        ..ways
    });
    let moves = moves.await;
    let (_app, kept) = moves.kept().await;
    let kept = Arc::new(kept);
    let events = kept.events().await.expect("listens");
    let held = HeldUp::new(&moves.desk).await;
    let request = view(&press(&moves.desk, "under-way-as-the-relays-change"));
    let asks = Arc::clone(&kept);
    let under_way = tokio::spawn(async move { asks.ask(&request).await });
    let begun = || (moves.desk.presses().devices() == 1).then_some(());
    until("the press to begin", begun).await;

    moves.go_over();
    assert_eq!(
        told(&kept, &moves.before(), "of the new relay").await,
        moves.after()
    );
    moves.is_at(&moves.new, "with a request under way").await;
    sleep(hurried().relays_overlap * 2).await;
    assert!(!under_way.is_finished(), "it was not held up");
    drop(held);
    let answer = timeout(PATIENCE, under_way)
        .await
        .expect("the answer held up, in time");
    let answer = answer.expect("asks").expect("an answer");
    assert_eq!(answer.status, 200);

    // The host lets go of the link, since the phone comes in once more. It tries again after a
    // second, and by then the old relay is no more. Were that gone before, the phone could miss that
    // its link was closed (`serving.rs`).
    let once_more = RawPhone::new(&moves.host, &moves.new, &moves.key).await;
    all_heard(events).await;
    let is_up = |up: bool| {
        let now = kept.standing();
        (matches!(now, Standing::Up { .. }) == up).then_some(())
    };
    until("the link to go", || is_up(false)).await;
    moves.old.stop().await;
    drop(once_more);
    until("the next one", || is_up(true)).await;
    let answer = timeout(PATIENCE, kept.ask(&overview())).await;
    assert_eq!(
        answer
            .expect("an answer over the next link, in time")
            .expect("an answer")
            .status,
        200
    );
    let devices = moves.host.core.paired_devices().expect("lists");
    assert_eq!(devices.len(), 1);
}

/// As a phone on a mobile network, whose link never goes directly, of a version from before there
/// were any words.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_takes_no_words_and_is_on_the_old_relay_stays_and_is_served() {
    let moves = Moves::new().await;
    let through_it = moves.through_the_old().await;
    let served = async || {
        let answered = through_it.asks_with(&call("overview", 2), b"{}").await;
        assert_eq!(answered.head.status, 200);
    };
    served().await;
    moves.go_over();
    moves.is_at(&moves.new, "with a phone on the old one").await;
    served().await;
    sleep(hurried().relays_overlap * 2).await;
    served().await;
    assert!(through_it.connection.close_reason().is_none());
}

/// It is told as much as fits into its window, which is less than a word.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_does_not_read_what_it_is_told_holds_up_nobody() {
    let moves = Moves::new().await;
    let key = PhoneKey::generate();
    moves.host.pair(&key);
    let (deaf, _unread) = RawPhone::unread(&moves.host, &moves.old, &key, 16).await;
    let (_app, kept) = moves.kept().await;
    moves.go_over();
    assert_eq!(
        told(
            &kept,
            &moves.before(),
            "of the new relay, beside one that does not read"
        )
        .await,
        moves.after()
    );
    let answered = deaf.asks_with(&call("overview", 2), b"{}").await;
    assert_eq!(answered.head.status, 200);
}

/// It may have been away as the list changed, or have a code from before.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_is_told_the_list_that_holds_as_it_comes_in() {
    let moves = Moves::new().await;
    let app = phone(&moves.key);
    let known = moves.host.host(&[&moves.new.url, &moves.old.url]);
    let kept = app.keep(&known);
    assert_eq!(
        told(&kept, &known, "the list that holds").await,
        moves.before()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_list_that_leads_nowhere_is_told_to_nobody_and_the_corrected_one_is() {
    let nowhere = StandIn::new().await;
    let moves = Moves::with(&[&nowhere.map], |ways| ways).await;
    let (_app, kept) = moves.kept().await;
    moves.host.name_relays(&[nowhere.url().as_str()]);
    tried_again(&nowhere).await;
    moves
        .is_at(&moves.old, "while the list leads nowhere")
        .await;
    assert_eq!(kept.host(), moves.before());
    let other = PhoneKey::generate();
    moves.host.pair(&other);
    let app = phone(&other);
    app.reach(&moves.before()).await.expect("gets in");

    moves.go_over();
    assert_eq!(
        told(&kept, &moves.before(), "the corrected list").await,
        moves.after()
    );
    no_longer_tried(&nowhere).await;
    moves.has_only().await;
}

/// Ways in which relays that went from the list go only as there is a newer one: the moment they stay
/// lasts longer than a test does. The relay the host opens with is the nearest, so the host is there
/// for as long as the endpoint has it, also once the user names it again: iroh measures how far the
/// others are by a request over HTTPS alone, which takes longer than address discovery does.
fn no_end_to_the_overlap(ways: Ways) -> Ways {
    let opens_with = ways.relays.clone().unwrap_or_else(RelayMap::empty);
    let known = ways.known.as_ref().map(|known| {
        let relays = known.urls::<Vec<_>>().into_iter();
        let far = |url| Arc::new(RelayConfig::new(url, None));
        relays
            .map(|url| opens_with.get(&url).unwrap_or_else(|| far(url)))
            .collect()
    });
    Ways {
        known,
        limits: Limits {
            relays_overlap: Duration::from_secs(3600),
            ..ways.limits
        },
        ..ways
    }
}

/// The relays of the first list are still there as the third one comes, which is never proven. Were
/// they to stay, the host would be where no phone looks for it, for as long as the user does not see
/// what is wrong with the third.
#[tokio::test(flavor = "multi_thread")]
async fn while_a_list_leads_nowhere_the_host_is_where_phones_were_told_whatever_was_before() {
    let (nowhere, right) = (StandIn::new().await, relay().await);
    let moves = Moves::with(&[&nowhere.map, &right.map], no_end_to_the_overlap).await;
    let (_app, kept) = moves.kept().await;
    moves.go_over();
    assert_eq!(
        told(&kept, &moves.before(), "the second list").await,
        moves.after()
    );
    moves.host.name_relays(&[nowhere.url().as_str()]);
    tried_again(&nowhere).await;
    moves
        .is_at(&moves.new, "while the third list leads nowhere")
        .await;
    let away = PhoneKey::generate();
    moves.host.pair(&away);
    let app = phone(&away);
    app.reach(&moves.after()).await.expect("gets in");
    assert_eq!(kept.host(), moves.after());

    moves.host.name_relays(&[right.url.as_str()]);
    let corrected = moves.host.host(&[&right.url]);
    assert_eq!(
        told(&kept, &moves.after(), "the corrected list").await,
        corrected
    );
    no_longer_tried(&nowhere).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_user_who_takes_a_change_back_at_once_has_the_host_where_it_was() {
    let moves = Moves::with(&[], no_end_to_the_overlap).await;
    let (_app, kept) = moves.kept().await;
    moves.go_over();
    assert_eq!(
        told(&kept, &moves.before(), "of the change").await,
        moves.after()
    );
    moves.host.name_relays(&[moves.old.url.as_str()]);
    assert_eq!(
        told(&kept, &moves.after(), "that the change was taken back").await,
        moves.before()
    );
    // For a while the host would say so without that relay, too.
    sleep(GOES_OVER).await;
    moves
        .is_at(&moves.old, "once the change was taken back")
        .await;
    let away = PhoneKey::generate();
    moves.host.pair(&away);
    let app = phone(&away);
    app.reach(&moves.before()).await.expect("gets in");
}

/// Waits until an endpoint has come to `nowhere`, has gone, and another one has come.
async fn tried_again(nowhere: &StandIn) {
    let tried = |open: bool| move || ((nowhere.open() > 0) == open).then_some(());
    until("the list to be tried", tried(true)).await;
    until("a pause", tried(false)).await;
    until("the list to be tried again", tried(true)).await;
}

/// Waits until nobody is at `nowhere`, and sees that nobody comes any more.
async fn no_longer_tried(nowhere: &StandIn) {
    until("the endpoint that proves to go", || {
        (nowhere.open() == 0).then_some(())
    })
    .await;
    let seen = nowhere.seen();
    sleep(hurried().longest_pause * 4).await;
    assert_eq!(nowhere.seen(), seen, "the list is still tried");
}

/// What waits for a list goes with a switch, and with Swarmed.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_tries_a_list_any_more_once_the_way_in_is_closed() {
    let turned_off = async |moves: &Moves| {
        moves.host.set(true, false);
        let off = |now: &_| *now == PhoneConnection::Off;
        moves.host.stands(off).await;
    };
    let quits = async |moves: &Moves| {
        moves.host.core.leave().await;
        until("its loop to end", || moves.up.has_ended().then_some(())).await;
    };
    tokio::join!(given_up_after(turned_off), given_up_after(quits));
}

async fn given_up_after(closes: impl AsyncFnOnce(&Moves)) {
    let nowhere = StandIn::new().await;
    let moves = Moves::with(&[&nowhere.map], |ways| ways).await;
    moves.host.name_relays(&[nowhere.url().as_str()]);
    tried_again(&nowhere).await;
    closes(&moves).await;
    no_longer_tried(&nowhere).await;
}

/// Every connection to a relay goes through the valve here, so that it counts them.
#[tokio::test(flavor = "multi_thread")]
async fn the_endpoint_that_proved_a_list_is_gone_once_the_host_is_there() {
    let valve = Valve::new().await;
    let moves = Moves::with(&[], |ways| Ways {
        proxy: Some(valve.url.clone()),
        ..ways
    });
    let moves = moves.await;
    until("the host's own alone, at the old relay", || {
        (valve.passes() == 1).then_some(())
    })
    .await;
    moves.go_over();
    until("others beside it", || (valve.passes() > 1).then_some(())).await;
    moves.is_at(&moves.new, "once that was proven").await;
    // What the host still has at the old one goes with it.
    moves.old.stop().await;
    until("the host's own alone, at the new relay", || {
        (valve.passes() == 1).then_some(())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_list_without_a_usable_relay_leaves_an_open_way_in_open_and_a_closed_one_closed() {
    let moves = Moves::new().await;
    let unusable = || moves.host.name_relays(&["http://relay.example/"]);
    unusable();
    sleep(A_LOOK).await;
    moves
        .is_at(&moves.old, "with a list of which nothing can be used")
        .await;
    let app = phone(&moves.key);
    app.reach(&moves.before()).await.expect("gets in");

    let says_why =
        |now: &_| matches!(now, PhoneConnection::CouldNotOpen(why) if why == NO_USABLE_RELAY);
    moves.host.set(true, false);
    moves.host.stands(|now| *now == PhoneConnection::Off).await;
    moves.host.set(true, true);
    moves.host.stands(says_why).await;
    app.reach(&moves.before())
        .await
        .expect_err("nobody is there");
    moves.go_over();
    moves
        .is_at(&moves.new, "once the way in opened with it")
        .await;

    // Phones know the host by its key, so with another one it cannot stay as it is.
    unusable();
    let other = world();
    other.pair(&PhoneKey::generate());
    let key = moves.host.paths.phone_host_key();
    std::fs::copy(other.paths.phone_host_key(), key).expect("another key");
    moves.host.pair(&PhoneKey::generate());
    moves.host.stands(says_why).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_was_away_scans_again_and_is_the_device_it_was() {
    let moves = Moves::new().await;
    let app = phone(&moves.key);
    let first = app.reach(&moves.before()).await.expect("gets in");
    first.end();
    app.close().await;
    moves.go_over();
    moves.is_at(&moves.new, "while the phone is away").await;
    let (before, after) = (moves.before(), moves.after());
    moves.old.stop().await;
    let found = timeout(Duration::from_secs(3), app.reach(&before)).await;
    assert!(!matches!(found, Ok(Ok(_))), "it got in by the old list");

    let started = moves.host.core.phone_pairing_start().expect("starts");
    let code = Code::read(&started.code).expect("a code");
    assert_eq!(*code.host(), after);
    let paired = app.pair(&code, "Phone").await;
    let Ok(Pair::Known(link)) = paired else {
        panic!("it is not known: {paired:?}");
    };
    assert_eq!(link.ask(&overview()).await.expect("an answer").status, 200);
    let devices = moves.host.core.paired_devices().expect("lists");
    let ids: Vec<i64> = devices.iter().map(|device| device.id).collect();
    assert_eq!(ids, [moves.device]);
}

/// A relay that answers iroh's question for the nearest one and then takes nobody, as one too old for
/// this iroh does. iroh would go over to it (`moving.rs`). The core takes no address without TLS,
/// so the endpoint is given it here.
#[tokio::test(flavor = "multi_thread")]
async fn a_relay_that_only_answers_does_not_take_the_host_off_the_one_it_is_at() {
    let host = world();
    let key = PhoneKey::generate();
    host.pair(&key);
    let (good, bad) = (relay().await, Http::answering("426 Upgrade Required").await);
    let wanted = Wanted {
        key: host.core.phone_host_key().expect("reads").expect("a key"),
        relays: PHONE_RELAYS.map(String::from).to_vec(),
    };
    let ways = limited(&good.map, hurried());
    let serving = Serving::start(wanted, &host.desk(Ui), &ways).await;
    let mut serving = serving.expect("opens");
    let is_there =
        |now: &_| matches!(now, PhoneConnection::Relay { relay } if *relay == good.url.to_string());
    until("the relay", || is_there(&serving.stands()).then_some(())).await;
    let app = phone(&key);
    let known = host.host(&[&good.url]);
    let kept = app.keep(&known);
    until("a link", || {
        matches!(kept.standing(), Standing::Up { .. }).then_some(())
    })
    .await;

    serving.goes_by(bad.url.clone().into());
    let tried = || {
        bad.asked()
            .iter()
            .filter(|line| line.contains("/relay"))
            .count()
    };
    until("the bad one to be tried", || (tried() > 1).then_some(())).await;
    sleep(GOES_OVER).await;
    assert!(is_there(&serving.stands()), "{:?}", serving.stands());
    assert_eq!(kept.host(), known, "the phone was told");
    serving.stop().await;
}
