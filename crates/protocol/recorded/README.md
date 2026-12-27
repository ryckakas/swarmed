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

## The phone app's bridge

`1/bridge/` holds what goes back and forth within the phone app: between the page, which is the
host's own UI in a WebView, and the app around it, through which alone that page reaches the host.
The name says who sends it. It goes by the same protocol numbers. Rust neither sends nor reads any
of it, so `recorded.rs` leaves the folder out, and the tests of the UI and of the app read it.

Each message is JSON text with a `type`. The examples are of one page. Its ask 1 reads a
conversation, 2 is a press, 3 listens to the events, and 4 asks what came of the press. Both
`app-piece-not-done.json` and `app-piece-answer-gone.json` follow the head in
`app-answer-refused.json`: one says that the host did not do the press, the other that it got it and
knows no more.

Both sides keep to these rules:

- **The page says only `hello` until the app has answered it.** The app's `hello` names the number
  it `picked`. Where none fits it names none, the page says nothing more, and the app shows a screen
  of its own.
- **Each `hello` is a new page,** whose asks count from 1 again. It is told nothing that the page
  before it asked for.
- **A body comes in pieces, up to the one that is `last`.** An ask says how many follow it, and 0 is
  no body. An answer has at least one, with an empty `text` if there is nothing to say.
- **A piece never ends inside a character.** The page's have at most 256 K UTF-16 units: a message
  with one stays under 1 MB, since a body is JSON and has no bare control characters. A piece of the
  events has whole lines.
- **At most 8 pieces of one answer are under way.** The page says `took` as its reader takes one,
  and at once for those that nobody reads any more, so that the app never holds the rest for good.
- **A press is never stopped.** That is an ask of `/api/call/…` with the header `swarmed-press`,
  which the page only stops waiting for. `/api/press` has the same header and is a question, so it
  may be stopped.
- **`failed` says that no answer comes,** or, after an `answer`, that the rest of it does not.
- **`standing` follows the app's `hello`,** and comes again with each change.
- **`ui` names a newer UI only once a new page would get that one,** or the page would load again
  and again.
- **What cannot be read breaks nothing.** An `ask`, an `answer` or a `piece` with an `id` and a
  broken rest counts as failed. Anything else that is unknown or broken is passed over, and so is
  what names an ask that is over. The names of headers count in upper and lower case alike.
