//! The first messages with a caller, from its call until a phone is in or was told why it is not.
//!
//! - **Few get this far:** paired phones, those the user revoked, and whoever pairs. Everybody
//!   else's call is refused before it is a connection (`door.rs`).
//! - **Whose the key is, is asked once more** after the handshake proved it ([`who`]): the door went
//!   by the relay's word, and by what was known a moment ago. Who pairs is met in `pairing.rs`.
//! - **Nothing before the whole handshake.** `Accepting` gives a connection only once the
//!   caller's last handshake message came, which proves its key. It has to be the one the relay
//!   named, or the connection is closed without a word. iroh's server side always lets a caller
//!   that was here before send early data, which anyone can record and send again: such a caller
//!   never finishes its handshake, so it gets no answer, is not marked as seen, and has no more
//!   than a caller's place until its time is over.
//! - **One time limit for all of it** (`Limits::meeting`), from the first packet: who is slow, or
//!   says nothing, is gone after it. The handshake of a caller that is not paired has a shorter
//!   one of its own, since it holds a place that all callers share (`places.rs`).
//! - **A phone is kept before it is welcomed,** and looked up once more then: revoked at any
//!   moment after that, it is cut off with the others (`serving.rs`), and revoked just before, it
//!   is found out here.
//! - **"Not paired" is for a phone the user revoked,** and for no other that calls ([`device`]): it
//!   forgets all it holds of this host. Whoever is not paired and was not revoked, as when the store
//!   is an older copy put back, hears "try again". Only a phone that has just taken itself off the
//!   list hears "not paired" too, on the connections it still has (`requests/leave.rs`).
//! - **Once a phone is in, it asks** (`requests/`), and hears where the host is found (`telling.rs`), on
//!   the stream of these messages, which is not finished for it. This stays with it until its
//!   connection has ended.
//! - **An app that is put away says goodbye,** and its user has seen what waits then, if it listened to
//!   the events: an app that is shown does, and one that only says in the background where it gets its
//!   pushes does not. What waits at that moment comes to the phone without a sound
//!   (`Core::phone_push_seen`). A connection that ended in any other way says nothing of its user.
//! - **What a paired phone says it is, is noted before the two are found to fit,** its version and
//!   the numbers it speaks: the list of devices is where the user reads that a phone has to be updated,
//!   above all one that is turned away for it. Nothing is noted of any other caller: who pairs says
//!   the same (`pairing.rs`), and is nobody yet.
//! - **A refusal has to arrive.** Closing at once could lose the words, so the connection stays
//!   until the phone has closed it or a short time is over. The code it is closed with says the
//!   same, for when the words were lost all the same.

use std::sync::Arc;
use std::time::Duration;

use iroh::EndpointId;
use iroh::endpoint::{Accepting, Connection, ConnectionError, Incoming, SendStream};
use swarmed_core::{Core, KEY_BYTES, PhoneCaller, PhoneHostKey, PhonePushTime};
use swarmed_protocol::{Answer, CloseCode, Hello};
use tokio::time::{Instant, sleep, timeout, timeout_at};

use super::pairing::Asking;
use super::phones::{Phone, close};
use super::places::Place;
use super::serving::Host;
use super::talk::Talk;
use super::telling::tells;

/// A call that came by a relay, and for which there is a place.
pub(super) struct Call {
    pub(super) incoming: Incoming,
    /// The caller, as the relay names it.
    pub(super) named: EndpointId,
    pub(super) place: Place,
}

/// Whose a key is that a connection has proven.
enum Who {
    /// The phone paired as the device with this id.
    Paired(i64),
    /// Whoever has a pairing code: the key is the code's.
    HasCode,
    /// A phone that has claimed a code.
    Asks,
    /// Nobody who gets any further: what the connection is to end with.
    Nobody(CloseCode),
}

/// Who a caller turned out to be that stays.
enum Met {
    /// A paired phone, which is in, with the stream to say more to it on.
    In(Phone, SendStream),
    /// A phone that waits for the user's yes, and is not.
    Waits(Asking),
}

