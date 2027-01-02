# Architecture

[← Back to README](../README.md)

How Swarmed is built. The rules a change keeps to are beside this page, one for each area, in
[`docs/development`](development). Why it is built so, and what was rejected, is in
[Decisions](decisions/README.md).

```text
crates/
├── core/       swarmed-core: projects, tasks, worktrees, agents, sessions, the store; no UI
├── cli/        swarmed: the command, a thin front end over the core
├── app/        swarmed-app: the desktop app, a Tauri shell over the core
├── protocol/   swarmed-protocol: what a host and its phone app say to each other, published too
├── phone/      swarmed-phone: the phone app's side: reaching a host and asking it, never published
├── phone-ffi/  swarmed-phone-ffi: what the app's Kotlin part calls of it, never published
├── phone-bindgen/
│               swarmed-phone-bindgen: writes the Kotlin code for that, never published
├── serve/      swarmed-serve: the server for paired browsers and the phone app's way in, published
│               for the command
├── webkit/     swarmed-webkit: turns two features of WebKit's off in the app's windows, never
│               published
└── dictation/  swarmed-dictation: voice input's recogniser, a program the app carries
ui/             the app's front end: React and TypeScript, built by Vite
phone/          the phone app, for Android: Kotlin, built by Gradle, with crates/phone in it
```

## One core, two front ends

Everything Swarmed does is in `swarmed-core`. The command and the app only drive it: the app's
commands forward to the core and add nothing (`crates/app/src/commands.rs`), apart from updating
the app itself (`crates/app/src/update.rs`). What only the app shows, it draws from what the core
says: the count on its Dock icon from `Core::inbox()` (`crates/app/src/inbox.rs`), and on a Mac
the menu bar's icon with its menu, from the same (`crates/app/src/tray.rs`, `glyph.rs`).

