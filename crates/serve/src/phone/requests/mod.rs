//! What a phone asks of this Mac once it is in, and what it is given (#859): the only way from a
//! phone to anything Swarmed does.
//!
//! - **A stream for each request,** which the phone opens (`swarmed-protocol`'s `asking.rs`). It may
//!   open streams only from here on, and its window is raised only here: until it is in it has none
//!   and little (`endpoint.rs`).
//! - **Five doors, each with code of its own.** The one for files (`file.rs`) is given the UI's
//!   files and nothing else. The one for agents' documents (`view.rs`) is given what reads the
//!   documents of this very phone, from a core it does not hand on (`views::Own`). Neither has a
//!   desk or a command in reach, so that no path at them, and no mistake in reading one, can have
//!   anything done. Only the third (`call.rs`) leads to commands. The fourth (`leave.rs`) takes the
//!   phone that asks off the list of paired devices, and can do nothing else. At the fifth (`push.rs`)
//!   a phone says how it gets its notices while the app is closed or locked.
//! - **Who asks is looked up for each request** ([`Asking::known`]), once all of it has come and
//!   right before anything is done or given. Getting in is not enough: a phone that was revoked
//!   while it still sent gets nothing done, also by another Swarmed on the data, which this one
//!   hears of only at its next check.
//! - **The page's own headers count for nothing.** By iroh a phone is known by its key alone, so a
//!   request that brings an origin, a cookie or a token was put together wrongly, or by somebody
//!   else. It is refused at every door, before its path is looked at.
//! - **A request is refused alone,** in words and on its own stream, and the connection stays: one
//!   that cannot be read, one for a door, a path or a method there is none of, and one that cannot
//!   be told whose it is.
//! - **Only so much at once, and only for so long** (`limits.rs`, `room.rs`). The head is read
//!   first, and what costs something then takes a place.
//! - **All of it ends with the connection,** except a command that has begun: that goes on, as over
//!   HTTP, and keeps its place until it is done.
//! - **Nothing is logged,** of a request or of its answer.

mod answering;
mod call;
mod file;
mod leave;
mod limits;
mod listening;
mod push;
mod reading;
mod room;
mod view;

use std::sync::Arc;

use hyper::StatusCode;
use iroh::endpoint::{RecvStream, SendStream, VarInt};
use swarmed_core::Core;
use swarmed_protocol::{CloseCode, Door, Method, RequestHead};
use tokio::task::JoinSet;
use tokio::time::timeout;

use self::answering::{Answering, Reply, nothing_here};
pub(crate) use self::limits::RequestLimits;
use self::listening::Listening;
use self::reading::Reading;
pub(super) use self::room::Room;
use self::room::{Place, Rooms};
use super::meeting::device;
use super::phones::{Leaving, Phone, close};
use super::serving::Host;
use super::way;
use crate::caller::Caller;
use crate::desk::Desk;
use crate::events::Following;
use crate::table::Refusal;

/// The headers of a page's request that would say who asks, were they to count.
const NEVER_COUNT: [&str; 3] = ["origin", "cookie", "authorization"];

/// What all requests of one connection are met with.
struct Asking {
    host: Arc<Host>,
    phone: Phone,
    rooms: Rooms,
    listening: Listening,
}

/// What a request comes to.
enum Given {
    /// An answer with an end, and the place it keeps until that is taken, if it needed one.
    Whole(Reply, Option<Place>),
    /// Lines for as long as there are any.
    Events(Following),
    /// The last answer the phone gets: it has taken itself off the list.
    Last(Reply, Leaving),
}

/// Why a request gets no further.
enum Stop {
    Refused(Refusal),
    /// Nobody is there who could be told.
    Gone,
}

impl From<Refusal> for Stop {
    fn from(refused: Refusal) -> Self {
        Self::Refused(refused)
    }
}

fn refused(status: StatusCode, said: &str) -> Stop {
    Stop::Refused(Refusal {
        status,
        message: said.to_owned(),
    })
}

/// `405`: only `taken` is.
fn other_way(taken: &str) -> Stop {
    let said = format!("Only {taken} is taken here.");
    refused(StatusCode::METHOD_NOT_ALLOWED, &said)
}

impl Host {
    /// Answers what `phone`, which is in, asks for, until its connection has ended. Says whether it
    /// listened to the events, as an app does whose user looks at it.
    pub(super) async fn serves(self: &Arc<Self>, phone: Phone) -> bool {
        let connection = phone.connection.clone();
        let limits = &self.requests;
        connection.set_receive_window(VarInt::from_u32(limits.window));
        connection.set_max_concurrent_bi_streams(VarInt::from_u32(limits.streams()));
        let asking = Arc::new(Asking {
            host: Arc::clone(self),
            rooms: self.room.of(phone.device),
            listening: Listening::default(),
            phone,
        });
        // Dropped with this, which ends them all.
        let mut at_work = JoinSet::new();
        at_work.spawn(way::follow(Arc::clone(self), asking.phone.clone()));
        loop {
            tokio::select! {
                // In this order: iroh still gives out the streams of a connection that has ended,
                // and one after another must not keep those that are done from being let go of.
                biased;
                _ = connection.closed() => break,
                Some(_) = at_work.join_next() => {}
                stream = connection.accept_bi() => match stream {
                    Ok((to_app, from_app)) => {
                        at_work.spawn(Arc::clone(&asking).asked(to_app, from_app));
                    }
                    Err(_) => break,
                },
            }
        }
        asking.listening.was_there()
    }
}

