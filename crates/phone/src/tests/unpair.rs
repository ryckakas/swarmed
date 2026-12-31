//! Taking the phone off a host's list: what each kind of host makes of it, and what the phone has
//! open while it asks and after.

use std::time::Duration;

use iroh::Endpoint;
use swarmed_protocol::{CloseCode, Door, Hello, Method};
use tokio::time::{Instant, timeout};

use super::served::{Asked, asked, both, closes};
use super::{
    Does, PATIENCE, Relay, Seen, call, closed_with, hello, host_on, phone, reaches, relay, takes,
    welcome, welcomes,
};
use crate::call::Limits;
use crate::{Ended, Host, Kept, Phone, Request, Standing, Unpaired};

/// What this version of a host has at no door, in its words.
const NOTHING_HERE: &str = r#"{"error":"Nothing is here."}"#;

/// A host on its relay, and a phone that is paired with it as far as either knows.
struct Pair {
    phone: Phone,
    host: Host,
    endpoint: Endpoint,
    _relay: Relay,
}

impl Pair {
    async fn new() -> Self {
        let relay = relay().await;
        let (endpoint, host) = host_on(&relay).await;
        Self {
            phone: phone(),
            host,
            endpoint,
            _relay: relay,
        }
    }

    /// What comes of it where the host does as told, instead of welcoming the phone.
    async fn turned_away(does: Does) -> Unpaired {
        let pair = Self::new().await;
        let (unpaired, _seen) = pair.unpairs(takes(&pair.endpoint, does)).await;
        unpaired
    }

    /// What comes of it where the host lets the phone in, and then does this with what it asks.
    async fn asked<F: Future<Output = ()>>(does: impl FnOnce(Seen, Asked) -> F) -> Unpaired {
        let pair = Self::new().await;
        let lets_in = async {
            let seen = takes(&pair.endpoint, welcomes()).await;
            let asked = asked(&seen.connection).await;
            does(seen, asked).await;
        };
        pair.unpairs(lets_in).await.0
    }

    /// What comes of it while the host does this. Nothing of the phone's is open after.
    async fn unpairs<T>(&self, host: impl Future<Output = T>) -> (Unpaired, T) {
        let came = both(self.phone.unpair(&self.host), host).await;
        assert_eq!(self.phone.caller.bound().await, None, "it has closed");
        came
    }
}

#[tokio::test]
async fn a_host_that_answers_has_the_phone_off_its_list_and_was_told_no_name_of_it() {
    let unpaired = Pair::asked(|seen, asked| async move {
        let head = &asked.head;
        assert_eq!((head.door, head.method), (Door::Leave, Method::Post));
        assert_eq!((head.path.as_str(), head.length), ("/", 0));
        assert!(head.press.is_none() && head.headers.is_empty());
        asked.answers(200, "{}").await;
        let Seen {
            connection, ending, ..
        } = seen;
        assert_eq!(closed_with(ending).await, CloseCode::Done.number());
        drop(connection);
    });
    assert_eq!(unpaired.await, Unpaired::OffTheList);
}

/// As the phone was revoked before, or as the answer was lost and the host ended the connection
/// behind it.
#[tokio::test]
async fn a_definite_not_paired_is_as_good_as_the_answer_whenever_it_comes() {
    let not_paired = CloseCode::NotPaired;
    let word = Does::Refuses(hello(&Hello::NotPaired), not_paired.number());
    let (word, code, instead) = tokio::join!(
        Pair::turned_away(word),
        Pair::turned_away(Does::Closes(not_paired.number())),
        Pair::asked(|seen, _asked| async move { closes(&seen.connection, not_paired) }),
    );
    assert_eq!([word, code, instead], [Unpaired::OffTheList; 3]);
}

/// Answers with a refusal, and stays until the phone is gone.
async fn refuses(seen: Seen, asked: Asked, status: u16, said: &str) {
    asked.answers(status, said).await;
    let _gone = seen.connection.closed().await;
}

