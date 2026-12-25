//! What a phone that pairs and the host say to each other (#858). What it hears is the core's to
//! say (`swarmed-core`'s `phone_pairing.rs`); this carries it, and lets nobody in.
//!
//! - **Two calls.** With the key of a code, a phone claims that code: it hears whether the two speak
//!   the same protocol, says one small message, hears one word, and is gone. With its own key, it
//!   hears the number both sides show, waits for the yes, and hears how it ended. A phone that was
//!   paired calls once more, as any paired phone does (`meeting.rs`).
//! - **A phone that does not fit uses nothing up:** the claim comes only after the answer that says
//!   whether it does.
//! - **It never counts as a paired phone.** It shares the few places of all callers (`places.rs`), is
//!   not kept among the phones that are in (`phones.rs`), and may open no stream.
//! - **Who waits for the yes holds no place,** since that takes minutes. There is one such connection
//!   at a time: the phone that asks may come again, from another network, and the newest is the one
//!   that is told.
//! - **The core is asked again every moment** (`Limits::asks_every`). The yes is said in another
//!   process, which tells this one nothing. While the store or the host key cannot be read, the
//!   phone hears nothing and goes on waiting: only an end is told as one.
//! - **The word that ends it has to arrive.** The connection stays until it has, or its time is over.
//!   That is also why the endpoint stays open for a while after a pairing has ended.

use std::sync::{Mutex, MutexGuard, PoisonError};

use iroh::endpoint::Connection;
use swarmed_core::{Core, KEY_BYTES, PhoneHostKey};
use swarmed_protocol::{Claim, CloseCode, Hello, Numbers, PairingWord, frame};
use tokio::time::{sleep, timeout};

use super::phones::close;
use super::serving::Host;
use super::talk::Talk;

/// A phone that was told the number, and waits.
pub(super) struct Asking {
    key: [u8; KEY_BYTES],
    number: String,
    talk: Talk,
}

/// The connection of the phone that waits for the yes, if one does.
#[derive(Default)]
pub(super) struct Waiting(Mutex<Option<Connection>>);

impl Waiting {
    /// Has `connection` be the one that waits. The one before ends.
    fn begin(&self, connection: &Connection) {
        let before = self.lock().replace(connection.clone());
        if let Some(before) = before {
            close(&before, CloseCode::Done);
        }
    }

    /// Lets go of `connection`, unless another waits in its place by now.
    fn forget(&self, connection: &Connection) {
        let ended = connection.stable_id();
        self.lock().take_if(|waits| waits.stable_id() == ended);
    }

