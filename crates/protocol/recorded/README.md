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

Three more need a word:

- **`host-relays.json`** says where the phone finds the host from now on. It comes behind the
  welcome, on the same stream, and may come again at any time.
- **`host-going.json` is no message.** A host that quits says so by the number that goes with the
  connection's end (`CloseCode::Going`), since a message right before the end could be lost with it.
  The file holds that number.
- **`host-answer-view-with-a-list.json`** is an agent's view from a host that also names, in
  `Connection-Allowlist`, what the document may connect to: nothing here, and for an MCP app what its
  server declared. `host-answer-view.json` is the same from an older host, which does not say it. The
  app then lets the document connect to nothing.

**A recorded example is never edited.** It is what a phone or a host out there already says, and
today's code has to go on reading it. A new message, or a new field worth an example, gets a file of
its own. A folder goes when its number is no longer spoken.

`phone-request-leave.json` takes the phone that sends it off the host's list of paired devices. It
names no phone, and none can be named: the host goes by the key that the connection proved, and
refuses the request with any other path or method, with a body, a press or a header. It answers 200
with `{}`, and then ends every connection of that phone as "not paired" (`CloseCode::NotPaired`), so
that a phone whose answer was lost learns it from that. A host from before this request knows no such
door and answers 404, which says nothing of whether the phone is still paired.

`phone-request-with-a-cookie.json` is one that the phone app never sends. A host has to read it all
the same, so that it can refuse it.

`crates/protocol/tests/recorded.rs` reads every file as it is, and again with unknown fields and
kinds added. The tests of the UI and of the app read the same files.

## Pushes

`1/push/` holds what a host and a phone say so that the phone shows what waits on the host while it
is not connected. Rust writes and reads all of it, and `recorded.rs` reads this folder too.

**`host-push-…` are the pushes themselves.** They cross no connection between the two: each goes
encrypted through Google's push service, which cannot read it. What is encrypted is always 2,048
bytes long: the JSON, and spaces behind it until it is that long. The files leave the spaces out.

- **`waits` is all that waits on the host,** in place of all that it said before. So a notice whose
  session is not in the newest one goes, and `host-push-nothing-waits.json` takes every notice away.
- **The newest is the one with the highest `number`.** One with a lower number, or with the same,
  came late, and the app passes it over. The numbers go up without being counted: that some are
  missing says nothing.
- **`more` is how many wait that did not fit,** the last of the list. It is left out if there are
  none. How many fit depends on how long the names are.
- **An entry has names, a `kind` and a time.** Nothing from the conversation is in a push but, as
  the title, perhaps the beginning of the user's first message: a session without another title is
  called by that. No answer is in it, nor a tool's name or what it was given, and no later field may
  bring that. The kinds are `needs_you`, `failed` and `finished`. A chat has no `repository`, and
  its `task` is the chat's own name.
- **`since` is when the session came to wait in this way,** in seconds since 1970. That the user
  looks at it on the host does not move it. So the same session with the same `kind` and `since` is
  the same notice, and any other is a new one.
- **The names are somebody else's words:** an agent may have chosen one. Each is one line of 60
  characters at most, may be empty, and is shown as text and nothing else.
- **`quiet` says that the user has seen this one already,** in the app or at the host, so the phone
  shows it without a sound. It is left out otherwise. The host does not mark what it only sent
  before: the app knows which notices it showed.
- **`protocol` is the number the push is written for,** the one that the phone picked when it was
  last connected.

What a push says is read in one of five ways:

- **The list,** without the entries that cannot be read or have a kind that this app does not know.
- **`host-push-sample.json`,** the sample that the user asked for on the phone. It has no number.
- **`host-push-not-paired.json`,** the last one: the user revoked this phone on the host. It has no
  number either, and nothing comes from that host after it. It is about the registration that it was
  sent to and no other, since the phone may be paired anew by the time that it comes. It counts only
  for a protocol number that this app speaks. For any other it does nothing, as a kind that the app
  does not know, and never counts as unreadable.
- **A push of a kind that this app does not know does nothing.** Hence a rule for whoever adds one:
  **every later kind of push has to be one that an app which does not know it can pass over without
  harm.** What such an app has to be told is no new kind of push but a break.
