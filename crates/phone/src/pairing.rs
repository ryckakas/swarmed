//! Pairing with a host by the code it shows (#858).
//!
//! - **The phone calls with its own key first** ([`Phone::pair`]). A host that welcomes it knows it
//!   already: nobody is asked, the code stays usable, and the phone goes by the code's relays from
//!   then on. So the app has nothing to say about whether it was paired before.
//! - **Refused, or told that it is not paired, it claims the code.** The code holds the seed of a
//!   key, which the host lets in as long as the code waits. With it the phone says what it is
//!   called and which key is its own. That key gets an endpoint of its own, which closes right
//!   after.
//! - **Then it calls with its own key again,** which proves that it has it. The host says a number,
//!   and both show it while the user is asked.
//! - **A claim that gets no reply may have arrived,** so the phone calls with its own key all the
//!   same. Claiming a code twice with one key does no harm: the host gives the same answer.
//! - **A connection lost while the user is asked is made again,** until the time is over. If the
//!   host welcomes the phone then, the user has said yes. A host that says "try again" meanwhile,
//!   or a word this version does not know, is called again too: it may still be asking.
//! - **An app that comes back to the front calls again at once** ([`Pairing::try_now`]), with a new
//!   endpoint, for the reason that `kept.rs` has. That is the usual way: the user looks at the host's
//!   screen meanwhile, or at a page on it, and the connection may be dead by then without a word.
//!   Refusals count as before, and so does the time.
//! - **"Not paired" never comes out of here.** The app forgets all it holds of a host at these
//!   words, while a phone that was revoked is just about to be let in again, with the same key.

use std::fmt;
use std::sync::Arc;
use std::thread;

use swarmed_protocol::{BadCode, Claim, Hello, NAME_LENGTH, PairingCode, PairingWord, Welcome};
use tokio::sync::watch;
use tokio::task::AbortHandle;
use tokio::time::timeout;

use crate::call::{Call, Caller};
use crate::earlier::Earlier;
use crate::host::Host;
use crate::key::PhoneKey;
use crate::link::Link;
use crate::phone::{Phone, ReachError, Side, Unreached};
use crate::wanted::Wanted;

/// How often in a row a host has to refuse a phone that waits for the yes before that counts.
///
/// It also refuses while it has no room, and for about 3 seconds as it quits. Another Swarmed on
/// its data may then take over, which knows the pairing. With the pause between two calls, this
/// many are at least 10 seconds.
const REFUSALS: u32 = 10;

/// A pairing code, as the phone scanned it or its user pasted it.
///
/// Whoever has it can answer in the phone's place, so `Debug` shows nothing of it.
#[derive(Clone)]
pub struct Code {
    host: Host,
    /// The key the code holds the seed of.
    key: PhoneKey,
}

/// What came of [`Phone::pair`].
#[derive(Debug)]
pub enum Pair {
    /// The host knows the phone already, and nobody has to be asked. It is reached with this, as
    /// by [`Phone::reach`]. From now on the app keeps the code's [`Host`] in place of the one it
    /// had, for the relays it names.
    Known(Link),
    /// The host's user is being asked.
    Asked(Pairing),
}

/// A pairing that waits for the yes of the host's user, while both sides show the same number.
///
/// It waits and calls again by itself, also while nobody asks for its answer. Dropping it ends
/// that, and so does [`Pairing::end`]. So does calling [`Phone::reach`] or [`Phone::pair`] again, and
/// [`Phone::close`].
pub struct Pairing {
    number: String,
    host_name: String,
    answer: watch::Receiver<Answered>,
    waiting: AbortHandle,
    wanted: Arc<Wanted>,
}

/// What came of the wait for the yes, or none while it goes on.
type Answered = Option<Result<(), PairError>>;

