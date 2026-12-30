//! The way off this host's list of paired phones, for the phone that asks
//! (`crates/serve/src/phone/requests/leave.rs`). It is there with a page and without one.

use serde_json::json;
use swarmed_protocol::{Door, Method, RequestHead, frame};
use tokio::sync::watch;

use crate::known::Known;
use crate::moods::Mood;
use crate::reply::Reply;
use crate::talk::Talk;
use crate::{Key, Went, say};

/// What one phone that is in goes off the list by.
#[derive(Clone)]
pub(crate) struct WayOut {
    known: watch::Sender<Known>,
    phone: Key,
    /// Whether this is a host from before there was any.
    is_missing: bool,
}

impl WayOut {
    pub(crate) fn new(known: &watch::Sender<Known>, phone: Key, mood: Mood) -> Self {
        Self {
            known: known.clone(),
            phone,
            is_missing: mood == Mood::Keeps,
        }
    }

    /// Whether the phone may go with this request, or what it hears instead.
    pub(crate) fn takes(&self, head: &RequestHead) -> Result<(), Reply> {
        if self.is_missing || (head.method == Method::Post && head.path != "/") {
            return Err(Reply::nothing_here());
        }
        if head.method != Method::Post {
            return Err(Reply::refused(405, "Only POST is taken here.", None));
        }
        if head.length != 0 || head.press.is_some() || !head.headers.is_empty() {
            let said = "This takes nothing with it: no body, no press and no header.";
            return Err(Reply::refused(400, said, None));
        }
        Ok(())
    }

    /// Tells the phone that it is off the list, and takes it off, which ends its connections.
    ///
    /// By itself, since the phone goes as soon as it has the answer, and with it all else that it
    /// asked for.
    pub(crate) fn lets_out(self, talk: Talk) {
        tokio::spawn(self.sees_off(talk));
    }

    async fn sees_off(self, talk: Talk) {
        // A phone that did not take it hears the same as its connection ends.
        let _taken = talk.gives_last(Reply::json(200, &json!({}))).await;
        let mut name = None;
        self.known
            .send_modify(|known| name = known.leaves(&self.phone));
        if let Some(name) = name {
            say(&format!(
                "{name} has taken itself off the list, and is not paired any more."
            ));
        }
    }

    /// Answers a request to a host without a page: nothing else is there.
    pub(crate) async fn serves_alone(self, mut talk: Talk) -> Went<()> {
        let head = talk.hears(frame::REQUEST_HEAD).await?;
        let head = RequestHead::read(&head).ok();
        let Some(head) = head.filter(|head| head.door == Door::Leave) else {
            return talk.refuses().await;
        };
        match self.takes(&head) {
            Ok(()) => {
                self.lets_out(talk);
                Ok(())
            }
            Err(reply) => talk.gives(reply).await,
        }
    }
}
