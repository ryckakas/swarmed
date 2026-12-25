//! The first messages with whoever calls, from the handshake until a phone is in or refused.
//!
//! - **Nothing before the whole handshake.** `Accepting` gives a connection only once the
//!   caller's last handshake message came, which proves its key. iroh's server side always lets a
//!   caller that was here before send early data, which anyone can record and send again: such a
//!   caller never finishes its handshake, so it gets no answer, is not marked as seen, and has no
//!   more than a caller's place until its time is over.
//! - **One time limit for all of it** (`Limits::meeting`), from the first packet: who is slow, or
//!   says nothing, is gone after it. A stranger's handshake has a shorter one of its own, since
//!   until it is through nobody has proven anything, and strangers share few places
//!   (`places.rs`).
//! - **A phone is kept before it is welcomed,** and looked up once more then: revoked at any
//!   moment after that, it is cut off with the others (`serving.rs`), and revoked just before, it
//!   is found out here.
//! - **A refusal has to arrive.** Closing at once could lose the words, so the connection stays
//!   until the phone has closed it or a short time is over. The code it is closed with says the
//!   same, for when the words were lost all the same.

use std::sync::Arc;

use iroh::endpoint::{Accepting, Connection, RecvStream};
use swarmed_core::KEY_BYTES;
use swarmed_protocol::{Answer, CloseCode, Hello, frame};
use tokio::time::{Instant, timeout, timeout_at};

use super::phones::{Phone, close};
use super::places::Place;
use super::serving::Host;

/// Meets who is calling, and stays with a phone that got in until its connection has ended.
pub(super) async fn meet(host: Arc<Host>, accepting: Accepting, place: Place) {
    let until = Instant::now() + host.limits.meeting;
    let Ok(Ok(connection)) = timeout(place.handshake, accepting).await else {
        return;
    };
    let met = timeout_at(until, host.met(&connection)).await;
    drop(place);
    match met.unwrap_or(Err(CloseCode::NotUnderstood)) {
        // #859: the phone's requests are taken here, for as long as it is connected.
        Ok(()) => drop(connection.closed().await),
        Err(code) => close(&connection, code),
    }
    host.phones.forget(&connection);
}

impl Host {
    /// Says the first word to who is calling, and hears the answer of a phone that is paired. An
    /// error is what to close the connection with.
    async fn met(&self, connection: &Connection) -> Result<(), CloseCode> {
        if let Err(code) = self.admitted(connection).await {
            self.refused(connection, code).await;
            return Err(code);
        }
        self.welcomed(connection).await
    }

    /// Whether the key this connection proved is a paired phone's, which is then kept.
    async fn admitted(&self, connection: &Connection) -> Result<(), CloseCode> {
        let key = *connection.remote_id().as_bytes();
        let device = self.device_of(key).await?;
        self.phones.keep(Phone {
            device,
            key,
            connection: connection.clone(),
        })?;
        // A revoke between the two would otherwise be seen at the next check only.
        if self.device_of(key).await? == device {
            Ok(())
        } else {
            Err(CloseCode::TryAgain)
        }
    }

    /// The device with this key. "Not paired" only when the core is sure of it.
    async fn device_of(&self, key: [u8; KEY_BYTES]) -> Result<i64, CloseCode> {
        let core = self.core.upgrade().ok_or(CloseCode::Going)?;
        let under = self.key.clone();
        match tokio::task::spawn_blocking(move || core.phone_app(&under, &key)).await {
            Ok(Ok(Some(device))) => Ok(device.id),
            Ok(Ok(None)) => Err(CloseCode::NotPaired),
            _ => Err(CloseCode::TryAgain),
        }
    }

    /// Says to who is calling that it does not get in, and gives the word time to arrive.
    async fn refused(&self, connection: &Connection, code: CloseCode) {
        let hello = match code {
            CloseCode::NotPaired => Hello::NotPaired,
            _ => Hello::TryAgain,
        };
        let arrived = async {
            let _from_app = said(connection, &hello).await;
            connection.closed().await
        };
        let _closed = timeout(self.limits.farewell, arrived).await;
    }

    /// Welcomes a paired phone, and hears whether its protocol fits.
    async fn welcomed(&self, connection: &Connection) -> Result<(), CloseCode> {
        let hello = Hello::Welcome(self.welcome.clone());
        let from_app = said(connection, &hello).await;
        let mut from_app = from_app.ok_or(CloseCode::NotUnderstood)?;
        let answer = answer(&mut from_app).await;
        let answer = answer.ok_or(CloseCode::NotUnderstood)?;
        // #859 goes by the number the two agreed on, of which there is only one yet.
        let agreed = answer.agreed().map(|_number| ());
        agreed.ok_or(CloseCode::VersionsDoNotFit)
    }
}

/// Says `hello` on a stream of the host's own, and gives the way back.
async fn said(connection: &Connection, hello: &Hello) -> Option<RecvStream> {
    let frame = hello.framed().ok()?;
    let (mut to_app, from_app) = connection.open_bi().await.ok()?;
    to_app.write_all(&frame).await.ok()?;
    to_app.finish().ok()?;
    Some(from_app)
}

/// What the app says back. A length over the limit is refused before there is room made for it.
async fn answer(from_app: &mut RecvStream) -> Option<Answer> {
    let mut prefix = [0; frame::PREFIX];
    from_app.read_exact(&mut prefix).await.ok()?;
    let length = frame::body_length(prefix, frame::FIRST_MESSAGE).ok()?;
    let mut body = vec![0; length];
    from_app.read_exact(&mut body).await.ok()?;
    Answer::read(&body).ok()
}