/// Why a phone was not paired.
///
/// None of these makes the app forget a host it is paired with, or the phone's key for it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PairError {
    /// Another phone has used the code. Only a new one pairs.
    #[error("another phone has used this code")]
    Used,
    /// The code's time was over before the phone claimed it. A phone that claimed it in time, and
    /// claims it again after the time for the yes ran out, hears this too.
    #[error("this code has expired")]
    Expired,
    /// The number was shown, and nobody said yes or no in time.
    #[error("nobody said yes on the host in time")]
    Unanswered,
    /// The host's user said no.
    #[error("the phone was refused on the host")]
    Refused,
    /// The pairing was ended on the host, as when the command that showed the code was stopped or
    /// a new code was made.
    #[error("the pairing was ended on the host")]
    Ended,
    /// The host knows no such code, or not this pairing any more. It says so by refusing the call,
    /// which a host does too that has no room for a moment or is about to quit.
    ///
    /// A phone that was revoked hears "not paired" once its new pairing is long over, and that is
    /// this one too.
    #[error("the host refused the call: it does not know this code, or has no room for a moment")]
    NotKnown,
    /// The two speak no protocol number in common. The code stays usable, so the same one pairs
    /// once the older side is updated, if it is still valid.
    #[error("this app and the host, Swarmed {host_version}, are too far apart in version")]
    VersionsDoNotFit {
        /// Which of the two has to be updated.
        older: Side,
        /// The Swarmed version of the host, as `0.4.41`, or empty if it said none.
        host_version: String,
    },
    /// The host did not come to say anything. After the number was shown, its user may have said
    /// yes all the same: [`Phone::pair`] with the same code finds out. Never with
    /// [`Unreached::Refused`], which is [`PairError::NotKnown`] here.
    #[error("the host was not reached")]
    NotReached(Unreached),
    /// The host answered and cannot say now, or said something this version does not know. After
    /// the number was shown, the phone calls again by itself, and this is only how it stood once
    /// the time was over.
    #[error("the host cannot answer now")]
    TryAgain,
    /// The app itself ended it: by [`Pairing::end`], or as it called again with the same [`Phone`] or
    /// closed it.
    #[error("the app has ended this pairing")]
    Stopped,
    /// A mistake in here ended the wait for the yes. The host's user may have said yes all the same:
    /// [`Phone::pair`] with the same code finds out.
    #[error("a mistake in the app has ended this pairing")]
    Broke,
}

/// What a host says to the phone's own key: that it is in, or how its pairing stands.
enum Heard {
    Welcome(Welcome),
    Word(PairingWord),
}

/// What came of claiming a code.
enum Claimed {
    Heard(PairingWord),
    /// The claim went out and nothing came back, for this reason. It may have arrived.
    Unheard(PairError),
}

impl Code {
    /// Reads a code as it was scanned, pasted or typed.
    pub fn read(text: &str) -> Result<Self, BadCode> {
        let code = PairingCode::read(text)?;
        let host = Host::new(&code.host, &code.relays).map_err(|_| BadCode::NotOne)?;
        Ok(Self {
            host,
            key: PhoneKey::from_bytes(&code.secret),
        })
    }

    /// The host that shows the code. By its [`Host::id`] the app finds the [`Phone`] it already has
    /// for that host, if any, and pairs with that one.
    #[must_use]
    pub const fn host(&self) -> &Host {
        &self.host
    }
}

impl Phone {
    /// Pairs with the host that shows `code`, under `name`: up to where its user is asked, or
    /// through if the host knows the phone already.
    ///
    /// As [`Phone::reach`] does, it ends what this phone had open, and waits for a call that is
    /// under way. After an error the same code may be tried again, unless the error says that it is
    /// used or over.
    pub async fn pair(&self, code: &Code, name: &str) -> Result<Pair, PairError> {
        let turn = self.caller.next_turn();
        let mut earlier = self.caller.earlier.lock().await;
        if let Some(link) = self.known(turn, &mut earlier, &code.host).await? {
            return Ok(Pair::Known(link));
        }
        let once = self.caller.with_key(code.key.clone());
        let claimed = claim(&once, &code.host, self.claim(name)).await;
        // The host has said its word. Closing waits for its last packets, about a second, which the
        // user need not wait for.
        tokio::spawn(async move { once.close().await });
        let why = match claimed? {
            Claimed::Heard(PairingWord::CallAgain) => None,
            Claimed::Heard(word) => return Err(ending(&word)),
            Claimed::Unheard(why) => Some(why),
        };
        let asked = self.ask(turn, &mut earlier, &code.host).await;
        match (asked, why) {
            // Then the claim did not arrive, and the code itself may be fine.
            (Err(PairError::NotKnown), Some(why)) => Err(why),
            (asked, _) => asked,
        }
    }

