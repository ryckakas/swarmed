//! The phone's door to what this Mac does: the only one of the five that leads to a command.
//!
//! It takes what a paired browser may ask for too, by the same paths (`server.rs`), with two
//! differences. There is no `/api/pair`, since a phone is known by its key alone. And terminals,
//! Claude Code's screens and the tasks' browsers and emulators are never among it, whatever
//! `remote_shell` says (`caller.rs`).

use std::sync::Arc;

use serde_json::{Value, json};
use swarmed_core::Core;
use swarmed_protocol::{Method, PRESS_PATH, Press, RequestHead, VIEWS_ADDRESS};

use super::answering::{Reply, nothing_here};
use super::reading::{self, Reading};
use super::room::Place;
use super::{Asking, Given, Stop, other_way};
use crate::caller::Caller;
use crate::desk::{self, Desk};
use crate::presses::{self, Outcome};
use crate::table::{Answer, Command, Refusal};
use crate::{compress, events};

/// What comes of `head`, whose body `request` still has to bring.
///
/// Only a command takes a place (`room.rs`), and only a command has a body that is read: the stream
/// of any other is let go of before it is answered, which can take as long as a press runs.
pub(super) async fn given(
    asking: &Asking,
    head: RequestHead,
    request: Reading,
) -> Result<Given, Stop> {
    let command = head.path.strip_prefix("/api/call/");
    if let (Method::Post, Some(name)) = (head.method, command) {
        let command = desk::served(name, asking.caller())?;
        let (reply, place) = run(asking, command, (head.length, head.press), request).await?;
        return Ok(Given::Whole(reply, Some(place)));
    }
    drop(request);
    let whole = match (head.method, head.path.as_str()) {
        (Method::Unknown, _) => return Err(other_way("GET and POST")),
        (Method::Get, "/api") => listing(asking).await?,
        (Method::Get, "/api/events") => return followed(asking).await.map(Given::Events),
        (Method::Post, PRESS_PATH) => came_of(asking, head.press).await?,
        _ => return Err(nothing_here().into()),
    };
    Ok(Given::Whole(whole, None))
}

/// What is served to a phone, as `GET /api` says it: agents' documents are at an address of the
/// phone's own instead of at a port.
async fn listing(asking: &Asking) -> Result<Reply, Stop> {
    asking.known().await?;
    let mut listing = asking.desk().listing(asking.caller());
    listing["views"] = Value::Null;
    listing["views_address"] = json!(VIEWS_ADDRESS);
    Ok(Outcome::of(hyper::StatusCode::OK, &listing).into())
}

/// The events for as long as the phone is the one that got in.
async fn followed(asking: &Asking) -> Result<events::Following, Stop> {
    let core = asking.known().await?;
    let still_paired = asking.still_paired();
    let hooks = asking.desk().hook_lines();
    let caller = asking.caller();
    Ok(events::Following::new(
        &core,
        hooks,
        caller,
        still_paired,
        None,
    ))
}

/// What came of `press`, which this never starts.
async fn came_of(asking: &Asking, press: Option<Press>) -> Result<Reply, Stop> {
    let press = press.filter(Press::key_fits);
    let press = press.ok_or_else(presses::unreadable)?;
    asking.known().await?;
    let came = asking.desk().presses().came_of(asking.caller(), &press);
    let said = Outcome::of(hyper::StatusCode::OK, &came.await);
    Ok(Reply::from(said).packed(compress::gzipped).await)
}

/// Runs `command`, only once if the request names the press it is. Gives the place it took, too.
async fn run(
    asking: &Asking,
    command: &'static Command,
    (length, press): (u64, Option<Press>),
    request: Reading,
) -> Result<(Reply, Place), Stop> {
    if press.as_ref().is_some_and(|press| !press.key_fits()) {
        return Err(presses::unreadable().into());
    }
    let length = reading::taken(length)?;
    let place = asking.place().await?;
    let (body, room) = request.body(length, asking.rooms()).await?;
    let arguments = desk::arguments(&body)?;
    let caller = asking.caller();
    // The last thing before anything is done, so that nothing is for a phone that was revoked
    // while it still sent.
    let core = asking.known().await?;
    let desk = Arc::clone(asking.desk());
    let held = (Arc::clone(&place), Arc::clone(&room));
    let work = runs(desk, core, command, caller, arguments, held);
    let outcome = if let Some(press) = press {
        let presses = asking.desk().presses();
        let named = (command.name, &*body);
        presses.once(caller, &press, named, work).await
    } else {
        // In a task of its own, as a press is, so that what it holds is held until it is done.
        let ran = tokio::spawn(work).await;
        Outcome::from(ran.unwrap_or_else(|_| Err(Refusal::failed(command.name))))
    };
    drop(room);
    let reply = Reply::from(outcome).packed(compress::gzipped).await;
    Ok((reply, place))
}

/// The command itself, which has begun once this is polled, and goes on though its phone is gone.
/// Until it is done it keeps what is `held` for it.
async fn runs<H: Send>(
    desk: Arc<Desk>,
    core: Arc<Core>,
    command: &'static Command,
    caller: Caller,
    arguments: Value,
    held: H,
) -> Answer {
    let answer = desk.run(core, command, caller, arguments).await;
    drop(held);
    answer
}
