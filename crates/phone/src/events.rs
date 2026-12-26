//! What a host tells a phone while it listens.

use std::collections::VecDeque;
use std::fmt;

use crate::asking::{AskError, Broken, Exchange, OK, refused, within};
use crate::link::Link;
use crate::request::Request;

/// The most bytes taken from the stream at once.
const PIECE: usize = 64 * 1024;

/// What the page hears in place of a line it cannot be given. It is the host's own word for events
/// that were left out, after which the page reads everything again.
const LAGGED: &str = r#"{"lagged":true}"#;

/// The events of a host, line by line, from [`Link::events`]. Dropping it tells the host to stop.
pub struct Events {
    exchange: Exchange,
    lines: Lines,
    over: bool,
}

impl Link {
    /// Listens to what happens on the host, until the link ends.
    ///
    /// A host has one stream of events for each connection: a second one ends the first.
    pub async fn events(&self) -> Result<Events, AskError> {
        let mut sent = false;
        let begun = self.begun(&Request::events(), &mut sent).await;
        let (mut exchange, head) = begun.map_err(|broken| self.meaning(broken, sent))?;
        if head.status != OK {
            let body = exchange.body(&head, self.limits.body).await;
            let body = body.map_err(|broken| self.meaning(broken, sent))?;
            return Err(refused(head.status, &body));
        }
        // Something with an end, or packed, is no stream of events.
        if head.length.is_some() || head.coding.is_some() {
            return Err(self.meaning(Broken::NotUnderstood, sent));
        }
        Ok(Events {
            exchange,
            lines: Lines::new(self.limits.line),
            over: false,
        })
    }
}

impl Events {
    /// The next line, as the host wrote it: an object in JSON, without its line feed. None once the
    /// events are over, because the link ended, the host ended them, or not even its pings came any
    /// more. The app then listens anew, and has the page read everything again.
    ///
    /// It may be dropped and asked again: no line is lost.
    pub async fn next(&mut self) -> Option<String> {
        while self.lines.whole.is_empty() && !self.over {
            self.hears().await;
        }
        self.lines.whole.pop_front()
    }

    /// Hears the next piece, or that there is none.
    async fn hears(&mut self) {
        let read = self.exchange.from_host.read_chunk(PIECE);
        match within(self.exchange.silence, read).await {
            Ok(Ok(Some(piece))) => self.lines.takes(&piece),
            // What came of a line that was not ended was cut off.
            _ => self.over = true,
        }
    }
}

impl fmt::Debug for Events {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Events").finish_non_exhaustive()
    }
}

/// Lines as they are put together from pieces that end anywhere.
struct Lines {
    whole: VecDeque<String>,
    /// The line that has not ended yet.
    begun: Vec<u8>,
    /// Whether the rest of the line under way is left out, since it is too long.
    leaves_out: bool,
    longest: usize,
}

impl Lines {
    const fn new(longest: usize) -> Self {
        Self {
            whole: VecDeque::new(),
            begun: Vec::new(),
            leaves_out: false,
            longest,
        }
    }

    fn takes(&mut self, piece: &[u8]) {
        let mut parts = piece.split(|byte| *byte == b'\n');
        self.goes_on(parts.next().unwrap_or_default());
        // Each of the others comes after a line feed.
        for part in parts {
            self.ends();
            self.goes_on(part);
        }
    }

    fn goes_on(&mut self, part: &[u8]) {
        if self.leaves_out {
            return;
        }
        if part.len() > self.longest - self.begun.len() {
            // At once, and not when the line ends: that may take long, and the page can use the
            // time to read everything again.
            self.leaves_out = true;
            self.begun = Vec::new();
            self.whole.push_back(LAGGED.into());
            return;
        }
        self.begun.extend_from_slice(part);
    }

    fn ends(&mut self) {
        if std::mem::take(&mut self.leaves_out) {
            return;
        }
        // JSON is text, so what is none held something that is lost now.
        let line = String::from_utf8(std::mem::take(&mut self.begun));
        let line = line.unwrap_or_else(|_| LAGGED.into());
        if !line.trim().is_empty() {
            self.whole.push_back(line);
        }
    }
}

#[cfg(test)]
mod tests {
    use swarmed_protocol::EventLine;

    use super::{LAGGED, Lines};

    /// The lines of `text` when it comes `at_once` by `at_once`, none longer than `longest`.
    fn lines(text: &[u8], at_once: usize, longest: usize) -> Vec<String> {
        let mut lines = Lines::new(longest);
        for piece in text.chunks(at_once) {
            lines.takes(piece);
        }
        lines.whole.into()
    }

    #[test]
    fn lines_are_whole_however_they_come_in_pieces() {
        let text = "{\"ping\":1}\n\n{\"hook\":\"é\"}\r\n{\"ping\":2}\n{\"pi".as_bytes();
        for at_once in 1..=text.len() {
            assert_eq!(
                lines(text, at_once, 64),
                [r#"{"ping":1}"#, "{\"hook\":\"é\"}\r", r#"{"ping":2}"#],
                "{at_once}"
            );
        }
    }

    #[test]
    fn a_line_that_is_too_long_is_left_out_and_the_page_told_to_read_again() {
        let text = b"12345678\n123456789\n123456789123456789\nnext\n";
        for at_once in 1..=text.len() {
            assert_eq!(
                lines(text, at_once, 8),
                ["12345678", LAGGED, LAGGED, "next"],
                "{at_once}"
            );
        }
        assert_eq!(
            lines(b"123456789", 3, 8),
            [LAGGED],
            "while it still goes on"
        );
    }

    #[test]
    fn a_line_that_is_no_text_is_told_as_one_left_out() {
        assert_eq!(lines(b"\xff\xfe\nnext\n", 2, 8), [LAGGED, "next"]);
    }

    #[test]
    fn what_stands_for_a_line_left_out_is_the_hosts_own_word() {
        let read = EventLine::read(LAGGED.as_bytes());
        assert_eq!(read, Some(EventLine::Lagged(true)));
    }
}