- **Unreadable** is a push that says that something waits, or may say so, and not what. It has no
  entry that can be read though there are some or `more` counts some, it is for a protocol number
  that this app does not speak, or it is no push at all. The app then says that something waits on
  that host.

**The rest is said over the phone's own connection,** at the door `push`. It is for the phone whose
key the connection proved, and names no other.

- **`phone-request-standing.json` asks how notices stand,** and `host-standing-…` are what a host
  answers. Its `key` is what the phone's push service is given, so that it takes pushes from this
  host alone. While notices are off on the host there is none.
- **`phone-registration.json` is a body** of `phone-request-register.json`, and so is the one with a
  kind off. Each takes the place of the one before, so the phone may send it at any time. `signer` is
  the host's `key` that the phone got the address for. `off` has the kinds that the user turned off
  on the phone, and one that the host does not know is no error. `key` and `secret` are the two that
  a phone makes for RFC 8291, a point on P-256 written whole (65 bytes) and 16 random bytes, as text
  in base64url without padding.
- **`phone-request-end.json`** has the host forget that. It is no error if there was nothing.
- **`phone-request-try.json` asks for a sample,** and `host-tried-…` say what came of it: the push
  service took it (`sent`), it does not know the phone's address any more (`gone`), or it was not
  reached or did not take it now (`not_reached`). An outcome that the app does not know says that
  nobody knows.

A registration and its end are answered with 200 and `{}`. **404 says that the host does not know
what was asked for,** as a host from before this door answers, and nothing else is refused with it:
400 is for an address or a key that the host never takes, 409 for a registration that does not go
with how notices stand by now, or a sample without a registration, 429 for a sample too soon after the
last, and 405 for another method. 500 is a fault on the host, which its user has to look at.

**What the app has to do,** since the host can neither reach a phone whose address is dead nor ask it
for another:

- **It asks how notices stand on each connection,** and goes by the answer if its user wants notices
  from this host. While `on` is false there is nothing to do. Only on a connection that it makes to
  register another address, while it is closed or locked, does it not ask.
- **An address is good for one `key` only,** the one it was made for: the push service takes nothing
  there that another key has signed. So the app keeps the two together. If the host says another
  `key`, the app gets a new address for that one, and registers with it.
- **`registered: false` asks for a registration.** If the host never took one with this address, or
  the app has ended it since, the app sends the address that it has.
- **An address that the host took once and has no more is dead.** Two answers say so: `on: true` with
  `registered: false` after the app had registered and not ended it, and `gone` for a sample. The app
  then gives the address up at the push service, gets a new one there, and registers with that. It
  does not send the old one again: the host would take it, since it cannot tell, and Google may even
  give the same one out again. The user would read that notices are on, and get none.
- **409 to a registration says that how notices stand has changed** since the app asked: they are off,
  or the host has another `key`. The app asks again how they stand, and goes by that. The same
  registration would be refused again.

The address, the phone's key and its secret are secrets. With the three of them and the private half
of the host's `key` anybody could show notices on that phone. Without that half they could not: the
push service takes nothing at the address that another key has signed. None of the four is in an
answer, a log or an error.

## The phone app's bridge

`1/bridge/` holds what goes back and forth within the phone app: between the page, which is the
host's own UI in a WebView, and the app around it, through which alone that page reaches the host.
The name says who sends it. It goes by the same protocol numbers. Rust neither sends nor reads any
of it, so `recorded.rs` leaves the folder out, and the tests of the UI and of the app read it.

