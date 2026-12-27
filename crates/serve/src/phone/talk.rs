//! The one stream a host and a phone say their first messages on. The host opens it, since it
//! speaks first, and a caller may open none. Its own side of it stays open for a phone that is in,
//! to say more on (`telling.rs`).

use iroh::endpoint::{Connection, RecvStream, SendStream};
use swarmed_protocol::{Answer, Hello, frame};

/// The stream, both ways.
pub(super) struct Talk {
    to_app: SendStream,
    from_app: RecvStream,
}

impl Talk {
    /// Says `hello` to who is calling.
    pub(super) async fn begun(connection: &Connection, hello: &Hello) -> Option<Self> {
        let frame = hello.framed().ok()?;
        let (to_app, from_app) = connection.open_bi().await.ok()?;
        let mut talk = Self { to_app, from_app };
        talk.say(&frame).await?;
        Some(talk)
    }

    /// Says `hello` to who is calling, and nothing after it.
    pub(super) async fn of_one_word(connection: &Connection, hello: &Hello) -> Option<Self> {
        let mut talk = Self::begun(connection, hello).await?;
        talk.all_said();
        Some(talk)
    }

    /// The host's side of it, to say more on. The app has said all it says here.
    pub(super) fn into_more(self) -> SendStream {
        self.to_app
    }

    /// Says one message more.
    pub(super) async fn say(&mut self, frame: &[u8]) -> Option<()> {
        self.to_app.write_all(frame).await.ok()
    }

    /// Tells the app that the host says no more.
    fn all_said(&mut self) {
        // An error says that the stream has ended already.
        let _ended = self.to_app.finish();
    }

    /// Waits until all that was said has arrived at the app's side, or the connection has ended.
    pub(super) async fn arrived(&mut self) {
        self.all_said();
        let _arrived = self.to_app.stopped().await;
    }

    /// The body of the app's next message. A length over `limit` is refused before there is room
    /// made for it.
    pub(super) async fn hear(&mut self, limit: usize) -> Option<Vec<u8>> {
        let mut prefix = [0; frame::PREFIX];
        self.from_app.read_exact(&mut prefix).await.ok()?;
        let length = frame::body_length(prefix, limit).ok()?;
        let mut body = vec![0; length];
        self.from_app.read_exact(&mut body).await.ok()?;
        Some(body)
    }

    /// What the app answers to the hello.
    pub(super) async fn answer(&mut self) -> Option<Answer> {
        let body = self.hear(frame::FIRST_MESSAGE).await?;
        Answer::read(&body).ok()
    }
}
