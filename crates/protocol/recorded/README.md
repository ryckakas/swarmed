# Recorded examples

What a Swarmed host and its phone app say to each other, one plain JSON file per message, in a
folder for each protocol number still spoken. The name says who sends it. Every key, code and name
here is made up. Only `host-code.json` never crosses: it holds the text of a host's QR code, by
which a phone pairs.

On the wire each message stands behind its length, in four bytes. A request and its answer are more
than one message, and are recorded in parts:

- **`phone-request-…` and `host-answer-…` are heads.** Each crosses as a message, and its body comes
  right behind it, with no length of its own: the head names it.
- **`host-press-…`, `host-not-started-…` and `host-refused` are bodies** of answers: what came of a
  press, why a call that names a press started nothing (status 409), and any other refusal.
- **`host-event-…` are lines** of the answer to a phone that listens. Each crosses on one line, with
  a line feed behind it.

Two more need a word:

- **`host-relays.json`** says where the phone finds the host from now on. It comes behind the
  welcome, on the same stream, and may come again at any time.
- **`host-going.json` is no message.** A host that quits says so by the number that goes with the
  connection's end (`CloseCode::Going`), since a message right before the end could be lost with it.
  The file holds that number.

**A recorded example is never edited.** It is what a phone or a host out there already says, and
today's code has to go on reading it. A new message, or a new field worth an example, gets a file of
its own. A folder goes when its number is no longer spoken.

`phone-request-with-a-cookie.json` is one that the phone app never sends. A host has to read it all
the same, so that it can refuse it.

`crates/protocol/tests/recorded.rs` reads every file as it is, and again with unknown fields and
kinds added. The tests of the UI and of the app read the same files.