/// Meets who is calling, or refuses it, and stays with a phone that got in, or that waits for the
/// user's yes, until its connection has ended.
pub(super) async fn meet(host: Arc<Host>, call: Call) {
    let until = Instant::now() + host.limits.meeting;
    let Some(handshake) = host.admits(&call.named, &call.place).await else {
        call.incoming.refuse();
        sleep(host.limits.refused).await;
        drop(call.place);
        return;
    };
    let Ok(accepting) = call.incoming.accept() else {
        return;
    };
    let Some(connection) = proven(accepting, call.named, handshake).await else {
        return;
    };
    let met = timeout_at(until, host.met(&connection)).await;
    drop(call.place);
    match met.unwrap_or(Err(CloseCode::NotUnderstood)) {
        Ok(Met::In(phone, to_app)) => host.stays_with(phone, to_app).await,
        Ok(Met::Waits(asking)) => {
            let code = host.waits(&connection, asking).await;
            close(&connection, code);
        }
        Err(code) => close(&connection, code),
    }
    host.phones.forget(&connection);
}

/// The connection, once its handshake is through and it proved the key the relay `named`, within
/// `handshake`. With another key it is closed without a word: a place, and a look into the store,
/// went to somebody else.
pub(crate) async fn proven(
    accepting: Accepting,
    named: EndpointId,
    handshake: Duration,
) -> Option<Connection> {
    let connection = timeout(handshake, accepting).await.ok()?.ok()?;
    if connection.remote_id() == named {
        return Some(connection);
    }
    close(&connection, CloseCode::NotUnderstood);
    None
}

/// Whether the app itself has ended its connection, as it does when its user puts it away, by why that
/// ended. A phone that lost its network says nothing.
fn says_goodbye(ended: Option<&ConnectionError>) -> bool {
    let Some(ConnectionError::ApplicationClosed(close)) = ended else {
        return false;
    };
    CloseCode::from_number(close.error_code.into_inner()) == Some(CloseCode::Done)
}

/// The device paired with this key, or what its connection is to end with. "Not paired" only when
/// the core is sure that the user revoked it.
pub(super) fn device(
    core: &Core,
    under: &PhoneHostKey,
    key: &[u8; KEY_BYTES],
) -> Result<i64, CloseCode> {
    match who(core, under, key) {
        Who::Paired(device) => Ok(device),
        Who::Nobody(told) => Err(told),
        // Revoked, and about to be paired again.
        Who::HasCode | Who::Asks => Err(CloseCode::TryAgain),
    }
}

/// Whose this key is.
fn who(core: &Core, under: &PhoneHostKey, key: &[u8; KEY_BYTES]) -> Who {
    match core.phone_app(under, key) {
        Ok(Some(device)) => return Who::Paired(device.id),
        Ok(None) => {}
        Err(_) => return Who::Nobody(CloseCode::TryAgain),
    }
    match core.phone_caller(under, key) {
        Ok(PhoneCaller::Code) => Who::HasCode,
        Ok(PhoneCaller::Asking) => Who::Asks,
        Ok(PhoneCaller::Revoked) => Who::Nobody(CloseCode::NotPaired),
        Ok(PhoneCaller::Paired | PhoneCaller::Unknown) | Err(_) => Who::Nobody(CloseCode::TryAgain),
    }
}

impl Host {
    /// Says the first word to who is calling, and hears what it has to say. An error is what to
    /// close the connection with.
    async fn met(&self, connection: &Connection) -> Result<Met, CloseCode> {
        let key = *connection.remote_id().as_bytes();
        match self.who_is(key).await? {
            Who::Paired(device) => self.comes_in(connection, key, device).await,
            Who::HasCode => Err(self.claimed(connection, key).await),
            Who::Asks => self.asked(connection, key).await.map(Met::Waits),
            Who::Nobody(code) => Err(self.refused(connection, code).await),
        }
    }

    /// Keeps a paired phone, welcomes it, and hears its answer.
    async fn comes_in(
        &self,
        connection: &Connection,
        key: [u8; KEY_BYTES],
        device: i64,
    ) -> Result<Met, CloseCode> {
        let phone = Phone {
            device,
            key,
            connection: connection.clone(),
        };
        if let Err(code) = self.kept(phone.clone()).await {
            return Err(self.refused(connection, code).await);
        }
        let talk = self.welcomed(connection, key).await?;
        Ok(Met::In(phone, talk.into_more()))
    }

    /// Answers what a phone that is in asks for, and tells it what there is to tell, until its
    /// connection has ended. Notes that end.
    async fn stays_with(self: &Arc<Self>, phone: Phone, to_app: SendStream) {
        let (connection, key) = (phone.connection.clone(), phone.key);
        let told = async {
            tells(self.holds.clone(), to_app).await;
            // A phone that takes no words is served all the same.
            std::future::pending::<()>().await;
        };
        let listened = tokio::select! {
            listened = self.serves(phone) => listened,
            () = told => false,
        };
        self.phones.forget(&connection);
        let goodbye = says_goodbye(connection.close_reason().as_ref());
        if listened && goodbye && !self.phones.is_in(&key) {
            self.was_put_away(key).await;
        }
        self.notes(key).await;
    }