    /// The connection to a host that knows the phone already, or none if the phone has to claim the
    /// code: the host refuses it, revoked it, or waits for the yes to an earlier claim of it. That
    /// one may be over, and of another code, so it is not gone on with here.
    async fn known(
        &self,
        turn: u64,
        earlier: &mut Option<Earlier>,
        host: &Host,
    ) -> Result<Option<Link>, PairError> {
        match self.caller.call(turn, earlier, host).await {
            Ok((call, Hello::Welcome(welcome))) => {
                Ok(Some(self.caller.welcomed(call, welcome).await?))
            }
            Ok((_, Hello::Pair(_) | Hello::NotPaired))
            | Err(ReachError::NotPaired | ReachError::NotReached(Unreached::Refused)) => Ok(None),
            Ok((_, Hello::TryAgain)) => Err(PairError::TryAgain),
            Err(error) => Err(error.into()),
        }
    }

    fn claim(&self, name: &str) -> Claim {
        Claim {
            name: name.chars().take(NAME_LENGTH).collect(),
            key: self.caller.key().public(),
        }
    }

    /// Calls with the phone's own key after the claim, for the number.
    async fn ask(
        &self,
        turn: u64,
        earlier: &mut Option<Earlier>,
        host: &Host,
    ) -> Result<Pair, PairError> {
        match hear(&self.caller, turn, earlier, host).await? {
            (call, Heard::Welcome(welcome)) => {
                Ok(Pair::Known(self.caller.welcomed(call, welcome).await?))
            }
            (
                call,
                Heard::Word(PairingWord::Number {
                    number,
                    host: host_name,
                }),
            ) => {
                let waiting = Waiting {
                    caller: Arc::clone(&self.caller),
                    host: host.clone(),
                    number,
                    turn,
                    wanted: Arc::default(),
                };
                Ok(Pair::Asked(waiting.begin(call, host_name)))
            }
            (_, Heard::Word(word)) => Err(ending(&word)),
        }
    }
}

/// Claims the code whose key `once` has.
async fn claim(once: &Caller, host: &Host, claim: Claim) -> Result<Claimed, PairError> {
    let frame = claim.framed().map_err(|_| PairError::TryAgain)?;
    let mut earlier = once.earlier.lock().await;
    let (mut call, hello) = once.call(once.turn(), &mut earlier, host).await?;
    match hello {
        Hello::Pair(numbers) => once.agree(&mut call, numbers).await?,
        Hello::NotPaired => return Err(PairError::NotKnown),
        Hello::Welcome(_) | Hello::TryAgain => return Err(PairError::TryAgain),
    };
    // Whatever goes wrong from here on, the claim may have arrived.
    let word = async {
        once.say(&mut call, &frame).await?;
        call.all_said();
        once.word(&mut call).await
    };
    Ok(match word.await {
        Ok(word) => Claimed::Heard(word),
        Err(error) => Claimed::Unheard(error.into()),
    })
}

/// Calls with the phone's own key, and hears whether it is in or how its pairing stands.
async fn hear(
    caller: &Caller,
    turn: u64,
    earlier: &mut Option<Earlier>,
    host: &Host,
) -> Result<(Call, Heard), PairError> {
    let (mut call, hello) = caller.call(turn, earlier, host).await?;
    let heard = match hello {
        Hello::Welcome(welcome) => Heard::Welcome(welcome),
        Hello::Pair(numbers) => {
            caller.agree(&mut call, numbers).await?;
            call.all_said();
            Heard::Word(caller.word(&mut call).await?)
        }
        Hello::NotPaired => return Err(PairError::NotKnown),
        Hello::TryAgain => return Err(PairError::TryAgain),
    };
    Ok((call, heard))
}

/// How a pairing ends with `word`. One that ends none is out of place, which is "try again".
const fn ending(word: &PairingWord) -> PairError {
    match word {
        PairingWord::Used => PairError::Used,
        PairingWord::Expired => PairError::Expired,
        PairingWord::Refused => PairError::Refused,
        PairingWord::Ended => PairError::Ended,
        PairingWord::CallAgain
        | PairingWord::Number { .. }
        | PairingWord::Paired
        | PairingWord::TryAgain => PairError::TryAgain,
    }
}

/// How a pairing ends with `word` once the number was shown.
fn answer(word: &PairingWord) -> Result<(), PairError> {
    match word {
        PairingWord::Paired => Ok(()),
        PairingWord::Expired => Err(PairError::Unanswered),
        other => Err(ending(other)),
    }
}

/// How many refusals in a row there are with `error`, or none if the wait is over with it.
const fn refusals_after(before: u32, error: &PairError) -> Option<u32> {
    match error {
        PairError::NotReached(_) | PairError::TryAgain => Some(0),
        PairError::NotKnown if before + 1 < REFUSALS => Some(before + 1),
        _ => None,
    }
}

