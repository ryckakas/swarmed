//! The doors that are there with a page and without one, for one phone that is in: the way off the list
//! (`way_out.rs`), and the one for its notices (`push_door.rs`).

use swarmed_protocol::{Door, RequestHead, frame};
use tokio::sync::watch;

use crate::known::Known;
use crate::moods::Mood;
use crate::push_door::PushDoor;
use crate::talk::Talk;
use crate::way_out::WayOut;
use crate::{Key, Went};

#[derive(Clone)]
pub(crate) struct Doors {
    pub(crate) way_out: WayOut,
    pub(crate) pushes: PushDoor,
}

impl Doors {
    pub(crate) fn new(known: &watch::Sender<Known>, phone: Key, mood: Mood) -> Self {
        Self {
            way_out: WayOut::new(known, phone, mood),
            pushes: PushDoor::new(known, phone, mood),
        }
    }

    /// Answers a request to a host without a page: nothing else is there.
    pub(crate) async fn serves_alone(self, mut talk: Talk) -> Went<()> {
        let head = talk.hears(frame::REQUEST_HEAD).await?;
        let Ok(head) = RequestHead::read(&head) else {
            return talk.refuses().await;
        };
        match head.door {
            Door::Leave => match self.way_out.takes(&head) {
                Ok(()) => {
                    self.way_out.lets_out(talk);
                    Ok(())
                }
                Err(reply) => talk.gives(reply).await,
            },
            Door::Push => {
                let given = self.pushes.given(&head, &mut talk).await;
                talk.gives(given.unwrap_or_else(|refused| refused)).await
            }
            Door::File | Door::View | Door::Call | Door::Unknown => talk.refuses().await,
        }
    }
}
