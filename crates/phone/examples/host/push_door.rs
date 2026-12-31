//! The door for pushes, by which a phone gets its notices while its app is closed or locked
//! (`crates/serve/src/phone/requests/push.rs`). What is said of them there is judged in `pushes.rs`.
//!
//! **It says on the screen that a phone registered,** and if so at another address than before, that it
//! ended that or asked for a sample, and what it was refused. Neither there nor in an answer is anything
//! of its address, its key or its secret.

use std::collections::BTreeSet;
use std::future::pending;
use std::time::Instant;

use serde_json::json;
use swarmed_protocol::{
    Method, PUSH_END_PATH, PUSH_TRY_PATH, PushRegistration, PushTried, RequestHead, WaitingKind,
};
use tokio::sync::watch;

use crate::known::Known;
use crate::moods::Mood;
use crate::pushes::{Address, Pushes};
use crate::reply::Reply;
use crate::talk::Talk;
use crate::{Key, say};

/// The longest registration that is read, in bytes.
pub(crate) const LONGEST: usize = 8 * 1024;

/// What one phone that is in asks about its notices by.
#[derive(Clone)]
pub(crate) struct PushDoor {
    known: watch::Sender<Known>,
    phone: Key,
    /// Whether this is a host from before there was any.
    is_missing: bool,
}

/// What a phone may ask for here.
enum Asked {
    Standing,
    Registers,
    Ends,
    Tries,
}

impl Asked {
    fn by(head: &RequestHead) -> Result<Self, Reply> {
        match (head.path.as_str(), head.method) {
            ("/", Method::Get) => Ok(Self::Standing),
            ("/", Method::Post) => Ok(Self::Registers),
            ("/", _) => Err(Reply::other_way("GET and POST")),
            (PUSH_END_PATH, Method::Post) => Ok(Self::Ends),
            (PUSH_TRY_PATH, Method::Post) => Ok(Self::Tries),
            (PUSH_END_PATH | PUSH_TRY_PATH, _) => Err(Reply::other_way("POST")),
            _ => Err(Reply::nothing_here()),
        }
    }
}

impl PushDoor {
    pub(crate) fn new(known: &watch::Sender<Known>, phone: Key, mood: Mood) -> Self {
        Self {
            known: known.clone(),
            phone,
            is_missing: mood == Mood::Keeps,
        }
    }

    /// What comes of a request, whose body `talk` still has to bring if it has one.
    pub(crate) async fn given(&self, head: &RequestHead, talk: &mut Talk) -> Result<Reply, Reply> {
        if self.is_missing {
            return Err(Reply::nothing_here());
        }
        match Asked::by(head)? {
            Asked::Standing => {
                let (_, standing) = self.does(Pushes::standing).await?;
                Ok(Reply::json(200, &json!(standing)))
            }
            Asked::Registers => self.registers(registration(head, talk).await?).await,
            Asked::Ends => self.ends().await,
            Asked::Tries => self.tries().await,
        }
    }

    async fn registers(&self, to: PushRegistration) -> Result<Reply, Reply> {
        let off = without(&to.off);
        let registers = |pushes: &mut Pushes, phone: &Key| pushes.registers(*phone, to);
        let (name, address) = self.does(registers).await?;
        say(&format!("{name} is registered for notices{off}."));
        if let Some(said) = said_of(address) {
            say(said);
        }
        Ok(Reply::json(200, &json!({})))
    }

    async fn ends(&self) -> Result<Reply, Reply> {
        let ends = |pushes: &mut Pushes, phone: &Key| {
            pushes.ends(phone);
            Ok(())
        };
        let (name, ()) = self.does(ends).await?;
        say(&format!("{name} wants no notices any more."));
        Ok(Reply::json(200, &json!({})))
    }

    async fn tries(&self) -> Result<Reply, Reply> {
        let sample = |pushes: &mut Pushes, phone: &Key| pushes.sample(phone, Instant::now());
        let (name, tried) = self.does(sample).await?;
        let came = came(tried);
        say(&format!(
            "{name} asked for a sample, and hears that {came}."
        ));
        Ok(Reply::json(200, &json!(tried)))
    }

    /// Does `what` for the phone, and gives what came of it, behind what the phone calls itself.
    async fn does<T>(
        &self,
        what: impl FnOnce(&mut Pushes, &Key) -> Result<T, Reply>,
    ) -> Result<(String, T), Reply> {
        let mut came = None;
        self.known.send_if_modified(|known| {
            let name = known.name_of(&self.phone).map(str::to_owned);
            came = name.map(|name| (name, what(&mut known.pushes, &self.phone)));
            // Nobody waits for how notices stand.
            false
        });
        let Some((name, came)) = came else {
            // It is not paired any more, and is told so as its link ends, which this goes with.
            return pending().await;
        };
        if let Err(refused) = &came {
            let error = refused.said()["error"].to_string();
            say(&format!(
                "{name} asked about its notices, and hears: {error}"
            ));
        }
        came.map(|came| (name, came))
    }
}

/// Where the phone gets its pushes, as `talk` brings it.
async fn registration(head: &RequestHead, talk: &mut Talk) -> Result<PushRegistration, Reply> {
    let body = talk.body(head.length, LONGEST).await?;
    PushRegistration::read(&body).map_err(|_| {
        let said = "This Swarmed cannot read where the phone gets its notices.";
        Reply::refused(400, said, None)
    })
}

/// What there is to say of the address that a phone gave.
const fn said_of(address: Address) -> Option<&'static str> {
    match address {
        Address::AsBefore => None,
        Address::Another => Some("It gave another address than before."),
        Address::WasDead => {
            Some("It gave an address that was dead before, where no notice would come.")
        }
    }
}

/// What a phone hears of its sample.
const fn came(tried: PushTried) -> &'static str {
    match tried {
        PushTried::Sent => "Google took it, though none was sent",
        PushTried::Gone => "Google does not know its address any more",
        PushTried::NotReached => "it did not get to Google",
        PushTried::Unknown => "nobody knows what came of it",
    }
}

/// The kinds that the phone's user turned off there, as the end of a sentence.
fn without(off: &BTreeSet<WaitingKind>) -> String {
    let named = off.iter().map(|kind| match kind {
        WaitingKind::NeedsYou => "needs you",
        WaitingKind::Failed => "failed",
        WaitingKind::Finished => "finished",
    });
    let named: Vec<&str> = named.collect();
    if named.is_empty() {
        return String::new();
    }
    format!(", without these kinds: {}", named.join(", "))
}
