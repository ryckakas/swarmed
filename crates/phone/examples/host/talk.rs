//! A stream between this and a phone: of the first messages, or one that a request came on.

use std::collections::BTreeMap;
use std::time::Duration;

use iroh::endpoint::{Connection, RecvStream, SendStream};
use swarmed_protocol::{
    Answer, AnswerHead, CloseCode, Hello,
    frame::{self, TooLong},
};
use tokio::time::timeout;

use crate::Went;
use crate::reply::Reply;

/// How long a phone has to take its last word, before the connection is closed behind it.
const FAREWELL: Duration = Duration::from_secs(2);

/// What a phone hears to whatever it asks of a host without a page, by HTTP's number.
const NOT_THERE: u16 = 404;

pub(crate) struct Talk {
    to_phone: SendStream,
    from_phone: RecvStream,
}

impl Talk {
    /// The next request of a phone that is in, or an error once it is gone.
    pub(crate) async fn asked(connection: &Connection) -> Went<Self> {
        let asked = connection.accept_bi().await;
        let (to_phone, from_phone) = asked.map_err(|_| CloseCode::Done)?;
        Ok(Self {
            to_phone,
            from_phone,
        })
    }

    /// Says `hello` to who is calling, and hears whether the two speak the same protocol.
    pub(crate) async fn fitting(connection: &Connection, hello: &Hello) -> Went<Self> {
        let mut talk = Self::begun(connection, hello).await?;
        let body = talk.hears(frame::FIRST_MESSAGE).await?;
        let answer = Answer::read(&body).map_err(|_| CloseCode::NotUnderstood)?;
        let agreed = answer.agreed().map(|_number| talk);
        agreed.ok_or(CloseCode::VersionsDoNotFit)
    }

    pub(crate) async fn begun(connection: &Connection, hello: &Hello) -> Went<Self> {
        let opened = connection.open_bi().await;
        let (to_phone, from_phone) = opened.map_err(|_| CloseCode::NotUnderstood)?;
        let mut talk = Self {
            to_phone,
            from_phone,
        };
        talk.says(hello.framed()).await?;
        Ok(talk)
    }

    pub(crate) async fn says(&mut self, message: Result<Vec<u8>, TooLong>) -> Went<()> {
        let message = message.map_err(|_| CloseCode::TryAgain)?;
        self.writes(&message).await
    }

    pub(crate) async fn writes(&mut self, bytes: &[u8]) -> Went<()> {
        let said = self.to_phone.write_all(bytes).await;
        said.map_err(|_| CloseCode::NotUnderstood)
    }

    /// The body of the phone's next message, of no more bytes than `most`.
    pub(crate) async fn hears(&mut self, most: usize) -> Went<Vec<u8>> {
        let mut prefix = [0; frame::PREFIX];
        let read = self.from_phone.read_exact(&mut prefix).await;
        read.map_err(|_| CloseCode::NotUnderstood)?;
        let length = frame::body_length(prefix, most).map_err(|_| CloseCode::NotUnderstood)?;
        self.reads(length).await
    }

    /// The next `length` bytes.
    pub(crate) async fn reads(&mut self, length: usize) -> Went<Vec<u8>> {
        let mut body = vec![0; length];
        let read = self.from_phone.read_exact(&mut body).await;
        read.map_err(|_| CloseCode::NotUnderstood)?;
        Ok(body)
    }

    /// The body of a request, `length` bytes as its head says, of which `most` are taken.
    pub(crate) async fn body(&mut self, length: u64, most: usize) -> Result<Vec<u8>, Reply> {
        let length = usize::try_from(length).ok();
        let length = length.filter(|length| *length <= most).ok_or_else(|| {
            let kilobytes = most / 1024;
            let size = match kilobytes / 1024 {
                0 => format!("{kilobytes} KB"),
                megabytes => format!("{megabytes} MB"),
            };
            let said = format!("That is more than this server takes at once: {size}.");
            Reply::refused(413, &said, None)
        })?;
        self.reads(length).await.map_err(|_| {
            let said = "Not all of this arrived, so nothing was done.";
            Reply::refused(400, said, None)
        })
    }

    /// Says no more, and gives the phone time to take the last word and go.
    pub(crate) async fn ends(mut self, connection: &Connection) {
        // An error says that the stream has ended already.
        let _ended = self.to_phone.finish();
        let _gone = timeout(FAREWELL, connection.closed()).await;
    }

    /// Answers a request.
    pub(crate) async fn gives(mut self, reply: Reply) -> Went<()> {
        let (head, body) = reply.framed();
        self.says(head).await?;
        self.writes(&body).await
    }

    /// Answers a request with the last thing that the phone hears, and gives it time to take that.
    pub(crate) async fn gives_last(mut self, reply: Reply) -> Went<()> {
        let (head, body) = reply.framed();
        self.says(head).await?;
        self.writes(&body).await?;
        // An error says that the stream has ended already.
        let _ended = self.to_phone.finish();
        let _taken = timeout(FAREWELL, self.to_phone.stopped()).await;
        Ok(())
    }

    /// Ends an answer that is not whole, as the phone then sees. Merely dropped, it would look as if
    /// it were.
    pub(crate) fn breaks_off(mut self) {
        // An error says that it has ended already.
        let _ended = self.to_phone.reset(CloseCode::Done.number().into());
    }

    /// Tells the phone that what it asked for is not there.
    pub(crate) async fn refuses(mut self) -> Went<()> {
        let answer = AnswerHead {
            status: NOT_THERE,
            headers: BTreeMap::new(),
            coding: None,
            length: Some(0),
        };
        self.says(answer.framed()).await
    }
}