    /// Ends the one that waits with `code`.
    pub(super) fn end(&self, code: CloseCode) {
        if let Some(waits) = self.lock().take() {
            close(&waits, code);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Connection>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Waits until the pairing of the phone with this key, which shows `number`, has ended.
async fn ended(host: &Host, key: [u8; KEY_BYTES], number: &str) -> Result<PairingWord, CloseCode> {
    loop {
        sleep(host.limits.asks_every).await;
        // While none can be told, the store may only be busy, and the phone waits anyway.
        let now = host.pairing_of(key).await?;
        if let Some(word) = now.and_then(|now| last_of(now, number)) {
            return Ok(word);
        }
    }
}

/// The word that ends a pairing whose phone shows `number`, if `now` says that it has ended.
fn last_of(now: PairingWord, number: &str) -> Option<PairingWord> {
    match now {
        PairingWord::Number { number: now, .. } if now == number => None,
        // The phone has claimed another code since, and calls for that one's number.
        PairingWord::Number { .. } => Some(PairingWord::Ended),
        // No end: how it stands cannot be told now, and may be at the next look.
        PairingWord::TryAgain => None,
        word => Some(word),
    }
}

impl Host {
    /// Hears the claim of a caller that proved the key of a code, `code_key`, and says what came of
    /// it. Gives what to close the connection with.
    pub(super) async fn claimed(
        &self,
        connection: &Connection,
        code_key: [u8; KEY_BYTES],
    ) -> CloseCode {
        match self.claim_of(connection, code_key).await {
            Ok((talk, word)) => {
                self.last_word(connection, talk, &word).await;
                CloseCode::Done
            }
            Err(code) => code,
        }
    }

    /// Takes the claim, and gives what to say to it.
    async fn claim_of(
        &self,
        connection: &Connection,
        code_key: [u8; KEY_BYTES],
    ) -> Result<(Talk, PairingWord), CloseCode> {
        let mut talk = self.fitting(connection).await?;
        let body = talk.hear(frame::CLAIM).await;
        let claim = body.and_then(|body| Claim::read(&body).ok());
        let claim = claim.ok_or(CloseCode::NotUnderstood)?;
        let word = self.asked_core(move |core, under| {
            core.phone_pairing_claim(under, &code_key, &claim.name, &claim.key)
        });
        let word = word.await?.unwrap_or(PairingWord::TryAgain);
        Ok((talk, word))
    }

    /// Tells a caller that claimed a code, and proved its own key now, how its pairing stands. While
    /// the user is asked that is the number, and the phone is to wait ([`Host::waits`]). Otherwise
    /// it is what to close the connection with.
    pub(super) async fn asked(
        &self,
        connection: &Connection,
        key: [u8; KEY_BYTES],
    ) -> Result<Asking, CloseCode> {
        let mut talk = self.fitting(connection).await?;
        let word = self.pairing_of(key).await?;
        let word = word.unwrap_or(PairingWord::TryAgain);
        let PairingWord::Number { number, .. } = &word else {
            self.last_word(connection, talk, &word).await;
            return Err(CloseCode::Done);
        };
        let frame = word.framed().map_err(|_| CloseCode::TryAgain)?;
        talk.say(&frame).await.ok_or(CloseCode::NotUnderstood)?;
        self.waiting.begin(connection);
        Ok(Asking {
            key,
            number: number.clone(),
            talk,
        })
    }

    /// Stays with a phone that waits for the yes until its pairing has ended, and says how. Gives
    /// what to close the connection with.
    pub(super) async fn waits(&self, connection: &Connection, asking: Asking) -> CloseCode {
        let Asking { key, number, talk } = asking;
        let ended = tokio::select! {
            ended = ended(self, key, &number) => ended,
            _ = connection.closed() => Err(CloseCode::Done),
        };
        // Before the word: another phone that comes to wait must not cut this one off from it.
        self.waiting.forget(connection);
        let word = match ended {
            Ok(word) => word,
            Err(code) => return code,
        };
        if word == PairingWord::Paired {
            // So that it has places of its own when it calls next.
            self.check_wanted.notify_one();
        }
        let said = self.last_word(connection, talk, &word);
        let _in_time = timeout(self.limits.meeting, said).await;
        CloseCode::Done
    }

    /// Says that the phone may pair, and hears whether the two speak the same protocol.
    async fn fitting(&self, connection: &Connection) -> Result<Talk, CloseCode> {
        let hello = Hello::Pair(Numbers::new(self.welcome.version.as_str()));
        let talk = Talk::begun(connection, &hello).await;
        let mut talk = talk.ok_or(CloseCode::NotUnderstood)?;
        let answer = talk.answer().await.ok_or(CloseCode::NotUnderstood)?;
        // There is only one number yet, so nothing goes by which it is.
        let agreed = answer.agreed().map(|_number| talk);
        agreed.ok_or(CloseCode::VersionsDoNotFit)
    }

    /// Says `word`, the last one, and gives it time to arrive and the phone time to go: one that has
    /// read it closes the connection itself.
    async fn last_word(&self, connection: &Connection, mut talk: Talk, word: &PairingWord) {
        let Ok(frame) = word.framed() else { return };
        if talk.say(&frame).await.is_some() {
            talk.arrived().await;
            let _closed = timeout(self.limits.farewell, connection.closed()).await;
        }
    }

    /// How the pairing of the phone with this key stands, or none if that cannot be told now.
    async fn pairing_of(&self, key: [u8; KEY_BYTES]) -> Result<Option<PairingWord>, CloseCode> {
        self.asked_core(move |core, under| core.phone_pairing_called(under, &key))
            .await
    }

    /// What the core answers to `ask`, or none for an error, whose words are not for a phone.
    async fn asked_core(
        &self,
        ask: impl FnOnce(&Core, &PhoneHostKey) -> Result<PairingWord, swarmed_core::Error>
        + Send
        + 'static,
    ) -> Result<Option<PairingWord>, CloseCode> {
        let core = self.core.upgrade().ok_or(CloseCode::Going)?;
        let under = self.key.clone();
        let asked = tokio::task::spawn_blocking(move || ask(&core, &under).ok());
        Ok(asked.await.ok().flatten())
    }
}