    /// Tells the core that the user has just put the phone's app away, having looked at it: what waits
    /// now is no news to them. Before it is noted that the phone is gone, from when on it is told.
    async fn was_put_away(&self, key: [u8; KEY_BYTES]) {
        let Some(core) = self.core.upgrade() else {
            return;
        };
        let under = self.key.clone();
        let seen = move || core.phone_push_seen(&under, &key, PhonePushTime::now());
        // Where it cannot be kept, what waits counts as new.
        let _kept = tokio::task::spawn_blocking(seen).await;
    }

    /// Keeps the connection of a paired phone among those that are in.
    async fn kept(&self, phone: Phone) -> Result<(), CloseCode> {
        let Phone { device, key, .. } = phone;
        self.phones.keep(phone)?;
        // A revoke between the two would otherwise be seen at the next check only.
        match self.who_is(key).await? {
            Who::Paired(now) if now == device => Ok(()),
            Who::Nobody(code) => Err(code),
            Who::Paired(_) | Who::HasCode | Who::Asks => Err(CloseCode::TryAgain),
        }
    }

    /// Whose this key is ([`who`]).
    async fn who_is(&self, key: [u8; KEY_BYTES]) -> Result<Who, CloseCode> {
        let core = self.core.upgrade().ok_or(CloseCode::Going)?;
        let under = self.key.clone();
        let looked = tokio::task::spawn_blocking(move || who(&core, &under, &key));
        looked.await.map_err(|_| CloseCode::TryAgain)
    }

    /// Says to who is calling that it does not get in, and gives the word time to arrive. Gives
    /// back `code`, to close the connection with.
    async fn refused(&self, connection: &Connection, code: CloseCode) -> CloseCode {
        let hello = match code {
            CloseCode::NotPaired => Hello::NotPaired,
            _ => Hello::TryAgain,
        };
        let arrived = async {
            let _talk = Talk::of_one_word(connection, &hello).await;
            connection.closed().await
        };
        let _closed = timeout(self.limits.farewell, arrived).await;
        code
    }

    /// Welcomes the paired phone with this key, and hears whether its protocol fits.
    async fn welcomed(
        &self,
        connection: &Connection,
        key: [u8; KEY_BYTES],
    ) -> Result<Talk, CloseCode> {
        let hello = Hello::Welcome(self.welcome.clone());
        let talk = Talk::begun(connection, &hello).await;
        let mut talk = talk.ok_or(CloseCode::NotUnderstood)?;
        let answer = talk.answer().await.ok_or(CloseCode::NotUnderstood)?;
        self.heard(key, &answer).await;
        // There is only one number yet. Once there is another, requests have to go by it.
        let agreed = answer.agreed().map(|_number| talk);
        agreed.ok_or(CloseCode::VersionsDoNotFit)
    }

    /// Notes what the paired phone with this key says it is. What cannot be noted is said again as it
    /// connects next, and keeps no phone out.
    async fn heard(&self, key: [u8; KEY_BYTES], answer: &Answer) {
        let Some(core) = self.core.upgrade() else {
            return;
        };
        let (under, answer) = (self.key.clone(), answer.clone());
        let noting = tokio::task::spawn_blocking(move || {
            core.phone_app_said(&under, &key, &answer.version, &answer.speaks)
        });
        let _noted = noting.await;
    }
}

#[cfg(test)]
mod tests {
    use iroh::endpoint::{ApplicationClose, VarInt};

    use super::*;

    #[test]
    fn only_the_apps_own_end_is_a_goodbye() {
        let closed = |code: u32| {
            ConnectionError::ApplicationClosed(ApplicationClose {
                error_code: VarInt::from_u32(code),
                reason: "".into(),
            })
        };
        assert!(says_goodbye(Some(&closed(CloseCode::Done.number()))));
        let others = [
            CloseCode::NotPaired,
            CloseCode::TryAgain,
            CloseCode::VersionsDoNotFit,
            CloseCode::Going,
            CloseCode::NotUnderstood,
        ];
        for other in others.map(CloseCode::number).into_iter().chain([99]) {
            assert!(!says_goodbye(Some(&closed(other))), "{other}");
        }
        for lost in [
            ConnectionError::TimedOut,
            ConnectionError::Reset,
            ConnectionError::LocallyClosed,
        ] {
            assert!(!says_goodbye(Some(&lost)), "{lost}");
        }
        assert!(!says_goodbye(None));
    }
}