#[tokio::test]
async fn whatever_else_a_host_says_leaves_it_open() {
    let try_again = Does::Refuses(hello(&Hello::TryAgain), CloseCode::TryAgain.number());
    let newer = Does::Says(hello(&Hello::Welcome(welcome(&[91]))));
    let answers = |status, said| Pair::asked(move |seen, asked| refuses(seen, asked, status, said));
    let ends =
        |code| Pair::asked(move |seen, _asked| async move { closes(&seen.connection, code) });
    let (try_again, newer, older, busy, going, other) = tokio::join!(
        Pair::turned_away(try_again),
        Pair::turned_away(newer),
        answers(404, NOTHING_HERE),
        answers(503, r#"{"error":"Not now."}"#),
        ends(CloseCode::Going),
        ends(CloseCode::TryAgain),
    );
    let all = [try_again, newer, older, busy, going, other];
    assert_eq!(all, [Unpaired::NotConfirmed; 6]);
}

/// As a host does with a phone it does not know, which anybody on the way could do too.
#[tokio::test]
async fn a_host_that_refuses_the_call_confirms_nothing() {
    let pair = Pair::new().await;
    let refuses = async { call(&pair.endpoint).await.refuse() };
    assert_eq!(pair.unpairs(refuses).await.0, Unpaired::NotConfirmed);
}

#[tokio::test]
async fn a_host_that_never_answers_is_given_up_in_time() {
    let limits = Limits::default();
    let all = limits.unpair + limits.farewell;
    assert_eq!(all, Duration::from_secs(10), "what the user waits at most");

    let soon = Limits {
        unpair: Duration::from_secs(2),
        ..limits
    };
    let pair = Pair::new().await;
    let pair = Pair {
        phone: phone().with_limits(&soon),
        ..pair
    };
    let since = Instant::now();
    let lets_in = async {
        let seen = takes(&pair.endpoint, welcomes()).await;
        let asked = asked(&seen.connection).await;
        (seen, asked)
    };
    let (unpaired, _held) = pair.unpairs(lets_in).await;
    assert_eq!(unpaired, Unpaired::NotConfirmed);
    let took = since.elapsed();
    assert!(took >= soon.unpair, "it waited: {took:?}");
    assert!(
        took < soon.unpair + soon.farewell + soon.farewell,
        "{took:?}"
    );
}

/// How `kept` stands once `is` holds.
async fn stands(kept: &Kept, is: impl Fn(&Standing) -> bool) -> Standing {
    let mut standing = kept.standing();
    while !is(&standing) {
        let after = timeout(PATIENCE, kept.standing_after(&standing)).await;
        standing = after.expect("it stands so in time");
    }
    standing
}

/// Two endpoints with one key would take the relay from each other, and a link kept up would call
/// again as soon as the host ended it.
#[tokio::test]
async fn it_ends_the_link_that_the_phone_kept_and_leaves_none_that_calls_again() {
    let pair = Pair::new().await;
    let kept = pair.phone.keep(&pair.host);
    let before = takes(&pair.endpoint, welcomes()).await;
    stands(&kept, |now| matches!(now, Standing::Up { .. })).await;
    let host = async {
        let seen = takes(&pair.endpoint, welcomes()).await;
        asked(&seen.connection).await.answers(200, "{}").await;
        closes(&seen.connection, CloseCode::NotPaired);
        closes(&before.connection, CloseCode::NotPaired);
    };
    assert_eq!(pair.unpairs(host).await.0, Unpaired::OffTheList);
    let is_over = |now: &Standing| matches!(now, Standing::Stopped | Standing::Over(_));
    assert_eq!(stands(&kept, is_over).await, Standing::Stopped);
    let again = timeout(Duration::from_secs(2), call(&pair.endpoint)).await;
    assert!(again.is_err(), "nobody calls again");
}

/// By itself it would not hear so: iroh tells nobody that the endpoint was dropped.
#[tokio::test]
async fn it_ends_a_link_that_the_app_still_holds() {
    let pair = Pair::new().await;
    let (link, _before) = reaches(&pair.phone, &pair.host, &pair.endpoint, welcomes()).await;
    let link = link.expect("a welcome");
    let host = async {
        let seen = takes(&pair.endpoint, welcomes()).await;
        asked(&seen.connection).await.answers(200, "{}").await;
        closes(&seen.connection, CloseCode::NotPaired);
    };
    assert_eq!(pair.unpairs(host).await.0, Unpaired::OffTheList);
    let ended = timeout(Duration::from_secs(1), link.ended()).await;
    assert_eq!(ended.expect("at once"), Ended::ByPhone);
}

/// A phone that was paired anew with a host has another key, and the app another [`Phone`] for it.
#[tokio::test]
async fn another_phone_with_another_key_to_the_same_host_is_not_disturbed() {
    let pair = Pair::new().await;
    let anew = phone();
    let (link, seen) = reaches(&anew, &pair.host, &pair.endpoint, welcomes()).await;
    let link = link.expect("a welcome");
    let bound = anew.caller.bound().await;

    let host = async {
        let old = takes(&pair.endpoint, welcomes()).await;
        assert_ne!(old.connection.remote_id(), seen.connection.remote_id());
        asked(&old.connection).await.answers(200, "{}").await;
        closes(&old.connection, CloseCode::NotPaired);
    };
    assert_eq!(pair.unpairs(host).await.0, Unpaired::OffTheList);

    assert_eq!(link.has_ended(), None);
    assert_eq!(anew.caller.bound().await, bound, "by the same endpoint");
    let listing = Request::listing();
    let answers = async { asked(&seen.connection).await.answers(200, "{}").await };
    let (answer, ()) = both(link.ask(&listing), answers).await;
    assert_eq!(answer.expect("an answer").status, 200);
}

/// What the app asks for since is not cut off as this ends.
#[tokio::test]
async fn whatever_the_app_asks_of_the_phone_meanwhile_goes_on() {
    let pair = Pair::new().await;
    let unpairs = pair.phone.unpair(&pair.host);
    let meanwhile = async {
        let seen = takes(&pair.endpoint, welcomes()).await;
        let given_up = asked(&seen.connection).await;
        tokio::join!(
            pair.phone.reach(&pair.host),
            answers_and_takes_the_next(&pair.endpoint, given_up),
        )
    };
    let (unpaired, (link, _seen)) = Box::pin(both(unpairs, meanwhile)).await;
    assert_eq!(unpaired, Unpaired::NotConfirmed);
    assert_eq!(link.expect("a welcome").has_ended(), None);
}

/// Until the first has its answer, the later call waits.
async fn answers_and_takes_the_next(endpoint: &Endpoint, first: Asked) -> Seen {
    first.answers(503, "{}").await;
    takes(endpoint, welcomes()).await
}