/// What the task that waits for the yes holds, to say what came of it.
///
/// If that ends without an answer, this says why, as `Keeps` does in `kept.rs`.
struct Says(watch::Sender<Answered>);

impl Drop for Says {
    fn drop(&mut self) {
        let why = if thread::panicking() {
            PairError::Broke
        } else {
            PairError::Stopped
        };
        self.0.send_modify(|answer| {
            answer.get_or_insert(Err(why));
        });
    }
}

/// Has `wait` go on beside the app. Gives where its answer comes out, and what ends it.
fn beside(
    wait: impl Future<Output = Result<(), PairError>> + Send + 'static,
) -> (watch::Receiver<Answered>, AbortHandle) {
    let (says, answer) = watch::channel(None);
    let says = Says(says);
    let waiting = tokio::spawn(async move {
        let answer = wait.await;
        says.0.send_replace(Some(answer));
    });
    (answer, waiting.abort_handle())
}

/// The wait for the yes, which goes on beside the app.
struct Waiting {
    caller: Arc<Caller>,
    host: Host,
    number: String,
    /// What the app asked for as this began: once it asks for anything else, this ends.
    turn: u64,
    wanted: Arc<Wanted>,
}

impl Waiting {
    fn begin(self, call: Call, host_name: String) -> Pairing {
        let number = self.number.clone();
        let wanted = Arc::clone(&self.wanted);
        let (answer, waiting) = beside(self.answer(call));
        Pairing {
            number,
            host_name,
            answer,
            waiting,
            wanted,
        }
    }

    async fn answer(self, call: Call) -> Result<(), PairError> {
        let mut unreached = PairError::NotReached(Unreached::Silent);
        let answered = timeout(self.caller.limits.yes, self.wait(call, &mut unreached)).await;
        answered.unwrap_or(Err(unreached))
    }

    /// Waits for the word that ends the pairing, and calls again as often as the connection is lost,
    /// the host cannot say, or the app wants it. Why the phone does not wait on a connection at the
    /// moment stands in `unreached`, for when the time is over.
    async fn wait(&self, mut call: Call, unreached: &mut PairError) -> Result<(), PairError> {
        loop {
            let word = self.wanted.unless(self.caller.limits.young, call.word());
            let word = word.await.and_then(Result::ok);
            *unreached = match word.map(|word| answer(&word)) {
                // The host may still be asking its user, whose yes would pair the phone.
                Some(Err(PairError::TryAgain)) => PairError::TryAgain,
                // The connection ends as `call` goes, which tells the host that its word arrived.
                Some(answer) => return answer,
                // It is lost, or it is not waited on any more, since the app wants another call.
                None => PairError::NotReached(Unreached::NoAnswer),
            };
            call = match self.call_again(unreached).await? {
                Some(again) => again,
                None => return Ok(()),
            };
            *unreached = PairError::NotReached(Unreached::Silent);
        }
    }

    /// The connection the phone waits on from now on, or none if it is paired by now.
    async fn call_again(&self, unreached: &mut PairError) -> Result<Option<Call>, PairError> {
        let mut refusals = 0;
        loop {
            self.still_wanted()?;
            self.waits().await;
            let young = self.caller.young().await;
            let error = match self.wanted.unless(young, self.called()).await {
                // It was broken off, and the wish that did so is still there.
                None => continue,
                Some(Err(error)) => error,
                Some(called) => return called,
            };
            refusals = refusals_after(refusals, &error).ok_or_else(|| error.clone())?;
            *unreached = error;
        }
    }

    /// Waits for a moment, or until the app wants a call, which then begins with a new endpoint.
    async fn waits(&self) {
        let pause = timeout(self.caller.limits.pause, self.wanted.comes());
        if pause.await.is_ok() {
            // Where the app has asked for something else, the call finds that out.
            let _still_ours = self.caller.begins_anew(self.turn).await;
        }
    }

    async fn called(&self) -> Result<Option<Call>, PairError> {
        let earlier = self.caller.held(self.turn).await;
        let mut earlier = earlier.ok_or(PairError::Stopped)?;
        match hear(&self.caller, self.turn, &mut earlier, &self.host).await? {
            (_, Heard::Welcome(_)) => Ok(None),
            (call, Heard::Word(PairingWord::Number { number, .. })) if number == self.number => {
                Ok(Some(call))
            }
            // The number on the phone's screen is no longer the one the host's user is asked about.
            // No refusal, after which it would call again: the host says that this one is over.
            (_, Heard::Word(PairingWord::Number { .. })) => Err(PairError::Ended),
            (_, Heard::Word(word)) => answer(&word).map(|()| None),
        }
    }