Each message is JSON text with a `type`. The examples are of one page. Its ask 1 reads a
conversation, 2 is a press, 3 listens to the events, and 4 asks what came of the press. Both
`app-piece-not-done.json` and `app-piece-answer-gone.json` follow the head in
`app-answer-refused.json`: one says that the host did not do the press, the other that it got it and
knows no more. `app-piece-events-begun.json` and `app-piece-events-rest.json` are one line of the
events.
`page-look.json` has the user's look for the app to keep, and `app-hello-with-a-look.json` is the
first word of an app that kept it, to a later page of the same host.
`app-hello-with-own-screen.json` is the first word of an app that takes `page-own-screen.json`, and
`app-hello-with-all-offers.json` that of one that does both and has the user choose photos.
`app-hello-with-drafts.json` is that of one that also keeps what the user typed and has not sent. A
page says `page-drafts.json` to it once, `page-draft.json` for a text that changed, and
`page-draft-gone.json` for one that is gone.
`app-hello-with-a-clock.json` is the first word of an app that says how the phone writes its times.
`app-hello-with-views.json` is that of one that also shows agents' views and MCP apps. To such an app
alone a page says `page-choosing.json`, which it answers with `app-choose.json`. `app-view-failed.json`
is about the document that `phone-request-view.json` in the folder above asks for.
`app-hello-with-notices.json` is the first word of an app that also shows notices of the sessions that
wait. To such an app alone a page says `page-waiting.json`, or `page-waiting-none.json` once none does.
`app-open.json` has the page show the session whose notice the user pressed.
`app-hello-with-share.json` is the first word of an app that also takes in what other apps share. To such
an app alone a page says `page-shares.json`. `app-share.json` tells it that something waits, and
`app-share-again.json` that this may be somewhere already. The page answers with
`page-share-take.json`, which has the app send `app-share-content.json` or
`app-share-content-without-text.json`, and then with `page-share-placed.json`, or else with
`page-share-dropped.json` or `page-share-later.json`. `app-share-gone.json` ends all that.

Both sides keep to these rules:

- **The page says only `hello` until the app has answered it.** The app's `hello` names the number
  it `picked`. Where none fits it names none, the page says nothing more, and the app shows a screen
  of its own.
- **Each `hello` is a new page,** whose asks count from 1 again, and which has no layer open until it
  says `layers`. What the page before it read ends, and so do its events. A press of that page goes
  on to its end. The new page is told nothing of all that.
- **The first `layers` says that the page's screens are drawn.** The app's own screen stays over the
  page until then, so the page says it once they are drawn in the user's look. Where the app offers
  `look` and has none, the page waits for the host's word, for a second at most. The app has to know
  it at once, so it looks for it only in messages of 64 letters at most: `layers` gets no long field.
- **A `look` is the user's look as the host said it,** for the app to keep and to give to the next
  page of this host in its `hello`, so that this one is drawn in it at once. It goes out only to an
  app that offers `look`, once the page is drawn and the host has said all of the look, and again as
  that changes. The background may change without it, as when the phone goes dark: then the page says
  the `text` that the app has already, with the new `background`.
- **The `text` of a look is the page's own.** The app keeps it as it is and never reads it. The page
  that gets it may be another version than the one that wrote it: it takes what it knows, field by
  field. It has at most 262,144 UTF-16 units. A longer one goes without the user's stylesheet, and is
  never cut.
- **The `background` of a look is the colour behind the page,** for the app to have around it. It is
  `#rrggbb`. Anything else counts as none, and the look is kept all the same.
- **An app that offers `drafts` keeps what the user typed and has not sent,** encrypted, and gives it
  to the next page of the same host in the `drafts` of its `hello`. Without any there is no such
  field.
- **`drafts` says that the page took these over,** and hands over each change from now on. It says so
  once, right after the app's `hello` and before any `draft`. The app then knows that nothing which
  was typed is lost with that page.
- **A `draft` is all that is at its `place` from now on.** Without a `text` there is nothing any more,
  as after the text was sent or cleared.
- **The `place` and the `text` of a draft are the page's own.** The app compares places, and reads
  neither. The page that gets them may be another version than the one that wrote them: it leaves
  alone what it does not know, and the app keeps that until a page says something else of that place.
- **A place has at most 1,024 UTF-16 units, a text 262,144, and all texts of a host 1,048,576** at no
  more than 200 places. The page tells the user of a text that is past that, and says that there is
  nothing at its place. Where it hands over too much all the same, the app drops what it had at that
  place, so that no older text stays there.
- **A press waits for the phone's disk:** it goes out once the drafts that the page said before it are
  written. So a page marks a text as being sent, says that, and then presses. A text that a later page
  finds without a mark was then never sent. If the disk cannot be written, the app deletes what it
  had there, and the press goes out. After 5 seconds it goes out in any case, and there alone a
  text without a mark may have been sent.
- **The `clock` of the app's `hello` is the phone's own setting** for the times it writes: 12 or 24
  hours. The page writes its times so too, since a WebView goes by the language alone. An app that
  sends no `clock`, or anything but these two numbers, leaves the page to its language. The page takes
  it from the `hello` alone, so a setting that is changed while a page is open holds from the page's
  next load on.
