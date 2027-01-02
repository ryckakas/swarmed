# The UI

[← Back to README](../../README.md)

The front end is React and TypeScript, in `ui/`. These are the rules a change to it keeps to.

## Where things go

- **The UI reaches the app only through `Api`** (`ui/src/api/client.ts`; `mock.ts` for
  `pnpm dev`). `types.ts` mirrors what the core serialises by hand, in its snake_case: change
  both together.
- **UI logic lives in pure, tested functions** (`tree.ts`, `transcript.ts`); components and the
  store stay thin.
- **Ask what an agent, a tracker or a platform can do, never which one it is**
  ([why](../decisions/0007-strategies-for-what-differs.md)). What it can do comes from the core, as
  `AgentInfo.capabilities` does; its name and its icon are in one table for each set, as agents' are
  in `providerIcons.ts`. The comparisons that are still there go with
  [#1020](https://github.com/ryckakas/swarmed/issues/1020) for agents,
  [#1022](https://github.com/ryckakas/swarmed/issues/1022) for devices and
  [#1023](https://github.com/ryckakas/swarmed/issues/1023) for trackers: add none.
- **A value from a set is a named union, never a `string`**
  ([why](../decisions/0016-closed-sets-are-types.md)), and no TypeScript `enum`: the compiler then
  refuses a word that is not in it. `bareWords.test.ts` reads the sources with their types, and
  fails for a plain `string` compared with a word such as `"changes_requested"`. Its two lists are
  kept as [the core's](core.md#where-things-go) are. The mock is left out.
- **One place each:** a shortcut in the `ui/src/hotkeys.ts` table, never a key handler of its
  own; every dialog is `Dialog` (`Dialog.tsx`, the one `<dialog>`, as `dialogs.test.ts` checks),
  never a frame or class of its own.
- **A settings' tab holds one group of settings, or parts:** what belongs apart stands in a part of
  its own (`settingsParts` in `settingsMenu.ts`, drawn by `components/SettingsParts.tsx`), a tab
  across the panel's top, not further down under a heading. A heading inside a part names a table or
  list that belongs with the rest, as Role defaults does under Roles. Every entry of "Find a setting"
  names its part, so that a hit opens it. A part once shown stays drawn, out of sight, so a look at
  another ends nothing in it, neither what is half typed nor what runs. One that has to start anew
  each time says so (`anew`).
- **References under a message follow one pattern** (`mentions.ts`, `githubMentions.ts`,
  `attach.rs`): a menu opened by a sign, a token in the text, a fixed list under the words that
  front ends read back. A new kind reuses it. Sending asks the network nothing.
- **`ui/src/clock.ts` is the one place that writes a time of day** (`timeOfDay`), as the reader's
  language does, and in the phone app by the phone's setting of 12 or 24 hours. `clock.test.ts` finds
  a file that does it by itself, the sample data and the game left out. Two are in 24 hours for
  everybody: a schedule's times, as the core writes them (`clockOf` in `schedules.ts`), and the lines
  of the browser's console (`lineTime` in `browser.ts`).
- **No built-in button for one person's workflow**: that is what an action is for
  (`actions.rs`).
- **The game is walled off** (`ui/src/game/`): it imports nothing of the app, and the app reaches
  it only through its `index.ts`, loaded lazily (`game/boundary.test.ts`).
- **A part loaded on demand goes through `lazyPart`** (`components/lazyPart.ts`), never `lazy`
  itself (`components/onDemand.test.ts`): a page open across an update finds the part's file gone,
  or its link to the Mac lost, and an error React is handed takes the whole window down. The part
  then offers to try again, and does by itself once the link is back (`components/onDemand.ts`). The
  game, which is no component, is loaded and offers the same way (`OnDemand`, `ReloadOffer`).

## The phone screens

A narrow browser elsewhere shows screens of its own in place of the window: a list, and a
conversation that fills the screen (`ui/src/phone/`). `phoneScreens.ts` decides which window gets
them, unless the user chose the full window there. Inside the phone app they are all there is, at
any width.

- **Another layout over the same store, `Api` and parts**, never a second app: what is said and how
  it is drawn is shared, so that a new kind of message shows in both. Only the screens' own frame,
  lists and message box are in `ui/src/phone/`.
- **One file names that folder** (`components/Screens.tsx`), with `import()`, so that a wide window
  loads none of it (`phone/boundary.test.ts`). What keeps the store in step (`connect`) is there
  too, above both layouts, so that changing between them loses nothing.
- **A part both show has to suit a finger**: at least 48 px either way for what is pressed, nothing
  said or offered only under the pointer, no key named, no focus taken as it appears, since that
  opens the keyboard. Large text, icons and rows come from the tokens the root sets (`phone.css`);
  what no token reaches goes into `styles/touch.css`, under `[data-touch]`; `useTouch`
  (`components/touch.ts`) is for what no stylesheet can settle. A line of a diff is the one
  exception, lower so that a change can be read, since a press beside the right one does no harm
  there: `touch.css` says why.
- **A request is drawn by `Request`** (`components/Request.tsx`) wherever it stands, a list of them
  too, never by its prompt directly: under a finger it takes no press that began in its first
  moment (`safePress.ts`), as it can come up under a finger already on its way. `openRequests`
  (`pending.ts`) says what still waits.
- **Sending is `useMessageBox`'s**, for the desktop's message box and the phone's: a box only draws.
  Nothing typed is ever lost: a message taken back or not sent goes in front of what was typed since
  (`takeBack.ts`).
- **What only the Mac does says so in words** (`components/OnTheMac.tsx`): `macOnly(command)` marks
  an inert control, and where a control or a screen is left out, `useElsewhere(command)` gives the
  place to name. Inside the phone app that is always the Mac, as there is no full window.
- **A finger's pan and the glide after it are the reader's move** (`panned` and `glided` in
  `scrollSpot.ts`): a reply being written does not pull the conversation back.
- **A tab is an entry in `TABS`** (`phone/tabs.tsx`): the first is home, and the bar is there with a
  single one, so that nothing moves as others join. Its id is kept over a load of the page and never
  changes; a page that finds none of that name opens home. One with something that needs the user
  counts it with `needYou`, a number laid over its icon; one that starts something which goes on
  under another tab says `starts`.
- **Nothing on the Waiting tab moves by itself** (`phone/waiting.ts`), so that no button comes under
  a finger on its way to another. An entry keeps its place and its height (`roomsFor`) whatever
  becomes of its session or of what is read of it, and what begins to wait joins at the end. What
  is put on a card later fits in that height or scrolls in it, and comes and goes without moving
  the buttons: the number of requests and what else is open lie in the card's head.
- **The list is laid out anew only where no finger can be on its way**: as the tab is shown, as the
  page comes back into view, as "1 new" is pressed, and while nothing is on it. As the page comes
  back, the link to the Mac is looked at first: the list is laid out once that is up, since before
  that the sessions are as they were when the phone was put away, and nothing on it can be pressed.
  Not as a link lost while someone looks at the list is up again: what they read stays where it is,
  and what happened meanwhile joins under "New".
- **What was awaited opens only where the user still is.** Reopening, bringing back and starting
  take a while. Then a conversation opens by itself only if nothing else is on screen by now
  (`phone/searchGoing.ts`, `useInFront` in `phone/startNew.ts`); else nothing comes up, and New
  says that it started. What is under way is noted in the store before anything is awaited, so that
  the second of two taps in one frame finds it.
- **A notice of the phone app opens its session** (`phone/notices.ts`), with the Waiting tab under
  it, and closes the sheets and dialogs that lie over the screens (`uncover` in `back.ts`). One that
  the page does not know waits until the sessions are read anew, and opens only where the user still
  is and has typed nothing since. To the app the page says which sessions wait, as `inbox` lists them
  without the open one, and only what was read over the link there is: the app takes away the notices
  of all others.
- **New keeps its words and choices by place** (`phoneNew.ts`): a repository's box is the window's
  own New task (`newTaskDrafts`), so that what is typed in one is there in the other. The words
  come first there and the place second, so both go along to another place, but for what is of one
  repository. How a task is named and started is `components/startTask.ts`'s, for both.
- **New says all that is chosen while its settings are closed** (`phone/newSettings.ts`), with what
  a role brings where something is left open. A new setting is one more `Setting` there, so that
  the line and the sheet both have it.
- **A start whose link was lost since the press is not sent**, up again or not. One whose answer was
  lost is `lostStarts.ts`'s from that moment on: the Mac is asked what came of it until it says, or
  the words leave the box, and only where it cannot say is the tree looked at. It is started again
  only by hand, and only where it did not come.
- **What a search found stays until the names for newer words are there** (`searchedAfter` in
  `searching.ts`), then all of it changes in one step. What was said joins under the names, never
  over them, and every row has one height. A search that failed or waits for the link says so, and
  never reads as nothing found (`searchStanding`).
- **What a result does is worked out from the tree as it is now**, not from the answer, as the
  results outlive what is done with them. A tap that comes to do something else counts as a move
  for `SafePresses` (`movedParts`), and asking for the same again does not.
- **A card's body is the conversation's `Dock`**, given only what is answered on a card
  (`cardShows`); what a card does not have, it names. A new kind of request is put on one side or
  the other there. Where a card's events come from is `useAsked`'s alone: they are the few that
  wait (`sessionEvents` with `waiting`), some 1.5 KB where a conversation can be megabytes. They are
  kept in `asked` and never put into `events`, which would show a part of a conversation as all of
  it. The core picks them by the rule of `isOpenRequest`: change both in one change.
- **How the link to the Mac stands is one value**, `state.link`: down as soon as anything speaks
  against the link (`api/linkStanding.ts`), and up only once the tree was read over the new one
  (`linkShown.ts`), as nothing is to be pressed on what was true before. No part finds that out by
  itself: whether the device has a network and the page is in view is asked in `browserTransport`
  (`api/http.ts`) alone, and the phone app brings a `Transport` of its own. A new cause is one more
  `LinkCause` with its words in `awaySaid` (`phone/linkSaid.ts`); one without words reads as the Mac
  not answering. The words say no more than is known: a link that is only being made says that, and
  not that the Mac does not answer.
- **What needs the Mac is off while that is away**, by `NeedsHost` (`components/NeedsHost.tsx`).
  `Request` and `Sheet` have it round what they hold, so a new kind of request or a new sheet has
  to do nothing; a sheet that needs no Mac says `local`. A button anywhere else goes into one, or
  with its reason into the list in `phone/needsHost.test.ts`, which counts the buttons of each file
  that stand in none. Why it is off is said once on a screen, over the first thing that is
  (`WhyOff`), and never where that would move a button.
- **A field to type in is never off**, or the on-screen keyboard goes and the screen moves with it. A
  request with one is told by `hasField` (`components/Request.tsx`), has `NeedsHost` round its
  buttons itself, and sends nothing on Enter while `useHostOff` says so.
- **`NeedsHost` and `Covered` are two things**: one turns buttons off, the other says that they are
  under something. Both start the first moment of `SafePresses` again as they end. What else moves a
  request while it can be pressed is handed to it as `moved`, for the same.
- **Nothing is sent late, and what was not answered is neither done nor undone.** While the link is
  lost a call that changes something rejects with `NotSent`; one whose answer was lost with it
  rejects with `AnswerLost` (`api/client.ts`). A command counts as a change unless `HARMLESS`
  (`api/linkStanding.ts`) names it. One that someone pressed has a name of its own, and before it
  settles the Mac is asked for about a minute what came of it (`api/presses.ts`): it may be done
  after all, or be known not to be. A new command is a press unless `UNNAMED` there says why not.
- **A press is never sent again, and what follows it never goes out late.** A call that was found
  done answers up to a minute after it was pressed. So whatever makes a second change after a first
  hands the first to `orLost` or `andLate` (`foundLate.ts`), the very promise `api` returned, and
  does not go on where its answer was lost.
- **Got is not done.** `AnswerGone` says that the Mac got a press and no longer knows whether it did
  or refused it. So nothing says after it that it was done, and no typed word goes: what is there is
  read again and tells, the conversation and the queue for a message, the tree for a start, the
  request itself for its answer. What is not there can be pressed again, by hand. A command goes
  into `ANSWER_UNUSED` (`api/presses.ts`), which spares its callers all that, only if it takes no
  message or title along, nothing is said after it, nothing but reading follows it, and the screens
  show by themselves how it stands. A closed session opened again is in it, as the tree and the
  conversation are read next. A stop of the task's browser is not, as that is started again after one.
- **A message whose answer was lost is in its box again at once** (`lostMessages.ts`), which says
  that it is being found out, and Send waits for that. The conversation and the queue are searched
  for it only where the Mac cannot say, or got it and knows no more: before that they would call one
  missing that is on its way.
- **Whoever pressed is told of `NotSent`, `AnswerLost` and `AnswerGone`**, while what is sent
  without a press goes through `reportUnasked` (`store.ts`). So a request is answered through
  `useAnswer` (`components/useAnswer.ts`) and a message sent through `useMessageBox`, never by a
  call of their own: they say that it is not known, and find out (`lostMessages.ts`). What tries
  again by itself waits for the link (`tries.ts`), not for a timer alone.
- **A request takes one press, wherever it is drawn**, until the Mac said what came of that. A
  browser elsewhere notes the button pressed in the store (`answersGoing`), never what was typed,
  so that a card, the conversation and the keys all know. A new way to draw a request answers
  through `useAnswer` and says how it stands with `PressSaid`. What came of a lost answer is said by
  the request itself (`Request.tsx`), and over the screens only where the request is out of sight by
  then: a banner would push the buttons down just as they can be pressed again.
- **On the phone screens no button moves another**, neither as it is pressed nor as its words change
  later: a finger may be on its way to that one. A pressed button is never narrower than it was, and
  has the room of all it may come to say from the press on (`PressSaid`). So that is one short word,
  which makes it no wider than the one for sending does, and a sentence goes where room is kept
  already. Where the word for sending is longer than the label ("Keep", "Accept"), the button after
  it stands at the far end. Measure it at 360 px too, and with large text (the layout Senior).
- **Back is one function's** (`back.ts`): it closes what lies on top, one at a time, then leaves the
  page. Whatever opens over the screens joins with `useClosedByBack(onClose)`, as `Dialog`, `Sheet`
  and the open conversation do, the first two as what lies `over` them all, and nothing else touches
  the page's history. Inside the phone app the layers are counted in memory (`historyInApp`), as
  Back is the app's there: it is told how many are open, and with none it closes itself. Tabs are no
  such layer, and neither is going from one conversation straight to another, as `NextStrip` does:
  what comes up by itself close to a request, as that strip does, stands in `SafePresses` too.
- **What lies drawn under something else starts its guard again as it is uncovered**, however that
  came about: a conversation also goes by itself, as its session is closed on the Mac. Whatever lies
  over a part of the screens that stays drawn says so to it with `Covered` (`components/touch.ts`),
  in the commit that puts it out of reach and back, and nothing under it is mounted anew. What lies
  over all of them calls `useCovering`, as `Sheet` and `Dialog` do: the second tap of a double tap
  beside a picture opened from a conversation would else allow what is docked under it.
- **What holds for every screen is said in one place**, `Top` (`phone/Top.tsx`), above them all and
  in the flow: a line that something failed or waits, or a mark of which host this is.
- **A choice is a `Sheet`** (`phone/Sheet.tsx`), from the bottom; a question that waits for an
  answer stays a `Dialog`. What is for the whole app is under the three dots of a tab's head
  (`Menu`, last in `ScreenHead`). A row that is off says why in its own words.
- **A long press is `useHold`'s alone** (`phone/useHold.ts`, its rules in `phone/hold.ts`): one
  finger at rest, never one that scrolls or stops a gliding list, and its lift presses nothing,
  wherever it lands. It is never the only way: what it opens is under something that is seen too, as
  the three dots of a conversation. A list that moves by itself says so with `useMovedBy`.
- **What can be done with a session is one sheet, at the root** (`phone/Tidy.tsx`), opened from
  anywhere with `askToTidy`. The row it was opened from goes as the list moves, and what lies under
  a sheet is `inert`, with every dialog drawn in there: so the dialogs a sheet leads to are drawn at
  the root as well (`PhoneScreens`). What acts at once closes the sheet first, and `Top` says what
  went wrong.
- **What Back closed is never replaced by another layer**: Chrome passes over an entry added without
  a touch since (`back.ts`), and Back would leave the page. A sheet that leads on stays one sheet
  with another `view`, and one that makes way for a dialog goes in the same commit as that comes.
- **A dialog that comes up under a finger** takes no press on its footer's buttons in their first
  moment, but for the way out, nor one beside it. What moves the footer by itself is handed to it as
  `moved`. It can lie over `Top`, so what went wrong with a press in it is its `problem`
  (`useSaidInDialog`).
- **What a session shows is in the store** (`phoneShows`): its conversation or its changes, the file
  open over them, the line picked in it, where each file was left and a group's repository, so that
  it is there again after another session. `showOnPhone` alone changes it. The strip that leads to
  the next session and the `Dock` are above the choice of tab and never mounted anew by it, so that
  what the agent asks is there on both.
- **An open file lies over all of its conversation** (`phone/FilePage.tsx`), and what is under it is
  `inert` and `Covered` in the same commit. It is one layer for Back whichever file it shows, and
  the comment being written is another over it. Only the user closes it: a file that leaves the list
  meanwhile stays and says so. The list under it is `held` (`phone/useListed.ts`): it stays drawn,
  and is read again once as the file closes, not after each of the agent's tools.
- **A list without a limit has rows of one height, each memoised**, as that of the changed files
  (`phone/Changes.tsx`): one that is read again moves only by whole rows. What it says with
  `useMovedBy` names all that can bring something else under a finger: the rows, what is said over
  them, and a request docked over the last of them.
- **A diff never changes under a finger** (`phone/useShownDiff.ts`): what is shown stays until the
  reader takes the newer one, and nothing is read while a line is picked, but once for a file opened
  at a line. One that reads the same is taken without a word.
- **Comments are never left behind without a word** (`phone/lots.ts`). They are sent as in the
  window, as one message for each repository of a group's task and one for those made on a turn of
  its session. So the tab counts all of them, the foot (`phone/ReviewFoot.tsx`) names those it does
  not send, and its sheet lists every lot, each cleared by itself.
- **A tap that stops a gliding box presses nothing in it**, where the box asked for that with
  `useStopsOnly` (`phone/useHold.ts`). Only for one that a finger alone moves: in one that moves by
  itself, as a conversation does, it would swallow presses that are meant.
- **What lies under a sheet is one layer of its own** (`isolation` on `.phone-under`): no `z-index`
  in a screen lifts anything over a sheet.
- **Photos are added by the plus beside the message box alone** (`phone/AddPhotos.tsx`), to the draft
  at a `DraftPlace` (`phone/makePhotos.ts`): another box that is to take them brings a place of its
  own. One that is being made smaller is in its draft (`Draft.making`), which alone says whether it
  is still wanted. So whatever changes a draft keeps what is in there, nothing is sent before it is
  empty, and a photo that is ready late goes to the draft it was picked for, or nowhere.
- **A message's images go in one call that holds no more than `RemoteLink.maxBody()`.** Photos are
  made to fit in it, all at one step (`phone/photos.ts`). A pasted image, and a photo drawn on since,
  only takes room there and is never changed. What is left out is said, never dropped in silence.
- **A photo is never sent as it was picked** (`phone/pixels.ts`): it is drawn anew, so that nothing
  but its pixels leaves the phone, and one that cannot be drawn is refused.
- **What opens a chooser of the browser's does so straight from the press**, or the browser opens
  none, and what listens to it is the page's, not a component's (`choosePhotos`): the user can be in
  the camera for minutes, and what was on screen may be gone by then. The phone app is told first
  (`announceChoice`), as it opens none that the page did not announce: a view in the page could ask
  for files too. A new field for files goes the same way.
- **A frame is never moved, only styled** (`components/fullView.ts`): one that changes its place in
  the page, or among its siblings, loads its document again, and what the user did in it is lost. A
  view or an app fills the screen from its own row of the conversation. So nothing between
  `.phone-conversation-under` and a view may hold what is `fixed` inside it, or cut what it paints:
  no `transform`, `filter` or `contain` there.
- **A view or an app that did not come says so in the room it had** (`components/LoadAgain.tsx`), and
  comes again with a press, or by itself as the link is back, never by a timer: what fails with the
  link up may fail for good. Each try hands its document over anew, so that it has an id of its own.
- **Only the user's press has a view or an app fill the screen**, never what its page sends, and the
  head over it (`phone/ViewHead.tsx`) is in sight at every height, so that no page passes for the
  app.
- **One session is on screen at a time** (`onePane` in `store.ts`): a pane nobody sees would count
  its session as read.
- **An answer counts as read only where its conversation is in sight** (`readInPane` in `store.ts`):
  one that comes while the changes, a file or a view are shown in its place stays unread until the
  conversation is back and the page is looked at. Whatever else comes to hide a conversation goes
  into `phoneShows`, or into that one condition.
- **They are built for Chrome 111 and newer** (`build.target` in `vite.config.ts`) and run in an
  Android WebView without an address bar: nothing newer than that is relied on, and nothing reaches
  the host but through `Api` and `RemoteLink`. The app itself
  [needs a newer one](phone.md#the-hosts-page).
- **The phone app is known by `api.remote.app` alone** (`inPhoneApp` in `phoneApp.ts`), never by the
  address, the width or the browser's name. What they say there names no browser, no pairing and no
  full window. The one exception is **Open in browser** on a view, which is the Mac's to do and off
  there, as in any page elsewhere.
- **What needs more of the app than the link to the host is asked for by name** (`useOffered`, an
  `AppOffer`), as the app and the host are updated apart from each other. What it does not offer is
  left out, and its place says where it is to be had; a control that is only one of several ways
  goes without a word, as the plus for photos does.
- **Nothing is drawn, nor read of the host, before the app's first word** (`InApp` in
  `components/PairScreen.tsx`). That says what the screens are drawn with, and what is drawn before
  it would change under the user's eyes. It is a message within the phone, so the page is empty for
  moments only.
- **Inside the app they start in the look that the app kept** (`keptLook.ts`), as the host's word can
  take a while. The app shows the page at the first `layers`, so that is said once the screens are
  drawn in the look (`historyInApp` in `back.ts`), and never waits for the host: without a kept look a
  second at most. A page that shows something else in their place says it too, as `MissingPhone` in
  `components/Screens.tsx` does.
- **Inside the app they stand before there is a listing** (`phone/Opening.tsx`), as the link can
  take a while: the head of the tab and the bar of tabs in their places, and rows still to come
  between them. So what a tab has under its head goes into `OnceRead`, with the hooks that read the
  listing or keep something of it. A browser shows its screens only once there is one.
- **They follow what can be seen of the page** (`phone/visible.ts`), so that the keyboard covers
  nothing: size by their own height, never by the window's (`vh`).
- **Whether the on-screen keyboard is open is told there too** (`data-keyboard` on their root), by
  the room it takes: never by the focus, which a field keeps as Back puts the keyboard away. What
  gives way to it on a screen that can be as low without one, as the bar of tabs does, asks for
  that. It gives way as a whole and comes back under a finger, so it stands in `SafePresses` that
  has `FootAt` in its `moved`.

## How it looks and moves

- **Size things with the tokens**, so every layout follows; a new fixed-size icon goes into the
  `zoom` lists of `ui/src/styles/layouts.css`.
- **Who draws by the user's look asks `look.ts`** (`styleOf` and those beside it), never
  `state.settings` alone: in the phone app a kept look stands in for each part that the host has not
  said yet. It is a thing of its own in the store and never goes into `settings`, which are written
  back to the host as a whole. Each part is out of use once the host has said it, also where it says
  that there is none. What the app is given to keep is the host's word alone (`lookOf`). A new part of
  the look goes into `Look`, with a default for a text that does not have it.
- **Nothing shown moves when the pointer comes** (the user's rule). What shows only under the
  pointer or with the keyboard is laid over what is there, or takes its room from text that gives
  way, never from beside something that shows anyway. Hover changes colour and opacity; only what
  the user asks for (a fold, a menu) moves things. A new sidebar icon goes into `offered` or
  `shown` of `RowParts` (`Sidebar.tsx`).
- **Running work is never hidden, and is drawn moving**: still means nothing runs. A running
  stack or browser is marked in the sidebar (`TaskOverview`); work left in the background keeps
  a session idle but marked (`inBackground.ts`, `StatusMark.tsx`).
- **Unread and the background count are flags beside the status, never statuses**
  (`Session::unread`, `BackgroundCount`). The core decides them and says so on its events
  (`SessionEvent::unread`, `SessionEvent::background`); the UI follows. A mark is the agent's
  word and a highlight the user's (`marks.rs`, `highlights.rs`): colours are names each theme
  draws, never values; a mark never stands in for the status, and no agent sets a highlight.
- **Figures being refreshed are never dimmed** (the user's choice): a line beside them says so.
- **What is read or takes a while holds its room while it loads** (the user's rule): a skeleton
  where the content will be (`Skeleton.tsx`), or room kept at the content's size, so nothing
  flickers, pops in or moves what is around it when it arrives.

## State

- **What is asked for as someone types goes through `useAnswerFor`** (`components/useAnswerFor.ts`):
  it waits for a pause and drops an answer to older words. A failure is `null` there, for the part
  that shows it to tell from nothing found.
- **Unsent text and per-session UI state are in the store** (`ui/src/store.ts`): drafts, recall,
  scroll spots and the like, in memory only. Never in a component, which goes when another
  session opens, and never on disk. A new kind goes with its session in `forgotten` and `closed`.
- **The one exception is what the phone app keeps**, as Android ends apps in the background whenever
  it likes: messages, New's words and comments on lines are handed to it over the bridge
  (`keepDrafts.ts`), and it keeps them encrypted on the phone, for that host alone. The page itself
  still stores nothing, in no store of the browser, and in a browser nothing is handed to anybody.
  - **A new kind of unsent text is lost with the app** until it has a form in `keptDrafts.ts` and a
    source in `keptSources.ts`. Its form is of format 1, to which fields are only ever added: a page
    of another version reads it, newer or older. What may be a secret and nobody typed there, as the
    line of a file that git ignores, is left out of it.
  - **What may have been sent is marked before it goes out.** A press leaves the phone only after
    what the page said before it is on its disk, so a new way to send kept text notes it in
    `onTheirWay.ts` as it leaves its box, and with its press by `whenNamed`. The next page asks the
    host what came of that press (`askAfter`), and never sends it by itself.
- **What is to outlive a new reading of a conversation goes by its row's number** (`rowNumbers.ts`),
  never by an item's key, which is a place in the list the window holds now: after a lost link the
  list is read again, without the events that are never stored.
- **A comment on a line is in the store from its first letter** (`reviews`, a pull request's review
  in `reviewDrafts`), and the box it is typed in only shows it (`CommentBox`). `useReview`
  (`components/useReview.ts`) counts, sends and drops a task's: what is counted is what is sent,
  wherever the line is by now. Two are the same comment only on the same line with the same code
  (`withComment`): what looks one up by its place alone (`commentKey`) asks `madeOn` too. Comments
  leave the store as they are sent and come back if that failed, marked (`maybeSent`) where the
  answer was lost, which the bar then says. What stands under someone's typing is not read anew
  until the box closes, and the box says when something newer waits.
- **What the task panel reads goes through `useKeptRead`** (`useKeptRead.ts`, and `useChanges.ts` for
  the changes): what was read stays while it is read again and while the link to the Mac is lost, and
  is read again as that is back. What a paired window is not served is greyed out by
  `macOnly(command)` and never asked for.
- **A new kind of unsent text counts in `unsentPlaces`** (`ui/src/unsent.ts`) and goes in
  `withoutUnsent` (`store.ts`). A page in a paired browser loads itself again once the Mac serves
  a newer UI (`newerUi.ts`), and what does not count is lost then; what counts and is never
  dropped keeps the page waiting for good. In the phone app it waits only for what is not kept, and
  for what is on the screen (`unsentWaits.ts`), which the line that says so goes by as well.
- **Whatever sends into a session queues while its agent is busy** (`sendOrQueue` in
  `ui/src/actions.ts`): sent straight in, it would take away a request the agent waits on. What
  appears by itself takes the keyboard only while nothing has it (`focus.ts`).
- **An answer from the core can arrive after an event published later.** Store state that is
  both read and published takes an answer only if nothing was heard since it was asked
  (`queueAnswer`, `treeReads`); the tree is read only through `readTree`.
- **Core and sidebar count the same siblings** (`session_siblings` in `order.rs`,
  `nestedSessions` in `tree.ts`), or a drag lands short.
- **The centre never holds on to a session that is gone.** Every way a session on screen, in
  any pane or a window of its own, goes (closed, deleted, its task or repository removed, here,
  elsewhere or by an agent) passes through `leaving` in `store.ts` before anything of it is
  forgotten; a session's own window closes then (`connectWindow`).

## Checking a change

Check it in a browser with `pnpm dev`: sample data and a scripted agent. Every trigger word and
sample state is listed at the top of `ui/src/api/mock.ts`, with details in the `mock*.ts` beside
it. The README's screenshot and GIF are of this sample data, never of anyone's real projects.

The phone screens are at `?remote` in a window at most 640 px wide; look at them at 412 px, as a
touch screen, in the browser's device toolbar. `?remote&link=offline` and `?remote&link=silent` show
them without the Mac, with `&app` also `connecting`, `no-relay`, `app-too-old` and `stopped`, and the
words in `ui/src/api/mockLink.ts` lose the link for a while.
`?remote&app` shows them inside the phone app, and `?remote&app=slow` holds the listing back a few
seconds; with `&look` they start in a look that the app kept, until the host says the sample's own,
with `&drafts` text is back that was typed before and not sent, some of it maybe sent, and with
`&clock=12` or `&clock=24` the phone is set to write its times so. `&views=lost` has the first
document of each view and app not come, `&views=press` has a WebView that keeps none in, and
`?remote&app=old` is a phone app from before it showed any, or notices, or took in what others share.
With `&share` another app shared a text and two images, with `&share=broken` one of them cannot be read,
and `shareAgain()` and `shareLeft()` in the console have it wait again and say what became of it.
`keptDrafts()` in the console is what the app has of what is typed. `pressNotice(1)` there presses the
notice of session 1, and `noticesLeft()` is what the page said last of the sessions that wait.
`pressBack()` in the console is the phone's Back there (`ui/src/api/mockApp.ts`). What gives way to
the on-screen keyboard shows as the page is made lower with a field focused: from 770 to 477 px at
412 wide, and from 279 to 51 at 914, as in Chrome on a phone. The keyboard itself and the phone's
largest text need a phone or an emulator.