impl Asking {
    /// Answers one request, for as long as the phone wants the answer.
    async fn asked(self: Arc<Self>, to_app: SendStream, from_app: RecvStream) {
        let answering = Answering::new(to_app);
        let unwanted = answering.unwanted();
        tokio::select! {
            biased;
            () = self.answers(answering, from_app) => {}
            () = unwanted => {}
        }
    }

    async fn answers(&self, answering: Answering, from_app: RecvStream) {
        let limits = &self.host.requests;
        let request = Reading::new(from_app, *limits);
        match self.given(request).await {
            Ok(Given::Whole(reply, place)) => {
                answering.gives(reply, limits).await;
                drop(place);
            }
            Ok(Given::Events(following)) => {
                self.listening.listens(answering, following, limits).await;
            }
            Ok(Given::Last(reply, leaving)) => self.sees_off(answering, reply, leaving).await,
            Err(Stop::Refused(why)) => answering.gives(why.into(), limits).await,
            Err(Stop::Gone) => {}
        }
    }

    /// Reads `request`, and gives what it asks for.
    async fn given(&self, mut request: Reading) -> Result<Given, Stop> {
        let head = request.head().await?;
        let for_a_view = head.door == Door::View;
        match self.at_its_door(head, request).await {
            Err(Stop::Refused(why)) if for_a_view => Ok(Given::Whole(view::refused(why), None)),
            given => given,
        }
    }

    /// Gives what a request with this `head` asks for, by the door it came to.
    async fn at_its_door(&self, head: RequestHead, request: Reading) -> Result<Given, Stop> {
        if head.headers.keys().any(|name| never_counts(name)) {
            let said = "A phone is known by its key alone: a request with an origin, a cookie or \
                        a token is refused.";
            return Err(refused(StatusCode::FORBIDDEN, said));
        }
        match head.door {
            Door::File => {
                let (_, place) = self.reads(&head, request).await?;
                let file = file::given(self.desk().files(), &head.path).await;
                Ok(Given::Whole(file, Some(place)))
            }
            Door::View => {
                let (core, place) = self.reads(&head, request).await?;
                let documents = self.desk().documents().of(self.phone.device, core);
                let document = view::given(documents, &head.path).await?;
                Ok(Given::Whole(document, Some(place)))
            }
            Door::Call => call::given(self, head, request).await,
            Door::Leave => leave::given(self, &head, request).await,
            Door::Push => push::given(self, &head, request).await,
            Door::Unknown => Err(nothing_here().into()),
        }
    }

    /// Sees that a request is one that only reads, and whose it is, and gives it a place. It has no
    /// body, or one that nobody reads.
    async fn reads(
        &self,
        head: &RequestHead,
        request: Reading,
    ) -> Result<(Arc<Core>, Place), Stop> {
        drop(request);
        if head.method != Method::Get {
            return Err(other_way("GET"));
        }
        let place = self.place().await?;
        Ok((self.known().await?, place))
    }

    /// A place for what costs something, or why there is none: as long as a body waits for room.
    async fn place(&self) -> Result<Place, Stop> {
        let place = timeout(self.host.requests.room, self.rooms.place()).await;
        place.ok().flatten().ok_or_else(|| {
            let said = "The Mac is still working on other things that this phone or another one \
                        asked for, so nothing was done. Try again in a moment.";
            refused(StatusCode::SERVICE_UNAVAILABLE, said)
        })
    }

    /// The core, once it is sure that the phone is still the one that got in. One that is not has
    /// its connection closed, as at a check (`serving.rs`).
    async fn known(&self) -> Result<Arc<Core>, Stop> {
        let busy = |said| refused(StatusCode::SERVICE_UNAVAILABLE, said);
        let core = self.host.core.upgrade();
        let core = core.ok_or_else(|| busy("Swarmed is quitting."))?;
        let (asked, under, key) = (Arc::clone(&core), self.host.key.clone(), self.phone.key);
        let looked = tokio::task::spawn_blocking(move || device(&asked, &under, &key));
        let ends_with = match looked.await {
            Ok(Ok(device)) if device == self.phone.device => return Ok(core),
            // Paired anew since, as another device.
            Ok(Ok(_)) => CloseCode::TryAgain,
            Ok(Err(CloseCode::NotPaired)) => CloseCode::NotPaired,
            Ok(Err(_)) | Err(_) => {
                let said = "Swarmed cannot tell right now whether this phone is paired, so nothing \
                            was done. Try again in a moment.";
                return Err(busy(said));
            }
        };
        close(&self.phone.connection, ends_with);
        Err(Stop::Gone)
    }

    /// What says whether the phone is still the one that got in. Reads the store.
    fn still_paired(&self) -> impl Fn(&Core) -> bool + Send + Sync + use<> {
        let (under, key) = (self.host.key.clone(), self.phone.key);
        let id = self.phone.device;
        move |core| device(core, &under, &key).is_ok_and(|now| now == id)
    }

    const fn caller(&self) -> Caller {
        Caller::Phone {
            device: self.phone.device,
        }
    }

    fn desk(&self) -> &Arc<Desk> {
        &self.host.desk
    }

    const fn rooms(&self) -> &Rooms {
        &self.rooms
    }
}

/// Whether the header `name` is one of those that never count, however it is written.
fn never_counts(name: &str) -> bool {
    let name = name.trim();
    NEVER_COUNT
        .iter()
        .any(|never| name.eq_ignore_ascii_case(never))
}