- **An app that offers `photos` has the user choose them for a field for files.** It does so only
  where the field's `accept` is `image/*`, word for word, or that and the entry with a `word`, as told
  below: for one, for several with `multiple`, or for one from the camera with `capture`, and never for
  the last two together. Any other field hears at once that nothing was chosen.
- **`choosing` says that the page is about to open such a field,** as the user has just pressed for
  photos. It goes out only to an app that offers `views`. That one has frames in its page with somebody
  else's HTML, which can ask for files as well, and WebView does not say which frame it is that asks.
- **`choose` answers each `choosing` at once, in their order, with a `word`** by which the app knows the
  page's own field: small letters and digits, at random and new each time. The page opens its field
  with exactly two entries in `accept`, `image/*` and `application/x-swarmed-<word>`. No frame can read
  them. A `choose` without a word, or with one that has any other sign in it, is passed over.
- **A word is good for one field.** It is worth nothing after that use, after 3 seconds, after the next
  `choosing`, once the page loads anew, or once another host is shown. Neither side writes it in a log
  or in an error.
- **After a second without its `choose` the page opens the field with `image/*` alone,** since a browser
  opens one only for a short time after the press. A `choose` that comes later opens nothing.
- **A field with `image/*` alone is served only while no document of the host's was given to that
  page,** announced or not: so photos also work on the page of an older host, which never says
  `choosing`. From the first document on, the app refuses at once every request without the right word,
  and the user has to press again.
- **An app that offers `views` shows agents' views and MCP apps.** The page loads each in a frame, from
  the views' address (`VIEWS_ADDRESS` in `crates/protocol/src/address.rs`) with the id behind it that
  the host gave the document, and the app asks the host for that. For any other app the page makes no
  such frame.
- **`view-failed` says that a document did not come into its frame,** whatever the reason: the link was
  lost, the host took too long or has it no more, or it is too large. `view` is the id that the frame
  asked for. The page passes over one that it does not know.
- **An app that offers `notices` shows one for each session that waits for the user,** as the host
  sends them to it while it is closed or locked (see "Pushes" above). Over the bridge go the
  sessions' numbers alone, and no name and no text.
- **`waiting` says which `sessions` wait for the user and that no other does,** so that the app takes
  away the notices of all others. One that the user has open on the page is not among them. It goes out
  only to an app that offers `notices`, and only while the link is up and the page has read the
  sessions over this very link. It comes each time that they change, and once after each new link, also
  if they are the same. Without any the list is empty. The app passes over a `waiting` whose `sessions`
  are anything but whole numbers: it takes no notice away for what it cannot read.
- **`open` says that the user pressed the notice of this `session`** and wants to see it. The app says
  so once, to the page there is, or to the next one right after its `hello`. The page shows the
  session's conversation, with the list of all that waits behind it. If it does not know the session,
  it waits until it has read the sessions anew over a link, and shows that list if it is not there
  then either. If the user goes elsewhere on the page meanwhile, or types anything there, the page
  passes the `open` over.
- **An app that offers `share` takes in text, links and images that other apps share,** and keeps them
  until the page has put them into a message that the user is writing. Any app on the phone can start a
  share without the user. So neither side ever says that the user shared something.
- **`shares` says that the page knows what to do with a share.** It says so once, right after the app's
  `hello` and before its first `layers`, and only to an app that offers `share`. The app takes a page that
  has not said so by then for one of an older Swarmed, and tells the user that.
- **`share` says that one waits,** by its number, and of what kind it is: whether it has a `text`, and how
  many `images`. With `again` a page was given it before, so that it may be in a message already. It goes
  out only while the user sees the page, once for each share, and again as the user asks for it. The page
  then asks the user where it goes.
- **`share-take` says that the user chose a place,** and has the app give what is in the share. Until then
  the page has nothing of it, and the app has not looked into any image.
- **`share-content` answers it.** `images` are paths at the page's own address, each good for one GET, for
  this page alone and until the next `share-take`. The app draws an image anew as it is asked for, and
  answers with a JPEG. Status 422 says that it cannot be read: the page puts in the rest, and says how many
  are missing. After any other status it puts in nothing at all. The app gives no image any more once the
  user has turned away from the page or the app is locked, also when they are back: the page then has to
  say `share-take` anew.
