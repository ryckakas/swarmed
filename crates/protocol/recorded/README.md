# Recorded examples

What a Swarmed host and its phone app say to each other, one plain JSON file per message, in a
folder for each protocol number still spoken. The name says who sends it. On the wire each stands
behind its length, in four bytes. Only `host-code.json` never crosses: it holds the text of a host's
QR code, by which a phone pairs. Every key and code here is made up.

**A recorded example is never edited.** It is what a phone or a host out there already says, and
today's code has to go on reading it. A new message, or a new field worth an example, gets a file of
its own. A folder goes when its number is no longer spoken.

`crates/protocol/tests/recorded.rs` reads every file as it is, and again with unknown fields and
kinds added. The tests of the UI and of the app read the same files.