    /// An error once the app has asked for something else.
    fn still_wanted(&self) -> Result<(), PairError> {
        if self.caller.turn() == self.turn {
            Ok(())
        } else {
            Err(PairError::Stopped)
        }
    }
}

impl Pairing {
    /// The number to show. The user says yes on the host only if it shows the same.
    #[must_use]
    pub fn number(&self) -> &str {
        &self.number
    }

    /// What the host is called. It may be empty.
    #[must_use]
    pub fn host_name(&self) -> &str {
        &self.host_name
    }

    /// Waits until the host's user has said yes, and the phone is paired. The app then keeps the
    /// code's [`Host`] and the phone's key, and calls [`Phone::reach`].
    ///
    /// It may be dropped and asked again: the answer stays.
    pub async fn answered(&self) -> Result<(), PairError> {
        let mut answer = self.answer.clone();
        let answered = answer.wait_for(Option::is_some).await;
        let answer = answered.ok().and_then(|answer| answer.clone());
        answer.unwrap_or(Err(PairError::Stopped))
    }

    /// Has the phone call the host again now, for when the app comes back to the front or the network
    /// changed. The pairing's time stays as it is.
    ///
    /// It may be called as often as there is a reason to: what began a moment ago is left alone.
    pub fn try_now(&self) {
        self.wanted.now();
    }

    /// Ends the wait. Whoever waits for the answer hears [`PairError::Stopped`], unless it had come.
    ///
    /// The host's user may still say yes, and the phone is then paired all the same:
    /// [`Phone::pair`] with the same code finds out.
    pub fn end(&self) {
        self.waiting.abort();
    }
}

impl Drop for Pairing {
    fn drop(&mut self) {
        self.end();
    }
}

impl From<ReachError> for PairError {
    fn from(error: ReachError) -> Self {
        match error {
            ReachError::NotPaired | ReachError::NotReached(Unreached::Refused) => Self::NotKnown,
            ReachError::TryAgain => Self::TryAgain,
            // The app keeps nothing of a host that it is not paired with.
            ReachError::VersionsDoNotFit {
                older,
                host_version,
                host_speaks: _,
            } => Self::VersionsDoNotFit {
                older,
                host_version,
            },
            ReachError::NotReached(unreached) => Self::NotReached(unreached),
        }
    }
}

impl fmt::Debug for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Code").finish_non_exhaustive()
    }
}

impl fmt::Debug for Pairing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pairing")
            .field("number", &self.number)
            .field("host_name", &self.host_name)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use std::future::{pending, ready};
    use std::sync::Arc;
    use std::time::Duration;

    use tokio::task::yield_now;
    use tokio::time::timeout;

    use super::{PairError, Pairing, beside};

    fn pairing(wait: impl Future<Output = Result<(), PairError>> + Send + 'static) -> Pairing {
        let (answer, waiting) = beside(wait);
        Pairing {
            number: "4821".into(),
            host_name: "Studio".into(),
            answer,
            waiting,
            wanted: Arc::default(),
        }
    }

    async fn answered(pairing: &Pairing) -> Result<(), PairError> {
        let answered = timeout(Duration::from_secs(20), pairing.answered()).await;
        answered.expect("an answer")
    }

    async fn breaks() -> Result<(), PairError> {
        yield_now().await;
        panic!("a mistake in here");
    }

    #[tokio::test]
    async fn a_wait_that_panics_broke_and_one_that_is_ended_has_stopped() {
        let broke = pairing(breaks());
        assert_eq!(answered(&broke).await, Err(PairError::Broke));
        broke.end();
        assert_eq!(answered(&broke).await, Err(PairError::Broke));

        let ended = pairing(pending());
        ended.end();
        assert_eq!(answered(&ended).await, Err(PairError::Stopped));
    }

    #[tokio::test]
    async fn an_answer_that_came_stays_as_the_wait_ends() {
        let refused = pairing(ready(Err(PairError::Refused)));
        assert_eq!(answered(&refused).await, Err(PairError::Refused));
        refused.end();
        assert_eq!(answered(&refused).await, Err(PairError::Refused));
    }
}