- **The page puts the text below what the user has typed,** and never in place of it. It sends nothing, and
  presses nothing. Before that it looks whether the share and the place are still there.
- **`share-placed` says that all of it is where the user wanted it.** The page says it once the images are in
  the message and it has said the `draft` of that. The app then deletes the share.
- **`share-dropped` says that the user does not want it,** and the app deletes it. While the user does not
  see the page, or the app is locked, it counts as `share-later`.
- **`share-later` says that the user turned away from it,** or that it could not be put where they wanted
  it: the app keeps it.
- **`share-gone` says that a share is no more, or not for this page:** the user dropped it in the app, or
  another host is shown. It also answers a `share-take` for one that the page was not told of. The page puts
  nothing in then, and asks nothing more about it.
- **A `share-content` with a number and a broken rest counts as `share-gone`,** or the page would wait for it
  for good.
- **A body comes in pieces, up to the one that is `last`.** An ask says how many follow it, and 0 is
  no body. An answer has at least one, with an empty `text` if there is nothing to say.
- **A piece never ends inside a character.** It may end inside a line of the events, which can be
  longer than any piece.
- **The app reads no message longer than 1,048,576 UTF-16 units,** the `length` of its text in Kotlin
  and in JavaScript. So a piece of the page's has at most 262,144. Written into a message it is at
  most twice as long, since a body is JSON and has no bare control characters.
- **The page sends the pieces of a body at once,** and gets no `took` for them. An ask past a limit
  of the app's is answered as not done if it names a press (409, `void`), else with `failed`.
- **At most 8 pieces of one answer are under way.** The page says `took` as its reader takes one.
- **A piece of the app's has at most 65,536 UTF-16 units.** Lines of the events that wait for the
  page go together in one piece, and a line that comes while none is under way goes at once.
- **An ask that is over holds nothing up.** The page says `took` at once for a piece of one, also
  after it counted a broken piece as failed, so that the app never holds the rest for good. It also
  says `stop` for an ask whose answer it could not read, unless that is a press: the app cannot know
  of it, and would go on. The app passes over a `took` or a `stop` for an ask that it no longer has.
- **A press is never stopped.** That is an ask of `/api/call/…` with the header `swarmed-press`,
  which the page only stops waiting for. `/api/press` has the same header and is a question, so it
  may be stopped.
- **`failed` says that no answer comes,** or, after an `answer`, that the rest of it does not.
- **`standing` follows the app's `hello`,** and comes again with each change. Down without a `cause`,
  the link is only being made, or was just lost, and nothing more is known.
- **A `cause` says no more than the app has found out:** the phone is `offline`; it reaches
  `no-relay`, so that nothing is known of the host; a relay no longer takes an app this old,
  `app-too-old`; the app itself has `stopped` trying, for a while after a mistake of its own or for
  good; or the host was tried and is `silent`. A page that does not know a cause says that the host
  does not answer.
- **`try` is the user's press on "Try again",** on which the app tries at once. It goes out with
  every such press while the page's link is down, and never by itself. The page also asks for the
  events again and again by itself, so an ask for them is no such wish. No offer names it: an app that
  does not know it passes it over.
- **`own-screen` asks for the app's own screen,** as the user does with a press. It goes out only to
  an app that offers it. The page stays behind that screen as it is.
- **`newer` says what a newer app would add,** to be shown as the host's words on the app's own
  screens. Its `text` is at most 4 entries, one to a line, each of at most 48 letters: more than 4 are
  left out, and a longer one is cut. An entry is words alone: letters and digits of any script with
  the marks that belong to them, spaces and `' ’ , - ( ) &`. One with any other sign is left out
  whole, and so is one with a letter that looks like a dot, a slash or a colon, or with letters of two
  scripts in a word that are not written together. The last `newer` counts, and an empty one takes
  it back. The app stores nothing of it.
- **`ui` names a newer UI only once a new page would get that one,** or the page would load again
  and again.
- **What cannot be read breaks nothing.** An `ask`, an `answer` or a `piece` with an `id` and a
  broken rest counts as failed. Anything else that is unknown or broken is passed over. The names of
  headers count in upper and lower case alike.
