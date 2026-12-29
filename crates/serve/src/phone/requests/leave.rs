//! The way off the list of paired devices, for the phone that asks (#869).
//!
//! - **Nothing in the request can name a phone.** Which one goes is said by the key its connection
//!   has proven, and by nothing else. So whatever the request brings beyond the one thing it asks for
//!   is refused, rather than passed over: another path, a body, a press, or any header at all.
//! - **It is off before it hears so, and hears so before it is cut off.** Without its row the phone
//!   is one nobody knows, so it is marked as leaving before the row goes ([`Leaving`]). The mark
//!   ends its other connections once the row is gone, as a revoke does, and this one last.
//! - **The answer has a short time to be taken** (`Limits::farewell`), and then the connection ends as
//!   "not paired". That says the same as the answer, so a phone that missed the one has the other.
//! - **It goes on without the phone once it has begun,** and the mark with it, as every command does.
//! - **It waits for no place.** There is one at a time for each phone by the mark, and a phone whose
//!   commands hold every place it has can still leave.

use hyper::StatusCode;
use swarmed_protocol::{Method, RequestHead};
use tokio::time::timeout;

use super::answering::{Answering, Reply, nothing_here};
use super::reading::Reading;
use super::{Asking, Given, Stop, other_way, refused};
use crate::phone::phones::Leaving;
use crate::presses::Outcome;

/// Takes the phone that asks off the list.
pub(super) async fn given(
    asking: &Asking,
    head: &RequestHead,
    request: Reading,
) -> Result<Given, Stop> {
    drop(request);
    if head.method != Method::Post {
        return Err(other_way("POST"));
    }
    if head.path != "/" {
        return Err(nothing_here().into());
    }
    if head.length != 0 || head.press.is_some() || !head.headers.is_empty() {
        let said = "A phone can only take itself off the list, so this takes nothing with it: no \
                    body, no press and no header.";
        return Err(refused(StatusCode::BAD_REQUEST, said));
    }
    let leaving = off(asking).await?;
    Ok(Given::Last(
        Outcome::of(StatusCode::OK, &serde_json::json!({})).into(),
        leaving,
    ))
}

/// The phone that asks, now that it is off the list.
async fn off(asking: &Asking) -> Result<Leaving, Stop> {
    let core = asking.known().await?;
    let (host, phone) = (&asking.host, &asking.phone);
    let leaving = host.phones.leaves(phone).ok_or_else(|| {
        let said = "This phone is being taken off the list already.";
        refused(StatusCode::CONFLICT, said)
    })?;
    let (under, key) = (host.key.clone(), phone.key);
    // The mark goes along: given up here, this still goes on there.
    let unpaired = tokio::task::spawn_blocking(move || {
        let unpaired = core.phone_app_unpair(&under, &key);
        unpaired.map(|()| leaving.off())
    });
    unpaired.await.ok().and_then(Result::ok).ok_or_else(|| {
        // For what a check has passed over meanwhile.
        host.check_wanted.notify_one();
        let said = "Swarmed cannot take this phone off the list right now, so it is still paired. \
                    Try again in a moment.";
        refused(StatusCode::SERVICE_UNAVAILABLE, said)
    })
}

impl Asking {
    /// Gives a phone that has left the last answer it gets, and ends its connection once it has it.
    pub(super) async fn sees_off(&self, answering: Answering, reply: Reply, leaving: Leaving) {
        let taken = answering.unwanted();
        let told = async {
            answering.gives(reply, &self.host.requests).await;
            taken.await;
        };
        let _in_time = timeout(self.host.limits.farewell, told).await;
        drop(leaving);
    }
}