The UI reaches the app through one interface, `Api` (`ui/src/api/client.ts`). `tauri.ts` calls
the app; `mock.ts` serves sample data, so `pnpm dev` runs the whole UI in a browser with a
scripted agent; `http.ts` calls `swarmed-serve`, for a browser paired for
[remote access](#remote-access), and for the same page inside
[the phone app](#the-page-in-the-app), over a bridge to the app (`bridge.ts`).

## Sessions

A session is one agent at work in a task's worktree. Agents sit behind one trait,
`AgentBackend` (`crates/core/src/agent/`):

| Backend | Speaks to |
| --- | --- |
| `ClaudeBackend` | the installed `claude`, over its line-delimited JSON (`stream-json`) |
| `AcpBackend` | any agent that speaks the [Agent Client Protocol](https://agentclientprotocol.com) |
| `FakeBackend` | nobody: a scripted agent for tests, and for `SWARMED_FAKE_AGENT=1` |

What an agent says becomes `AgentEvent`s. The core stores each one before publishing it on one
stream (`Core::subscribe`) for every session, which the front end reads. The pieces of a reply
still being written are only published, never stored: the whole reply follows them.

Each event is a row of its own in a SQLite database, `swarmed.db` in the data directory, with its
contents as JSON. How the two may change is in
[Data and compatibility](development/core.md#data-and-compatibility).

## What runs where

- **Git** is the `git` program, never a library (`git.rs`). **GitHub** is the user's own `gh`.
  The core's one HTTP client that leaves this machine is the MCP client that reads Linear's and
  Jira's issues from their official servers, with Swarmed's own sign-in (`trackers.rs`). Two
  clients more each talk to one program of the task's own on `127.0.0.1`, written by hand for
  it: WebSocket to the task's Chrome (`browser/ws.rs`), and the gRPC of a task's Android
  emulator, HTTP/2 over the `h2` crate, for the Device pane (`devices/pane/link.rs`).
- **The phone app's way in** is an iroh endpoint in `swarmed-serve` (`phone/`), the one part that
  both connects out and listens on every interface. It is open only while the user turned it on and
  a phone is paired or being paired: see [The phone app](#the-phone-app).
- **Notices for a phone whose app is closed or locked,** and the last push to one that the user
  revoked, leave by an HTTP client of `swarmed-serve`'s (`push/`), for Google's push service alone
  and only while the user turned them on and the phone asked for them: see [The phone
  app](#the-phone-app).
- **Whatever Swarmed starts** (hooks, stacks, agents, the status line script) gets the `PATH` of
  the user's shell (`shellenv.rs`). An app opened from the Dock would otherwise have only the
  system's and miss Homebrew, Nix and version managers. A shell that is slow to answer holds
  Swarmed's start up for 8 seconds at most: until it answers, the folders installers use stand in.
- **Swarmed's own tools for agents** are an MCP server, served by the same program started with a
  hidden `tool-server` argument (`toolserver.rs`). Claude Code has it as `swarmed`, any other agent
  under a name of the installation's own (`server_name.rs`). The agent starts it; it reaches the
  running Swarmed over a socket in that instance's private temporary directory.

## Several Swarmeds on one data directory

- **Two Swarmeds can share a data directory**, such as the installed app beside a development
  build (`presence.rs`). The first to arrive holds a lock on `run/first.lock`, and only it
  settles the sessions an earlier run left busy, and stops on quitting the stacks it did not
  start.
- **What another Swarmed writes reaches the window** (`elsewhere.rs`): the command line, or a
  second app on the same data. The app looks every second. Another process's commit changes
  SQLite's `data_version`; the sessions' new events are then published in order as if the app
  had written them, the tree is read again when its rows changed or a stack started or
  stopped, and a configuration file changed on disk has the configuration read again. A model,
  effort, supervision or compact window another Swarmed stored for a session whose agent runs
  in the app, as `swarmed session set` does, is passed on to that agent as a change in the
  header would be.
- **A session's agent runs in one Swarmed at a time.** The one that starts it holds a lock on
  `run/sessions/<id>.lock` until the agent has gone; the system lets go of it when that
  process ends, however it ends. Another Swarmed refuses meanwhile to start, stop, close or
  delete the session or to remove its task, and a message queued for it there goes once that
  run is over.
- **An agent's program is not replaced under a session** (`agent_upkeep.rs`). The Swarmed that keeps
  house [keeps the agents up to date](coding-agents.md#kept-up-to-date). While Homebrew puts a new
  version of one in place, which deletes the files of the one before, it holds a lock on
  `run/agents/<agent>.lock`, taken only while no Swarmed on the data runs a session on that agent,
  and every one of them refuses to start one meanwhile; what no person sent waits in the session's
  queue until it is over. Homebrew holds that lock too, so it lasts until Homebrew has ended, also
  if Swarmed quits or crashes first. The attempt is claimed in the database first, so that two never
  update one agent at once.
- **The first to arrive passes its place on.** The app and `swarmed serve` are the front ends
  that stay. With two open, the one left over takes `run/first.lock` once the first has quit:
  it then stops every stack when it quits and puts the sessions the first left busy back to
  idle, and an app shows the notices of what the command line runs.
- **`swarmed serve` keeps house with no window** (`Core::arrive_without_window`): it settles,
  takes the house and runs the house's followers as the app does, but shows no notices. The
  locks of the agents it runs do not say they are shown, so an app that keeps house beside it
  shows their notices; an app that arrived second beside it shows only its own agents' notices,
  and no menu bar icon, until `serve` ends.

## HTML views

An agent can answer with HTML. Swarmed shows it in a sandboxed frame (`allow-scripts` only) loaded
from `swarmed-view://`, a scheme the app serves with a policy of its own (`VIEW_POLICY` in
`views.rs`): no requests, no forms, nothing but inline styles, scripts, and images and fonts
from `data:`. The app's own policy allows frames from that scheme and nowhere else. A link
pressed in a view is shown with the site it leads to and its whole address, both as the browser
reads them, and opened only when the user says so.

Whether a view shows by itself is the core's to say, by one of three rules (`views/rule.rs`): it is
kept off the network and does; it cannot be kept off it, and waits for a press; or there is nowhere
to load it from, and it shows on the Mac. The page asks with `view_rule` and draws what it is told
(`ui/src/viewRule.ts`), an MCP app by the same rule as a view.

In the window it is the first, as long as two features of WebKit's are off there: connections from
one page to another, and connections made ahead for a link. The app turns both off in every web view
it makes (`webkit.rs`, by `crates/webkit`), for the page and the frames in it. The switches are
WebKit's own and may be gone in any macOS, so nobody relies on having turned them: the page looks at
itself for both and says what it found, and unless both are off, views wait for a press there too.
How a page in a paired browser comes by its rule is under [Remote access](#remote-access). One in the
phone app comes by it in the same way, at that app's own door.

A document can fail to come: it could not be handed to the core, or its frame was never given it. A
frame says nothing of the second. Only the phone app knows, as it gives the frames there what they
load, and tells the page which one it was (`view-failed`). The view or the app then says in its place
that it did not load, with **Load again**, and is loaded again by itself each time the link is back
(`ui/src/components/LoadAgain.tsx`). Where a newer document of a view did not come, the one before it
stays.

**Open in browser** writes the view to a file among the system's temporary ones, as a page of
Swarmed's own that holds one sandboxed frame with the view in it, both under the same policy. The
page does there what the window does here: it asks before a link is opened, and it also has the view
scroll and print whole (`views/opened.rs`, with the page beside it).

A view an agent shows with `show_html` and an `id` can be kept up to date: shown again under
that id, its new HTML replaces it in place, and data sent alone is posted into its frame by the
window, where the view's script hears it through `swarmed.onData`. Nothing is fetched for it,
and the view's policy is unchanged: the frame is handed the JSON the agent sent, and nothing
else. Only views shown through `show_html` can be updated, not `html-view` blocks in a reply.

On the phone screens a view stands in the conversation at one height, cut where it is higher, and so
does an MCP app, which scrolls by itself. **Full screen** in its head lays it out over the
conversation, by styles alone: its frame stays where it is in the page, since one that is moved
loads its document again (`ui/src/components/fullView.ts`). An app is told of the room it has as
that changes, and has no say in it. The full window has none of this.

A changed HTML file's preview in the Changes tab is shown the same way: the file as it is in the
worktree is handed over as a view and drawn in the same frame, under the same policy, never in
the app's origin. Whatever the branch holds runs there as an agent's view would, and loads
nothing. The file is read, as it was and as it is, by `versions.rs`, which hands the window an
image only as a `data:` address.

## Remote access

`swarmed-serve` serves the same UI, `ui/dist`, to browsers paired for
[remote access](configuration.md#remote-access), over the same core as the window: an agent
started from a phone runs in the Swarmed that serves, so served by the app it is never
"elsewhere" for the window. It is a crate of its own so that the core links no server, and is
published beside the core, since the command depends on it. Two front ends run it
(`follow_remote`): the app, with the UI's files as its webview has them, and `swarmed serve`
(`crates/cli/src/serve.rs`), with a copy of `ui/dist` the command embeds when it compiles
(`crates/cli/build.rs`). That copy is there only when the command is built inside the
repository: one built from crates.io carries none, and its `serve` refuses to start. Either
runs it while `remote_access` is on and it keeps house (`presence.rs`), on `127.0.0.1` and the
Mac's Tailscale address (`remote_access.rs`), and starts, stops or moves it as the setting and
the address change. `swarmed serve` turns the setting on as it starts, and prints its state
each time it changes, read from the same status Settings shows. It
listens at two ports, both or neither: `remote_port` for the UI and its API, and the next one
(`remote_views_port`) for agents' views and MCP apps (`views.rs`), an origin other than the UI's.

| Port | Request | Token | Answer |
| --- | --- | --- | --- |
| UI | `GET /`, `GET /<file>` | none | a file of `ui/dist` |
| UI | `POST /api/pair` `{code, name}` | none | `{token, device}`, or `403` |
| UI | `GET /api` | yes | the version, the commands it serves (those of `SHELL` only while `remote_shell` is on), each with whether its calls keep their order, `views`, the views port, `max_body_bytes`, the largest body a call may have (8 MB), which the window checks a call against before sending it, `ui`, the fingerprint of the UI's files, or `null` when they have none, and `run`, the name of this run of Swarmed, which a [press](#what-a-device-pressed-is-done-once) names |
| UI | `POST /api/call/<command>` | yes | the command's answer, called by the names and argument names `tauri.ts` sends; `{error}` on failure; `404` for a command it does not serve, in words that say whether it is one of `SHELL` with `remote_shell` off, one done only on the Mac itself, or none. With the headers `Swarmed-Press` and `Swarmed-Run` it is a [press](#what-a-device-pressed-is-done-once), which is done once |
| UI | `POST /api/press` | yes | what came of the press that the same two headers name. It never starts it |
| UI | `GET /api/events` | yes | every session's events as they are published, one JSON object a line (NDJSON), with a ping every 15 seconds; while `remote_shell` is on, also what the terminals print (`terminal`, `claude_terminal`) and what the tasks' browsers and Device panes show (`browser`, `device`), their pictures only to a device that shows that pane |
| views | `GET /<id>` | none | the view, MCP app or check handed out under that id, sandboxed by its policy header; `404` for anything else |

- **Checked first** (`guard.rs`): on every request, the `Host` must be one of the server's own
  addresses (no DNS rebinding), so a MagicDNS name is refused; on the API (`/api` and under it),
  an `Origin`, when sent, must be the server's own, and a `Sec-Fetch-Site`, when sent, must be
  `same-origin` or `none`. The UI's files are not held to those two: they hold nothing of the
  user's, and a pairing link opened from a mail is a navigation from another site, which has to
  reach the pairing screen. On the views port, the `Host` must be one of that port's own
  addresses, a `Sec-Fetch-Dest`, when sent, `iframe`, and a `Sec-Fetch-Site`, when sent,
  `same-site`: the UI's page is the same site at another port. Anything else is refused with
  `403`, before anything of it is acted on. The server sends no CORS headers.
- **The token** goes in the `Authorization` header (`Bearer`), never in a cookie, which every
  port of a host is sent. A missing, unknown or revoked one is refused with `401`. The event
  stream checks its token again as soon as a device is revoked in this process, and at each
  ping for one revoked by another, and ends once it is revoked. Pairing and tokens
  are the core's (`pairing.rs`): a one-time code, and a token kept only as its SHA-256.
- **Commands keep their order** where the app's do: a command the app runs on its main thread
  runs on one thread, one at a time in the order they come, and `http.ts` sends the next only once
  the last has answered. The thread is one for browsers and phones together (`ordered.rs`).
- **Agents' HTML on a port of its own.** `view_put` and `app_put` make the app's call of the core;
  the server then answers with a random 128-bit id in place of the core's (a hash of the view's
  document), kept in memory with the device that asked, the newest 200 of each device, until Swarmed
  quits or the device is revoked. So a frame goes on being served when the server listens anew, as
  after its port changed. The documents behind the ids are the core's: it keeps the newest 200
  views, 64 MB of them at most, and the newest 200 apps, the same one only once, for the window and
  all devices together. `GET /<id>` on the views port serves the document only while that device is
  paired, as `text/html` under its policy (`VIEW_POLICY`, or the app's from `app_policy`) followed
  by `sandbox allow-scripts` and `frame-ancestors` of the UI's origin, and with the origins it may
  connect to in a `Connection-Allowlist`, `()` for none, as on every other answer of that port
  (`views/policy.rs` in the core). `sandbox` in the header gives every document an opaque origin of
  its own, so views and apps need no port each, and none can read another's page or storage. The
  UI's page frames them with `sandbox="allow-scripts"`, as the window does, and its own policy
  allows frames from the views port alone. A link to a place in a view (`#…`) is followed by the
  view's own script: whole, it is a web link to the view's address, which nobody is to be asked to
  open.
- **A paired browser is checked before it shows a view.** Not every browser heeds
  `Connection-Allowlist`, and none says that it does not. So a page asks for its rule as soon as it
  is paired (`view_rule`), and is handed the id of a document of Swarmed's own, the check, which it
  loads in a frame out of sight from the views port, with the headers of a view, but that its policy
  lets it ask its own server. The check finds out whether the list keeps it from that and from
  connecting to anybody, and says so once. The page takes that from the check's own frame alone, and
  asks again with it: one word makes the core say that views are held, and silence or anything else
  that each waits for a press. The check has 10 seconds to load and 3 to speak from then on, so that
  a slow link is not taken for a browser that heeds nothing. A page that lost its link asks once more
  when that is back; one that knows its rule does not, until it is loaded again.
- **Served, served behind `remote_shell`, or not, never forgotten** (`table.rs`). `SERVED` is the
  commands it always serves, to a phone app too, among them those that read what a task or one turn
  changed, as lists of files and their diffs; `SHELL` those served only to a browser, and only while
  `remote_shell` is on too, a shell or a screen of the Mac (the session's terminal, Claude Code
  opened in one, interactive helpers' terminals, the task's browser and its devices); `NOT_SERVED`
  those it never serves, each group with its reason: what cannot be undone (deleting a session,
  removing a task), what would hand out whole files of a worktree or is no part of reading its
  changes (a changed file's picture and preview, a worktree's images, who wrote a line), what opens
  something on the Mac's screen (installing a browser, bringing its window forward) and what is the
  user's alone or widens what agents may do (keys, secrets, sign-ins, MCP servers, settings, the
  sites agents may open and the devices tasks are given, notes, pairing itself). A test reads every
  command `tauri.ts` invokes and fails unless each is in exactly one of the three. Another
  (`tests/alike.rs`) reads the app's `commands.rs` and `generate_handler!`, and fails unless each
  served command takes arguments of the same names and types, makes the same calls of the core and
  runs the same way as the app's command of its name. What a served answer or event would carry of
  what stays on the Mac is blanked on its way out (`kept.rs`): Claude Code's screens, while
  `remote_shell` is off, keep their command and title alone, and environments, always, their
  variables' names alone.
- **`remote_shell` is followed as `remote_access` is.** Each look of `follow_remote` reads both
  from the same settings and hands `remote_shell` to the server listening through a `watch`,
  even when where it listens stays the same, so a change applies within a look (two seconds).
  The server lists, runs and streams by the value it holds at each request, and a change ends
  every event stream open, so that each browser reads again what `GET /api` lists.
- **A picture goes only to the device that shows it** (`watched.rs`). The server notes, per
  paired device, the tasks whose browser or emulator pane it showed: noted as its
  `browser_show` or `device_show` is asked, since the core may publish the first pictures before
  the show answers, kept once it succeeded, and forgotten at its `browser_hide` or
  `device_hide`. A device's event stream carries a frame only for a pane that device noted;
  every other line of the browsers and Device panes goes to every stream.
- **Nothing is cast for nobody** (`watched.rs`). The core casts a pane for as long as it is
  shown, and a closed tab, a dropped link or a window whose shells are no longer served sends
  no hide. So what a device noted is hidden once its last event stream ends, and everything
  noted once `remote_shell` turns off or the server stops. "Last" is decided under the lock a
  new stream is counted under, when the spawned hide runs, so a device that links again at once
  keeps its panes; a pane another device still notes is left shown. A hide that lands after a
  new show heals itself: the core publishes `BrowserEvent::State` with nothing shown, or
  `DeviceEvent::Hidden`, and a pane still on screen shows it again.
- **A picture waits for nothing** (`events.rs`). A browser's or a device's frame is sent only
  when no line waits for the browser before it, and is otherwise dropped, as a newer one
  follows: a slow link never holds the conversation's events behind pictures. Every other line
  is waited for. A lag on the terminals', browsers' or devices' buses loses only output or
  pictures, as in the app, and sends no `lagged` line. The stream looks at a change of
  `remote_shell` before anything else, so no line goes once it has turned off.
- **An open page can tell its host has a newer UI.** `pnpm build` leaves `fingerprint.txt` beside
  the files it builds: a SHA-256 over all their names and contents (`ui/src/fingerprint.ts`). The
  app and the command each embed it with the rest of `ui/dist`, so both say the same value for the
  same files. It is not worked out from what they serve, since Tauri rewrites `index.html` as it
  embeds it. `swarmed-serve` reads it once, as it begins to follow the settings and before it
  listens (`Assets::fingerprint`), and `GET /api` says it as `ui`. Beside it lies `files.txt`, with
  the SHA-256 and the name of each file but `index.html` and these two: by that the phone app
  fetches a UI, and a page inside the app
  [hears of a newer one from the app](#the-page-in-the-app).
- **Compressed when the request takes it** (`compress.rs`, which says the rest). The UI's files
  and the answers to calls go in gzip to a request whose `Accept-Encoding` takes it, unless they
  are small or of a type that is compressed already. A file of the UI is compressed once and kept.
  Never compressed are the event stream, whose lines have to leave at once, the answer to a
  pairing, which holds the token, `GET /api`, a few KB once a link, and the views port.
- **The served page** comes with a policy of its own (`default-src 'self'`, frames only from the
  views port, no forms), and answers to `/api` and the views port are never cached. The server
  logs nothing of what passes through it: no body and no token.

### What a device pressed is done once

A device can lose its link just after it sent something, and cannot tell then whether it was done.
So a call can name the press it is, by a key the device makes up and by the run it is meant for, as
`GET /api` says it in `run`. The same key again starts nothing and gets what came of the first, and
`POST /api/press` asks after it. Once a device was told "not done", the key is void: the press
starts nothing if it arrives after all. What is remembered, for how long and why, is in `presses.rs`
of `swarmed-serve`. The words for it are in `swarmed-protocol` (`press.rs`), the same over HTTP and
over iroh. A call that names no press runs each time it comes.

Swarmed's own page names each call that is one (`isPress` in `ui/src/api/presses.ts`), and asks
after it for a minute once its answer was lost. It never sends one again: what nobody could find
out stays unknown, and is said to be.

## The phone app

The phone app is not released, and its way in is off and shown nowhere until it is turned on by
hand. It is a second way into the same core, beside the server for browsers and independent of it:
`follow_remote` runs both, each with a problem of its own, so that a port another program holds
stops no phone, and an endpoint that cannot open stops no browser.

| Part | Does |
| --- | --- |
| `phone_app.rs` in the core | decides: whether the endpoint is to be open (`Core::phone_endpoint_wanted`), who may call (`Core::phone_caller`), which phone a key is (`Core::phone_app`), and whether a front end shows anything of the app (`Core::phone_app_shown`). Keeps the host key, the paired phones, how each is connected, what its app last said of its version, and the keys of revoked ones, with what the last push to one takes until it has gone. Works out from that which of the two has to be updated (`PhoneAppMark`), anew at each look |
| `phone_pairing.rs` in the core | all of pairing: makes the one-time code and the number, takes what a phone claims, and lets a phone in on the user's yes alone (`Core::phone_pairing_answer`). A front end starts a pairing, looks at how it stands and answers |
| `phone_relays.rs` in the core | which relays phones find this Mac at (`Core::phone_relays`): the user's own list, `remote_relays`, or the default ones. The one place that judges an address |
| `phone_settings.rs` in the core | the phone app as Settings shows it: how it stands (`Core::phone_status`), and the pairing a window has open, which it looks at for the window and tells that window alone about (`Core::phone_pairing_open`) |
| `keep_awake.rs` in the core | keeps the Mac from going to sleep by itself, for the phone app, for as long as Swarmed runs, or while there is work and for an hour after, with macOS's own `caffeinate`: decides whether it is to, and starts and ends that one process. Whether anything works is `inbox.rs`'s to say. `follow_remote` has it look as often as at the ways in (`Core::keep_awake_look`) |
| `phone_push.rs` in the core | tells a phone whose app is closed or locked that sessions wait: decides whether pushes may be sent, what waits, when a phone is told, and what follows from the push service's answer. Holds back what is new while somebody uses the Mac (`phone_push/at_mac.rs`), and tells a phone that was revoked so once (`phone_push/last.rs`). Makes each push whole, with its address, its headers and its encrypted body (`Core::phone_push_next`). Keeps where each phone gets its own, and the key they are signed with |
| `phone_words.rs` in the core | what is said of the phone app, in one wording for the command and Settings |
| `phone_pairing.rs` in the command | `swarmed device pair --app`, the other front end that pairs a phone: shows the code and asks. It is another process than the Swarmed that answers the phone, so the two meet in the store |
| `phone/` in `swarmed-serve` | opens the one iroh endpoint while the core wants it, refuses strangers before there is a connection, carries what a phone that pairs and the core say to each other, keeps the phones that got in, answers what they ask (`phone/requests/`) and cuts off a revoked one |
| `push/` in `swarmed-serve` | sends the pushes: takes each from the core as it is, hands it to Google's push service, and tells the core what that answered |
| `swarmed-protocol` | what the two say to each other, for both sides: the first messages and those of pairing, what a host says to a phone later on, the heads of requests and answers, the lines of events, presses, what a push holds, the code's format and the protocol numbers. Knows nothing of iroh |
| `swarmed-phone` | the phone's side: reaching a host, pairing with it, asking it, hearing its events, making a lost link again, and reading a push. The server's tests dial the real server with it |
| `swarmed-phone-ffi` | puts `swarmed-phone` into the app: the same calls and answers, in the forms that UniFFI can carry to Kotlin. Decides nothing |
| `hosts/` in the app (`phone/android`) | keeps the hosts the phone is paired with, each with a key of its own that the Android Keystore encrypts, and the link to the one that is shown. Goes from one host to another, and forgets one as the user unpairs it, whether that host can be reached or not, or once the host says that the phone is not paired any more (`KeptHosts`) |
| `pairing/` in the app | takes a pairing from the code to the host's name and colour (`Pairer`), beside the screens, which draw it and decide nothing. Google's scanner is behind `CodeScanner` |
| `list/` in the app | the list of hosts, which is the app's own screen: where in it the user is, and what they do there: go to another host, rename one, unpair one (`HostList`), beside the screens that draw it |
| `lock/` in the app | the app's lock: says whether the app is open or locked (`AppLock`), has Android ask who holds the phone, and keeps the app's windows from sight and touch until then |
| `notices/` in the app | has the hosts send notices that the user wants them from (`Registering`), takes what comes through Google's push service (`HearsPushes`) and has Android show it (`ShowsNotices`), and leads from a pressed notice to its session (`LeadsToSession`). While the app is closed or locked it tells a host where its notices go now, if Google changed that (`AddressJob`) |
| `share/` in the app | takes in what other apps share (`ShareReceived`), keeps it encrypted until it is placed or dropped (`Shares`), and draws its images anew for the page that places them (`ImageDraws`) |
| `page/` in the app | what is around [the host's page](#the-page-in-the-app): keeps the page of the shown host, and of the one before it, which waits without a link (`HostPages`), and the files of each host's UI (`PageFiles`), passes on what a page asks of its host (`Bridge`), and decides what the page gets at an address (`Doors.kt`) and where a link leads (`Links.kt`) |

A phone comes over iroh alone and a browser over HTTP alone, so neither can pass as the other. What
the endpoint connects to and listens on, and what iroh does by default that is turned off, is told
to users in [SECURITY.md](../SECURITY.md#the-phone-app-not-released); the reasons are in the module
comments.

### What a phone asks

A phone that is in opens a two-way stream for each request. It writes a head, with the door it asks
at, the method, the path, the length of the body and the press it is, if it is one, and then the
body. The host answers on the same stream, with a head that has HTTP's status and headers. So one
request that is slow or refused holds up no other. There are five doors, each with code of its own:

| Door | Request | Answer |
| --- | --- | --- |
| `file` | `GET /<file>` | a file of `ui/dist`, as over HTTP |
| `view` | `GET /<id>` | the view, MCP app or check handed out to that very phone under that id, with the two headers of the views port, its policy and what it may connect to; `404` for anything else, with `()` for the second |
| `call` | `GET /api`, `POST /api/call/<command>`, `POST /api/press`, `GET /api/events` | what [HTTP answers](#remote-access) at these paths, but for what is told below |
| `leave` | `POST /` | `{}`, once the phone that asks is off the list of paired devices; then its connections end |
| `push` | `GET /`, `POST /`, `POST /end`, `POST /try` | how notices stand for the phone that asks, with the public half of the signing key while they are on; `{}`, once it is kept where the phone gets its pushes; `{}`, once that is forgotten; what came of a sample |

- **Only `call` leads to a command.** The code of `file` and `view` can run none: all it can look a
  path up in is the UI's files, or the documents of that phone. So no path at them can have anything
  done.
- **A phone can take only itself off the list,** at `leave`. Which one goes is said by its key alone,
  and a request that brings anything else, a body or a header, is refused. It leaves no trace, where a
  phone that the user revokes stays known as revoked. The app asks this by itself
  (`Phone::unpair` in `swarmed-phone`), a page in it cannot, and a browser has no such way.
- **What a phone says at `push` is about itself,** by its key alone, and leads to no command. It is
  the app's own to ask: a page in it cannot, and a browser has no such way. The bodies are in
  [`crates/protocol/recorded`](../crates/protocol/recorded/README.md#pushes).
- **Who asks is the phone's key,** which its connection proved, looked up in the store for each
  request: once all of it has come, and right before anything is done or given. There is no token,
  no `Host` and no `/api/pair`. A request with an `Origin`, a `Cookie` or an `Authorization` header
  is refused with `403` at every door.
- **Nothing of `SHELL` is served to a phone,** whatever `remote_shell` says, and its events carry
  nothing of terminals, or of the tasks' browsers and Device panes (`caller.rs`).
- **The page has an address no network knows.** `GET /api` says no views port to a phone (`views` is
  `null`), but `views_address`, the origin its frames come from. That origin and the page's own end
  in `.invalid`, which nobody can register: the app answers them itself, with what it asked over
  iroh (`address.rs` in `swarmed-protocol`). An app from before it showed views answers the page's
  alone, so the page asks by name whether it has one that does (`views` in `AppOffer`), and says in a
  view's place that a newer app is needed.
- **How much a phone may ask for at once, and for how long,** is in `phone/requests/limits.rs`. A
  command, a file, a document and what is asked at `push` each take one of its places. `GET /api`,
  the events and asking after a press take none, so that a phone whose commands all still run can
  tell that its link is good (`room.rs`).

### The page in the app

The app has no screens of its own for sessions. It shows the host's page, the `ui/dist` that a
browser gets too, in an Android WebView. So the phone screens come with the Swarmed on the host, and
a newer one there brings newer screens without a new app.

- **At a start the page that is kept shows as soon as the app is open,** and connects. Without a
  network, or after ten seconds without a link, a screen of the app's own takes its place and says
  what is the case, until a link is up. From then on the page stays, also when the link is lost
  (`Sight`). The app's own screen lies over the page until that says that its screens are drawn.
  Where the page does not come, it says why (`PageOnScreen`).
- **It starts in the user's own look,** before it has heard anything of the host. The page hands the
  app the look that the host said (`ui/src/keptLook.ts`), which keeps it beside the files of that
  host (`KeptLook`) and gives it to the next page with its first word. What the host says since then
  takes its place, part by part. The app has the page's colour around it, behind the system's bars.
- **The files are kept on the phone,** in a folder for each host and version (`PageFiles`). As the
  link comes up, the host says the fingerprint of its UI. A version that is not there yet is
  fetched by its `files.txt`, and each file has to hash to what that says. No hash holds the root
  page, which Tauri rewrites, nor the list itself: so both count only if the host says the same
  fingerprint before and after them (`Fetching.kt`).
- **A page gets the files of one version,** until it loads itself again. A new page gets the newest
  version of which all files are on the phone. Only where there is none yet does it get the one that
  is on its way, each file as it arrives (`HostUi`).
- **A page hears of a newer UI from the app,** once all of that is on the phone, and not from the
  host's `ui`: loading itself again before that would bring the same page back. When it then does
  so, and what holds it back, is as in a browser.
- **What the page asks of the host goes over the bridge,** as messages between the page
  (`ui/src/api/bridge.ts`) and the app (`PageCalls`), which asks the host at the `call` door. The
  app knows the four kinds of request in the table above, and passes on no other (`Wants.kt`). The
  messages, the rules for them and an example of each are in
  [`crates/protocol/recorded`](../crates/protocol/recorded/README.md#the-phone-apps-bridge).
- **What a page pressed outlives it.** The app sees each press through to its end, though the page
  is gone by then, and never sends one twice (`Asks.kt`).
- **An address gets a file of the page's version or nothing** (`doorFor`). A link leads out of the
  app after a touch alone, to a website or a new mail (`leads`). What that means for the user is in
  [SECURITY.md](../SECURITY.md#the-phone-app-not-released).

### What both ways in share

What a browser and a phone are answered from is one (`desk.rs`), made as `follow_remote` begins and
there until Swarmed quits: the UI's files with their fingerprint and compressed copies, the views
and apps handed out, the thread for the commands that keep their order, the lines of the tasks'
hooks, and what was pressed. So a command that is served does the same whichever way it was asked.
How a request comes, who may ask and how the answer goes is each way's own.

## Math in replies

Formulas in agents' replies are drawn by KaTeX, whose script, stylesheet and fonts are bundled
into the app, so the window's policy is unchanged and nothing is fetched. KaTeX runs with
`trust` off: a formula can neither link nor load anything (`\href`, `\includegraphics`, `\html…`
are drawn as text), and its sizes are capped. What it draws is parsed in an inert template and
drawn by React, never set as HTML in the page, and a formula it cannot read is shown as written.
Which delimiters count is decided by one pure function, `marked` in `ui/src/math.ts`, which never
looks inside code.

## Building from source

What it needs, and every command to build, run and check it, is in
[Building, running and checking](development/commands.md).
