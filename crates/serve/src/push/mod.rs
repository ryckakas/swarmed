//! Sends the pushes that tell a phone whose app is closed or locked what waits (#874), or that its user
//! revoked it (#876). Whether there is one, for whom, and what it says is the core's to decide
//! (`swarmed-core`'s `phone_push.rs`), which hands it out whole; this takes it to Google's push service
//! and brings the answer back.
//!
//! - **Beside the two ways in** ([`follow`]), as a loop of its own. The core is asked whenever something
//!   happened that could change what waits or who is told of it, when it said to ask again, after each
//!   answer, and every [`LOOKED_EVERY`]: another Swarmed, or the user by hand, changes the settings or
//!   revokes a phone without a word here. So it also runs while no phone is paired, and with notices
//!   off: the last phone may have been revoked before this Swarmed was started. With nobody to tell, the
//!   core answers from the settings and its list of revoked phones.
//! - **No phone waits for another's answer.** Each push is a task of its own, and the core hands out
//!   one at a time for a phone.
//! - **A store or a key that cannot be read is no reason to hurry:** the core is asked again after
//!   [`AFTER_AN_ERROR`].
//! - **It ends as this Swarmed leaves,** with what is on its way. A push whose answer nobody heard is
//!   sent again by the next one, and says the same.
//! - **One client for all of it** (`client.rs`), also for the sample that a phone asks for
//!   (`phone/requests/push.rs`).

mod client;

use std::sync::Weak;
use std::time::{Duration, Instant};

use swarmed_core::{
    Core, PhonePushMessage, PhonePushNext, PhonePushTime, SessionEvent, changes_inbox,
};
use swarmed_protocol::PushTried;
use tokio::sync::broadcast::Receiver;
use tokio::task::JoinSet;
use tokio::time::{Interval, MissedTickBehavior, sleep, sleep_until};

pub(crate) use self::client::PushService;
use crate::next_look;

/// How often the core is asked though nothing happened. What waits has to for five seconds before a
/// phone is told, so more often would tell nobody sooner.
pub(crate) const LOOKED_EVERY: Duration = Duration::from_secs(5);

/// How long there is between two times at least, however much happens.
const APART: Duration = Duration::from_millis(100);

/// How long it is left alone after it could not say.
const AFTER_AN_ERROR: Duration = Duration::from_secs(5);

/// Sends each push that is due, for as long as the core is there and does not leave.
pub(crate) async fn follow(core: Weak<Core>, service: PushService) {
    let Some(there) = core.upgrade() else {
        return;
    };
    let (heard, leaving) = (there.subscribe(), there.phones_leaving());
    drop(there);
    tokio::select! {
        biased;
        () = leaving => {}
        () = sends(&core, &service, heard) => {}
    }
}

async fn sends(core: &Weak<Core>, service: &PushService, mut heard: Receiver<SessionEvent>) {
    let mut looks = tokio::time::interval(LOOKED_EVERY);
    looks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut under_way = JoinSet::new();
    let mut again = None;
    while is_time(&mut looks, &mut heard, &mut under_way, again).await {
        again = hands_over(core, service, &mut under_way).await;
        sleep(APART).await;
    }
}

/// Waits until the core is to be asked: something happened, a push that was `under_way` has its
/// answer, or it is time for it `again`. Says `false` once the core has gone.
async fn is_time(
    looks: &mut Interval,
    heard: &mut Receiver<SessionEvent>,
    under_way: &mut JoinSet<()>,
    again: Option<Instant>,
) -> bool {
    let again = async {
        match again {
            Some(at) => sleep_until(at.into()).await,
            None => std::future::pending().await,
        }
    };
    tokio::select! {
        there = next_look(looks, heard, changes_inbox) => there,
        Some(_) = under_way.join_next() => true,
        () = again => true,
    }
}

/// Sends all that is due now. Gives when to ask again, if the core says so.
async fn hands_over(
    core: &Weak<Core>,
    service: &PushService,
    under_way: &mut JoinSet<()>,
) -> Option<Instant> {
    loop {
        let next = next(core).await?;
        let Some(message) = next.message else {
            return next.ask_again;
        };
        let (core, service) = (Weak::clone(core), service.clone());
        under_way.spawn(async move {
            service.sends(core, message).await;
        });
    }
}

/// What the core says is next. None once it has gone, or, after a while, if it cannot say.
async fn next(core: &Weak<Core>) -> Option<PhonePushNext> {
    let core = core.upgrade()?;
    let asked = move || core.phone_push_next(PhonePushTime::now());
    let next = tokio::task::spawn_blocking(asked).await;
    let next = next.ok().and_then(Result::ok);
    if next.is_none() {
        sleep(AFTER_AN_ERROR).await;
    }
    next
}

impl PushService {
    /// Sends `message`, and tells the core what came of it. Gives what a phone hears of that which
    /// asked for a sample, or none if the core has gone meanwhile or cannot keep it.
    pub(crate) async fn sends(
        &self,
        core: Weak<Core>,
        message: PhonePushMessage,
    ) -> Option<PushTried> {
        let answer = self.answers(&message).await;
        let core = core.upgrade()?;
        let told = move || core.phone_push_came(message, answer, PhonePushTime::now());
        tokio::task::spawn_blocking(told).await.ok()?.ok()
    }
}
