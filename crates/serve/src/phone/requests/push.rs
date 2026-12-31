//! How a phone has this Mac tell it what waits while its app is closed or locked (#874): it asks
//! how that stands, says where it gets its pushes, ends that again, and asks for a sample.
//!
//! - **What a phone says is about itself.** Which one it is, is said by the key its connection has
//!   proven, and by nothing else: nothing here reads another name for one. It is looked up anew once
//!   all of a request has come, right before anything is done, as for any other.
//! - **It leads to no command,** and neither a page nor a browser gets here: the app asks by itself.
//! - **What is judged is judged in the core** (`phone_push.rs` there): whether notices are on, where a
//!   push may go, and how often there may be a sample.
//! - **A sample is answered once Google has,** or has not in its time. The app looks meanwhile whether
//!   this Mac is still there, and waits for as long as it is. The sample goes on without the phone, so
//!   that the core hears what came of it: until then it hands out no other.
//! - **`409` to where a phone gets its pushes says that notices stand otherwise** than it was told: they
//!   are off by now, or signed with another key. It asks again how they stand, and goes by that.
//! - **No answer repeats what the phone said of itself,** and where this Mac could not do what it was
//!   asked, it says no more than that: a key and an address are secrets.

use std::sync::Weak;

use hyper::StatusCode;
use serde::Serialize;
use serde_json::json;
use swarmed_core::{Core, Error, KEY_BYTES, PhoneHostKey, PhonePushTime};
use swarmed_protocol::{
    Method, PUSH_END_PATH, PUSH_TRY_PATH, PushRegistration, PushTried, RequestHead,
};

use super::answering::{Reply, nothing_here};
use super::reading::Reading;
use super::{Asking, Given, Stop, other_way, refused};
use crate::presses::Outcome;
use crate::server::too_large;

/// The longest registration that is read. The address in it has 2,048 bytes at most, and the rest is
/// far shorter.
const LONGEST: usize = 8 * 1024;

/// What a phone may ask for here.
enum Asked {
    Standing,
    Registers,
    Ends,
    Tries,
}

impl Asked {
    fn by(head: &RequestHead) -> Result<Self, Stop> {
        match (head.path.as_str(), head.method) {
            ("/", Method::Get) => Ok(Self::Standing),
            ("/", Method::Post) => Ok(Self::Registers),
            ("/", _) => Err(other_way("GET and POST")),
            (PUSH_END_PATH, Method::Post) => Ok(Self::Ends),
            (PUSH_TRY_PATH, Method::Post) => Ok(Self::Tries),
            (PUSH_END_PATH | PUSH_TRY_PATH, _) => Err(other_way("POST")),
            _ => Err(nothing_here().into()),
        }
    }
}

/// What comes of `head`, whose body `request` still has to bring if what is asked for has one.
pub(super) async fn given(
    asking: &Asking,
    head: &RequestHead,
    request: Reading,
) -> Result<Given, Stop> {
    let asked = Asked::by(head)?;
    let place = asking.place().await?;
    let reply = match asked {
        Asked::Registers => {
            let to = registration(asking, head, request).await?;
            let registers =
                move |core: &Core, under: &_, key: &_| core.phone_push_register(under, key, &to);
            does(asking, registers).await?;
            said(&json!({}))
        }
        Asked::Standing => {
            drop(request);
            said(&does(asking, Core::phone_push_standing).await?)
        }
        Asked::Ends => {
            drop(request);
            does(asking, Core::phone_push_end).await?;
            said(&json!({}))
        }
        Asked::Tries => {
            drop(request);
            said(&tried(asking).await?)
        }
    };
    Ok(Given::Whole(reply, Some(place)))
}

/// Where the phone gets its pushes, as `request` brings it.
async fn registration(
    asking: &Asking,
    head: &RequestHead,
    request: Reading,
) -> Result<PushRegistration, Stop> {
    let length = usize::try_from(head.length).ok();
    let length = length.filter(|length| *length <= LONGEST);
    let length = length.ok_or_else(|| too_large(LONGEST))?;
    let (body, _room) = request.body(length, asking.rooms()).await?;
    PushRegistration::read(&body).map_err(|_| {
        let said = "This Swarmed cannot read where the phone gets its notices.";
        refused(StatusCode::BAD_REQUEST, said)
    })
}

/// Sends the phone the sample it asks for, and gives what came of it.
async fn tried(asking: &Asking) -> Result<PushTried, Stop> {
    let sample =
        |core: &Core, under: &_, key: &_| core.phone_push_sample(under, key, PhonePushTime::now());
    let message = does(asking, sample).await?;
    let (service, core) = (asking.host.pushes.clone(), Weak::clone(&asking.host.core));
    let sent = tokio::spawn(async move { service.sends(core, message).await });
    sent.await.ok().flatten().ok_or_else(could_not)
}

/// What the core does for the phone that asks, once that is sure to be the one that got in.
async fn does<T: Send + 'static>(
    asking: &Asking,
    what: impl FnOnce(&Core, &PhoneHostKey, &[u8; KEY_BYTES]) -> Result<T, Error> + Send + 'static,
) -> Result<T, Stop> {
    let core = asking.known().await?;
    let (under, key) = (asking.host.key.clone(), asking.phone.key);
    let done = tokio::task::spawn_blocking(move || what(&core, &under, &key)).await;
    let done = done.map_err(|_| could_not())?;
    done.map_err(|error| why(&error))
}

fn said(answer: &impl Serialize) -> Reply {
    Outcome::of(StatusCode::OK, answer).into()
}

/// What a phone is told of `error`. Only those that are about what it asked for have words for it.
fn why(error: &Error) -> Stop {
    let status = match error {
        Error::PhonePushOff | Error::PhonePushAnotherKey | Error::PhonePushNotRegistered => {
            StatusCode::CONFLICT
        }
        Error::PhonePushNotTaken(_) => StatusCode::BAD_REQUEST,
        Error::PhonePushTooSoon => StatusCode::TOO_MANY_REQUESTS,
        _ => return could_not(),
    };
    refused(status, &error.to_string())
}

/// `500`: the fault is on this side.
fn could_not() -> Stop {
    let said = "Swarmed could not do this. Look at the Mac, or try again in a moment.";
    refused(StatusCode::INTERNAL_SERVER_ERROR, said)
}
