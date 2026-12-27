//! A phone that calls the server's commands as a browser does in the tests: by a name that stands
//! for its token ([`Served::phone`]), so that the same calls are made over HTTP and over iroh.

use serde_json::Value;
use swarmed_core::PhoneConnection;
use swarmed_phone::{Events, Link, Phone, PhoneKey, Request};

use super::Served;
use super::client::Answer;
use super::phone_world::{Relay, host_of, phone, relay, until, ways};
use crate::phone::{Serving, Wanted};

/// What stands for the phone's token. No token is written so.
const PHONE: &str = "the phone, by its key";

/// A phone that is in, and all it came in by.
pub(super) struct Caller {
    link: Link,
    app: Phone,
    serving: Serving,
    _relay: Relay,
}

impl Served {
    /// Pairs a phone and lets it in over iroh, beside the server. Gives what stands for its token
    /// in every call.
    ///
    /// The way in is opened as `phone::follow` opens it, whatever the settings say: they are what
    /// the calls read.
    pub(super) fn phone(&self) -> String {
        let caller = self.runtime.block_on(self.phone_in());
        assert!(self.phone.set(caller).is_ok(), "one phone is in already");
        PHONE.to_owned()
    }

    async fn phone_in(&self) -> Caller {
        let key = PhoneKey::generate();
        self.core
            .phone_app_add("Phone", &key.public())
            .expect("pairs");
        let wanted = Wanted {
            key: self.core.phone_host_key().expect("reads").expect("a key"),
            relays: self.core.phone_relays(),
        };
        let relay = relay().await;
        let serving = Serving::start(wanted, &self.desk, &ways(&relay.map)).await;
        let serving = serving.expect("opens");
        until("the relay", || {
            matches!(serving.stands(), PhoneConnection::Relay { .. }).then_some(())
        })
        .await;
        let app = phone(&key);
        let link = app.reach(&host_of(&self.core, &[&relay.url])).await;
        Caller {
            link: link.expect("gets in"),
            app,
            serving,
            _relay: relay,
        }
    }

    /// Asks as the phone that is in, for what is no call.
    pub(super) fn phone_asks(&self, request: &Request) -> Answer {
        self.runtime.block_on(self.phone_there().asks(request))
    }

    /// Begins to listen as the phone that is in.
    pub(super) fn phone_listens(&self) -> Events {
        let events = self.runtime.block_on(self.phone_there().link.events());
        events.expect("listens")
    }

    fn phone_there(&self) -> &Caller {
        self.phone.get().expect("a phone is in")
    }
}

impl Caller {
    /// Whether `token` is what stands for this phone's.
    pub(super) fn is(&self, token: &str) -> bool {
        assert_eq!(self.link.has_ended(), None, "the phone is not in any more");
        token == PHONE
    }

    pub(super) async fn calls(&self, command: &str, arguments: &Value) -> Answer {
        let arguments = serde_json::to_vec(arguments).expect("JSON");
        self.asks(&Request::call(command, arguments)).await
    }

    async fn asks(&self, request: &Request) -> Answer {
        let answer = self.link.ask(request).await.expect("an answer");
        Answer {
            status: answer.status,
            headers: answer.headers.into_iter().collect(),
            body: answer.body,
        }
    }

    /// Ends all of it, in the runtime it began in.
    pub(super) async fn goes(mut self) {
        self.app.close().await;
        self.serving.stop().await;
    }
}
