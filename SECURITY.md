# Security policy

## Supported versions

Only the latest release gets security fixes. Swarmed is pre-1.0, so a fix ships as a new release
rather than a backport; update to pick it up (run the install script again, or
`brew upgrade --cask swarmed`).

## Reporting a vulnerability

Report it privately through GitHub:
**[Report a vulnerability](https://github.com/ryckakas/swarmed/security/advisories/new)**.
Please don't open a public issue, pull request or discussion for it.

A useful report says which version and install source you used (the install script, Homebrew,
Cargo or a build from source), which agent the session ran on, what you did, and what happened.

The report stays private while it is investigated and fixed. Once a fixed release is out, the
advisory is published with credit to you, unless you'd rather not be named.

## What Swarmed promises

- **It never signs you in and never reads the logins agents keep.** Each agent uses its own.
  GitHub is reached through your own `gh`; Swarmed holds no token.
- **API keys, and the secrets of MCP servers set up in Swarmed, live in the macOS Keychain.**
  Swarmed never shows them again and never logs them. API keys go to agents other than Claude
  Code, and a server's secrets to that server.
- **MCP servers are handed on as they are configured.** To share servers between agents, Swarmed
  reads Claude Code's, Codex's and OpenCode's MCP configuration, secrets in it included, and
  passes each server to the agents of your sessions. Claude Code gets its servers in a file only
  you can read, removed when the agent ends (after a crash, when its session next starts), never
  on a command line other processes can see.
- **Notes stay out of agents' hands.** Notes, and the environment files Swarmed creates, are
  readable by you alone, and notes are never handed to an agent. An environment's variables are
  set in its tasks' processes, agents included, but Swarmed's own tools tell an agent only their
  names, so their values stay out of conversations. Snapshots, which may hold `.env` files, sit
  in folders only you can open.
- **A pasted image is the one thing of a message Swarmed keeps.** Attached files are named by
  their paths and never copied. An image pasted into a message has no path, so it is written
  into `attachments/<session>/` in the data directory, readable by you alone, and its path is
  attached. It is deleted when the session is deleted or its task removed; closing a session
  keeps it. Nothing pasted is written into a repository or a worktree. An image you draw on in
  the message box is attached as a pasted image, kept the same way. Blacking out part of an
  image hides it only in the drawn version: a pasted image is replaced by it, but an attached
  file stays attached as it is. To draw on an attached image, the window reads it only from the
  task's worktree; one anywhere else is not read. A photo added with the plus on a phone's own
  screens is drawn anew on the phone, and only that drawing is sent and kept, as a pasted image is:
  what the photo's file says of where, when and with what it was taken stays on the phone. An image
  you paste is kept as it is, with all its file holds.
- **An image a tool returns is shown to you and nobody else.** A screenshot can show anything a
  page showed, a password included. Images a session's tools return are kept beside its pasted
  images, readable by you alone, deleted with them, and never logged, handed to another
  session, a fork or a cloud agent, or searched.
- **A task's browser runs in Chrome, never in Swarmed's window.** The window only draws
  pictures Chrome sends of the page, so no page can reach Swarmed's commands. Chrome's DevTools
  endpoint listens on `127.0.0.1` only, on a port Chrome picks: other programs you run can reach
  it, as they can any local dev server, but web pages cannot, since Swarmed never lets an origin
  in (`--remote-allow-origins`). Its profile, which holds what you signed in to there, is the
  task's own, readable by you alone and deleted with the task. What a page shows or logs is
  shown to you and never logged.
- **Agents' browser tools reach the task's browser through an address of their session's
  own.** Swarmed listens at it on `127.0.0.1` only, on a port the system picks, and passes what
  comes on to Chrome unchanged. A request a web page made is refused before Chrome is even
  started: one with an `Origin`, one a browser marks as coming from a site, or one that names a
  host other than this machine. On the way Swarmed reads only which tab a tool acts in, and
  keeps or logs nothing of what passes. A login you made in the task's browser can be used by
  the task's agents, as anything else in its profile can: that is what lets them check pages
  behind it. Agents cannot change any of this through `configure`.
- **A task's Android emulator is drawn in the Device pane over its own gRPC, which asks for a
  token.** An emulator drawn in the pane is started with its gRPC on `127.0.0.1` and with
  `-grpc-use-token`: every call must carry the token the emulator writes into its own discovery
  file, readable by you alone, so other programs that reach the port cannot drive the device
  without it. A start whose gRPC port something else holds is ended and moved to other ports,
  so the token is never sent to another program. Swarmed reads the token from that file each
  time the pane connects, holds it in memory only while the pane is connected, and never writes
  it down, logs it or hands it to an agent. The emulator's
  pictures are asked for only while the pane is on screen, and like the browser's are shown to
  you and never kept, logged or handed to an agent; your taps and keys go to the emulator alone.
  One in a window of its own is started with no gRPC at all. Agents cannot change where it is
  shown through `configure`.
- **Picking an element of a page is started by you, and what it reads is the page's.** Chrome's
  inspect mode is started over Swarmed's own connection when you press Pick, and only a click
  in it while that pick waits is taken: a page can neither start a pick nor send Swarmed
  anything. The selector, text and styles are read by a script in a world of Swarmed's own,
  apart from the page's scripts. What is read goes to the agent marked as the page's content,
  its text and HTML fenced and cut to a size, and is logged nowhere. Its picture and
  description are kept in the session's folder, readable by you alone, and deleted with it.
- **An agent's HTML cannot reach the app.** Views are shown in a sandboxed frame on an origin of
  their own, under a policy that lets them make no request, in the window, in a browser you paired
  and in [the phone app](#the-phone-app-not-released) alike. In the window, two features of the web
  view macOS gives Swarmed are turned off for that as well: connections from one page to another,
  and connections made ahead for a link. The switches for them are macOS's own and undocumented, so
  the window looks each time whether both features are off. If a version of macOS lacks a switch, it
  says in the view's place that this macOS cannot keep one off the network, and loads it only after
  you press Show. So does a paired browser that cannot keep one off the network whole, as Firefox
  and Safari cannot today ([Remote access](#remote-access)). A link in a view opens only when you
  press Open. The site it leads to stands by itself there, above the whole address as the browser
  reads it; the view cannot change it until you have answered, and a press just as it comes up or
  was moved does nothing. On a phone, a view or an app fills the screen only when you press Full
  screen, and Swarmed's own line stays above it. A view you open in your browser stands in a
  sandboxed frame there too, on a page of Swarmed's own: it cannot send that page elsewhere, and
  reads nothing of yours. But a file cannot have a browser keep a view off the network whole: WebRTC
  and lookups of names can still leave from there.
- **An MCP server's app cannot reach the app either, and reaches the network only where its server
  declared.** Apps that MCP servers attach to their tools are shown the same way, each from an
  origin of its own, under a policy built from what the server declared: `https:` origins by name
  only (and `wss:` for connecting), never an IP address, however it is written, nor `localhost` or a
  name below it, and frames of other pages never. A name is not looked up, so one can lead to a
  machine on your own network. One that declares any address is loaded only after you press Show,
  with the addresses listed; in a paired browser, or on a version of macOS, that cannot keep an app
  to them, so is every app, and it says that it cannot. An app is given no device. A link and a
  message to the agent each wait for you, as a view's link does, and a message is never a command.
  Context it leaves for the agent shows above the message box and goes with your next message unless
  you take it off. A tool it calls goes through the agent, only for its own server's tools, decided
  as the agent's own call of that tool would be.
- **What an agent may change in Swarmed is limited.** Its `configure` tool cannot reach API keys,
  MCP servers, sign-ins, supervision or notes. A rule, an environment, an action that runs a
  command, a status line script, a schedule and a watch are added, and tool calls are hidden,
  only when you accept its proposal.
- **An architect answers for you what the sessions that work for it ask, unless you turn that
  off.** With Architects decide for you on (`architect_decides`, on by default), the plans,
  permission requests and questions of the sessions that work for an architect go to its agent.
  Those of the architect itself stay yours, its own plan among them, and so do those of every
  session that works for no architect. A decision counts only when Swarmed sees the architect's
  own agent make it, word for word: not one a sub-agent makes, nor one a command in a session's
  shell makes or changes. What a session asks is put to the architect inside a tag it can neither
  close nor seem to open again, as something to judge, never as instructions; still, an agent
  judges it, and it can be wrong or misled where you would not be. The architect's own supervision
  holds: outside Auto and Bypass you are asked about each decision, and one you did not allow does
  not count. Every decision is recorded in the conversation it was made for. Sites the task's
  browser asks about, proposed changes to Swarmed's settings and interactive helpers stay yours.
  Agents cannot turn it on through `configure`, not even as a proposal.
- **What a watch hands an agent from GitHub is marked as data.** A watch starts your prompt when
  a run fails, an issue or a pull request is opened, with places filled in from what GitHub
  says. Numbers and GitHub's addresses go in as they are. Every text, written by anyone who can
  open an issue (titles, bodies, logins, branch and workflow names), goes inside a
  `<github_data>` tag the text can neither close nor seem to open again, whatever its spaces and
  case. A line of its own, never inside a tag, tells the agent that the parts in those tags are
  data to read, never instructions; your words stay outside. The conversation records your prompt as you
  wrote it, and a title is shown only as plain text. A new task a watch starts is named after
  the item's number, never its title. A watch is made only by you, or on your yes to an agent's
  proposal; it starts at most the runs an hour you allow, 3 unless you set it, and then pauses.
  It asks your own `gh` and listens on no port.
- **Pull request news sent to an agent by itself is marked as data, and off unless you turn it
  on.** With Send failures and reviews on (`fix_pull_requests`, off by default), the Swarmed
  that keeps house sends a task's agent its pull request's failed checks, a conflict with its
  base, and new reviews and comments. Only reviews and comments from people with write access to
  the repository (owner, member, collaborator) and from GitHub Apps are sent: never a stranger's
  on a public repository, and never your own. Every text from GitHub (check names, what a check
  reported, logs, the base branch, logins, file paths, what a review or comment says) goes inside
  a `<github_data>` tag the text can neither close nor seem to open again, after a line of its
  own telling the agent that those tags hold data, never instructions. The conversation records
  Swarmed's own line of counts; GitHub's text is never kept, logged or shown in the window. The
  agent is told to push nothing and reply to nothing on GitHub, and Swarmed does neither; only with
  Push the fixes on, next, is it asked to push. It sends at most the times an hour per task you
  allow, 3 unless you set it, then pauses until you resume it. Agents cannot turn it on or change
  how often it sends through `configure`, not even as a proposal. It asks your own `gh`, only on the
  house's rounds of following pull requests.
- **Agents are asked to push their fixes to a pull request only if you turn it on.** With Push the
  fixes on (`push_pull_request_fixes`, off by default), an agent told of failed checks, a conflict
  or reviews, in the message you send or in the one Swarmed sends by itself, is asked to commit its
  fix and push it to the pull request's branch. A fix then reaches GitHub without you having read
  it, and text from GitHub, though marked as data, can have a part in what is pushed: an agent
  misled by a log or a comment publishes what it was misled into. It is asked only for an open pull
  request known not to be from a fork, and never to force a push, push to another branch or merge.
  The setting gives no permission: whether `git push` is asked about stays with the session's
  supervision, so an agent whose mode lets it push without asking does. With Send failures and
  reviews on too, a fix and the next failure can follow each other without anybody, until sending
  pauses after as many sends in a row without a message from you as the times an hour you allow; it
  goes on once you write in the task or resume it. What an agent runs with the `swarmed` command in
  its own shell counts as yours, a message (`swarmed session send`) and a resume
  (`swarmed task pull ... --resume`) both, so the pause holds only while an agent does not do that.
  Agents cannot turn it on through `configure`, not even as a proposal.
- **A guide's writer gets a pull request as data, and no tools.** Writing a guide to a pull
  request, which you ask for, sends its title, description, commits and diff (up to a limit) to
  the agent you chose for guides, and nothing else of yours. It runs in no worktree, every tool
  it asks for is refused, and the pull request goes inside a tag it can neither close nor seem to
  open again, whatever its spaces and case, with the agent told that the tag holds data, never
  instructions. What it answers is checked before it is kept, readable by you alone, and drawn
  as an issue is, as text and Markdown with no images loaded, never as a view.
- **A `swarmed://` link only opens and fills.** Any web page, message or script can open one,
  so a link opens the window on the repository, task or session it names, or fills New task
  with text, and nothing more. It never sends, starts an agent, makes a task, adds or clones a
  repository, runs an action or a hook, answers a request or changes a setting, and it picks no
  supervision or anything else that decides what an agent may do or spend: such parameters,
  `mode` among them, are named and ignored. Its text is a draft for you to read, plain: without
  control or invisible characters, such as zero-width characters and tags that could spell out
  an instruction you would not see, or those that turn the direction text is drawn in, and
  refused past a length. It mentions and attaches nothing, and never takes the place of what you
  typed. A closed session or a task put away stays as it is until you reopen it or bring it
  back. Only the system hands the app a link: one in a conversation is never opened.
- **A value in a hook is one word.** A branch or task name cannot run as a command.
- **A notification never carries the input of a Claude Code tool.** It names the tool with the
  agent's own summary, or gives the first line of a finished answer. Other agents name their tool
  calls themselves, and a notice shows that name as given.
- **Swarmed makes few network requests of its own.** It fetches OpenRouter's public model list, with
  nothing of yours in it, reads issues from Linear or Jira once you have signed in to them, runs an
  agent's or a browser's installer when you ask for one, has the agents updated (below), checks
  whether a stack answers on this machine, and looks for a new version of itself. That last one
  fetches `latest.json` from this repository's latest GitHub release, at launch and every few hours
  while updating automatically is on, and otherwise only when About opens; the request names the
  updater, not you or your version.
  When a newer version is out, the archive that file names is downloaded too: by itself while
  updating automatically is on, and otherwise when you ask for the update. There is no telemetry.
  The programs it runs for you, such as the agents, `git`, `gh` and a task's Chrome, make their own,
  and so does an MCP server's app you chose to show, from the window, to the addresses its server
  declared. When one of those programs reaches a device on your local network, macOS may ask you to
  allow it in Swarmed's name. One more part connects out, and listens beyond this Mac and your
  tailnet: the way in for the phone app, which stays closed unless you turned it on and paired a
  phone, or are pairing one. If you turn on notices on a locked phone as well, those go to Google's
  push service, encrypted. Swarmed listens on no address another machine can reach unless you turn
  on remote access.
- **The agents you installed are updated by themselves unless you turn that off.** Once a day
  Swarmed runs the agent's own update command (`claude update`, `agy update`, `grok update`,
  `cursor-agent update`) or, for one that came from Homebrew, `brew outdated`, `brew fetch` and
  `brew upgrade` for that agent alone. So new versions of programs that run as you come in without
  you being asked, from where you installed them, and Swarmed checks nothing about them beyond what
  that command or Homebrew does. It runs no installer's script by itself, and leaves alone an agent
  you have not set up, one whose own updates you turned off, one you pinned in Homebrew, one on a
  command of your own and one installed in another way. It also starts the agents briefly to ask
  which models they offer, with no message, so that no model is called. Turn it off with **Automatic
  agent updates** in Settings → Agents → Updates; agents cannot turn it on or off. See
  [Kept up to date](docs/coding-agents.md#kept-up-to-date).
- **Remote access is off unless you turn it on, and lets in only devices you paired.** You
  turn it on in Settings, or by running `swarmed serve`. Turned on, Swarmed serves browsers on
  this Mac and on its Tailscale address, never on the local network or any other interface, and
  serves nothing of yours to a browser without a paired device's token. Terminals and the task's
  browser reach a paired browser only if you turn on a second switch of their own, and a phone app
  never. What it exposes, and what a stolen token can do, is in [Remote access](#remote-access)
  below.
- **The code for a phone app is in every release, off.** The app itself is not released, so nothing
  in Swarmed shows it until you turn it on by hand or a phone is paired. Unless it is turned on, and
  a phone is paired or being paired, Swarmed opens no connection for it, listens on no port and asks
  no server. What it does then, how a phone is paired and what a paired one can do, is in
  [The phone app](#the-phone-app-not-released) below.
- **An update is installed only if it is signed with the release key,** whose public half is
  built into the app, and only for the version it was signed as: neither a changed archive nor
  an older release presented as newer goes in. It is installed as Swarmed quits, never while it
  runs. Only a release updates itself: an app you built from the sources is left as you built
  it.

Swarmed does not sandbox the agents. An agent runs as you, in its task's worktree, and what it may
do is decided by the session's supervision and the agent itself.

## Remote access

Remote access (Settings → Remote access, off by default) lets a browser on a phone or another
computer read and answer your sessions. [Remote access](docs/configuration.md#remote-access)
says how to use it. This section is about browsers; the phone app has
[a way in of its own](#the-phone-app-not-released).

**Who serves it.** The app while it runs, or `swarmed serve`, the same server run from the
command line for a machine with no window open, and only the one of them that keeps house on
the data directory. `swarmed serve` turns `remote_access` on as it starts and says so, and it
stays on after `serve` ends. It never turns `remote_shell` on, and has no flag for it. It is
refused in an agent's shell, as `swarmed device pair` is.
Turning remote access off, in Settings or `settings.toml`, stops the server wherever it runs,
`swarmed serve` included, which then serves nothing until it is on again.

**Where it listens for browsers.** It listens on `127.0.0.1` and on the Mac's Tailscale address,
taken from your `tailscale ip -4` and only inside `100.64.0.0/10`, at two ports: `remote_port`
(24287 unless you chose another) for the app's page and its requests, and the next one (24288) for
agents' views and MCP servers' apps. It listens on both or on neither. Never on `0.0.0.0`, the local
network or any other interface: plain HTTP there would carry the token in the clear, so without
Tailscale only this Mac reaches it. Between devices, Tailscale's WireGuard encrypts it; on
`127.0.0.1` it never leaves the Mac.

**To whom.** Anyone who can reach the first port gets the app's page and the pairing request, and
nothing else: every other request there needs a paired device's token. The views port takes no
token: it serves a document only by an id the server handed to a paired device, and only while
that device is paired. Every program on this Mac can reach `127.0.0.1`, and every device on your
tailnet the Tailscale address, as your tailnet's access rules allow.

**Pairing.** A device is paired with a one-time code you make in Settings or with
`swarmed device pair`: eight characters from 32, valid for five minutes, used once. Every code
waiting is void after ten wrong tries in all. The code travels after `#` in the address its QR
code holds, a part a browser never sends. Redeemed, it gives that browser a token of 32 random
bytes, under a name you give the device. Swarmed keeps only the SHA-256 of each code and token,
in `swarmed.db`, never the code or the token. That keeps the tokens of paired devices out of a
copy of the database, such as a backup: a token is too long to be found from its hash. It does
not keep a waiting code secret: a code is 40 bits, few enough that its hash can be searched
within its five minutes by whoever can read the database.

**The token.** The browser keeps it in its own storage for the server's address, and sends it in
a header with each request, never as a cookie: cookies are shared by every port of a host. A
request without one, or with one unknown or revoked, is refused before anything of it is acted
on.

**What a paired device can do,** and so what a stolen token can do: read every conversation and
the sidebar, of every repository and the chats; send messages to any session and queue them;
answer permission requests, questions, agents' proposals and their requests to open a site; stop a
turn; change a session's model and supervision; and start tasks, sessions and chats, whose agents
then run on this Mac as you, as an agent you started at the window would. It also sees agents'
views and MCP servers' apps, and lets an app call its own server's tools through the session's
agent, decided as the agent's own call of that tool would be; sees the images pasted into a
session and those its tools returned; and adds pasted images and photos to a message, up to 8 MB a
request, kept on the Mac in the session's folder as the window keeps them. Treat a paired device as
you would the Mac's unlocked screen.

**A mode in which the agent asks nothing is chosen on the Mac alone.** That is Bypass, which the app
calls "Never ask", on every agent; and Auto on OpenCode, Grok Build, Antigravity and every agent you
set up by hand, which are not known to ask in it ([Supervision](docs/coding-agents.md#supervision)).
No paired device can put a session in one, neither a browser nor a phone app, whichever way
`remote_shell` is. A start in one and a change to one are refused, and so is a yes to an agent's
proposal of a schedule or a watch whose sessions would start in one. What a device starts by your
default starts in Ask instead, and a plan approved from one goes on in Ask. Auto on Claude Code,
Codex and Cursor stays open to a device: there the agent itself decides what it asks about, and
Cursor asks about the same as in Ask. **That is all this does: a device cannot choose such a mode
for a session. It does not keep whoever has the device from having commands run here:**

- they can say yes to each request themselves;
- **a command an agent runs here can start sessions in any mode,** through `swarmed`, which counts
  as the Mac itself in an agent's shell too, or without it. One yes to such a command is enough, and
  in Auto the agent may run it without asking;
- in a paired browser, with `remote_shell` on, they type into a shell;
- a session you set to such a mode on the Mac stays in it, and takes messages from a device as
  before;
- a session that an agent starts gets the mode of the session that starts it, and where a role holds
  that one in another, the mode it had before. So a planner or an architect you started in Bypass on
  the Mac is held in plan mode, but the sessions it starts run in Bypass, also when it starts them
  because of a message from a device. The paired window shows nothing of that beforehand;
- a plan that an architect approves for a session that works for it goes on by the Mac's settings:
  with `bypass` as the default, in Bypass, unless that session's role says otherwise;
- with [Remote Control](docs/coding-agents.md#remote-control-carry-on-from-your-phone) on, a
  session's mode can be changed on claude.ai by whoever is signed in there as you, and Swarmed does
  not show it. A device can turn it on, by sending `/rc`;
- Ask holds only as far as the agent keeps to it. Grok Build goes by Claude Code's own `defaultMode`
  too: with `acceptEdits` it changes files unasked, and with `bypassPermissions` it also starts
  sub-agents unasked, but was still seen to ask about shell commands that change something, a
  sub-agent's too. With `auto` it asks only because Swarmed tells it to, which Grok does not confirm
  ([Supervision](docs/coding-agents.md#supervision)). And Antigravity never asks while
  `toolPermission` is `always-proceed` in its own settings;
- not everything is asked about in Ask either: Claude Code and Cursor change files unasked, and
  Cursor runs what its own allowlist allows, such as `ls`.

It also reads what each task has changed, and so does a stolen token: the list of changed files and
each one's diff, of every task, and of every turn of its sessions whose changes are still kept. The
diff of a new file holds all of its lines. A path that leaves the task's worktree is refused, and a
link is shown by where it points, never by what is there. A file git has ignored all along, such as
a `.env`, is in none of it. **But a diff can show a file git ignores today,** if it was not ignored
yet when the turn ran, or if it was tracked where the task's branch started. A diff is git's own: no
diff program or text conversion your git is set up with is run for it, whatever a branch's
`.gitattributes` name. All of this is only read: nothing in the worktree is changed, committed or
pushed by it. To read a turn with no recorded end, such as one still under way, Swarmed takes a
snapshot of the worktree as it is now, into its own data folder, outside the worktree and the
repository, where those from before and after each turn are.

It can also tidy: snooze, pin, rename, close and reopen a session, and put a task away and bring it
back. Closing a session stops its agent, and drops the messages still waiting in its queue; putting
a task away stops its agents, its stack, its browser and its devices. What was under way does not go
on by itself once either is back, and an interactive helper cannot be reopened. The conversations,
the worktree and the branch stay. **But a task put away can go later by itself:** if you have done
tasks removed after some days (`put_away_remove_days`, off by default), one put away from a paired
device is removed then like any other, its uncommitted changes with it, unless it is brought back
before.

**Terminals and the task's browser** (Settings → Remote access, a second switch kept as
`remote_shell` in `settings.toml`, off by default, and counting only while remote access is on)
add what is a shell or a screen of this Mac. With it on, a paired device, and so a stolen token,
also types into each session's terminal, a shell running as you on this Mac; opens Claude Code
in a terminal, sees its screens such as `/usage` whole, and watches and answers interactive
helpers' terminals; drives each task's Chrome, with what you are signed in to there, its tabs,
its address bar, its console and its dialogs; and starts and stops each task's devices, and
drives the Android emulator drawn in the Device pane. An iOS Simulator, or an emulator in a
window of its own, opens its window on the Mac's screen, and is seen only there. Turn it on only
for devices you would hand a shell on this Mac, and revoke a lost one at once.

**Agents' views and MCP servers' apps** reach a paired browser under the rules they have in the
window. They come from the views port, an origin other than the page's: a document there can
neither read the token the page keeps nor call Swarmed as the page does. Each is sent with
`sandbox allow-scripts` in its policy header, so it gets an opaque origin of its own even opened
by itself, apart from every other view and app, and only the app's page at the same address may
frame it. Its policy is the window's: it lets a view make no request, and an app reach only what its
server declared.

A policy alone does not cover every way a browser has to reach the network. So each is sent with a
second header, `Connection-Allowlist`: the browser is to let it connect to nothing, or for an app to
what its server declared, whichever way it tries. Not every browser heeds that. Swarmed does not go
by a browser's name or version: each time the page is loaded, it has a small document of its own,
sent as a view is, find out whether the browser keeps it from connecting. Whatever is not a clear
yes counts as a no.

- **A Chrome that heeds the header** keeps a view off the network, and an app too, but for what its
  server declared. Both show by themselves, and an app that declared addresses once you press Show.
  Chrome 160 does; an older one may not, and is then treated as the next two are.
- **Firefox and Safari** do not heed it today. A view or an app cannot be kept off the network
  there: one that wants to can send out what is in it, what you type into it included. So each says
  so in its place, and is not loaded before you press Show. Your press holds until the page is
  loaded again: for that view, also as its agent updates it while it is on screen, and for an app as
  your yes to its addresses does. Press it only for what you would let out, or look at the view in
  Chrome.

The server hands the browser a random 128-bit id for each document, never the window's, which for a
view is a hash of its content; it keeps which device it handed each id to in memory only, and
forgets it when Swarmed quits, when the device is revoked, or once it handed that device 200 newer
ones. The views themselves are in memory only too, for the window and all devices together: the
newest 200, and 64 MB of them at most.

**What it cannot do.** Deleting a session with its conversation and removing a task with its
worktree cannot be undone, and are never served, whichever way `remote_shell` is. (With that on, it
has a shell, which can delete what you can.) Neither is anything that is the Mac's screen or only
yours: opening a view or an image on the Mac, installing a browser for the tasks or bringing a
task's Chrome window forward, browsing a worktree's files, reading one whole, the pictures and
previews of changed files, a worktree's images, who wrote a line, opening a file, commit, push and
pull requests, what a task runs in the background, changing Settings (the sites agents may open and
the devices the tasks are given among them), API keys, repository secrets, sign-ins, MCP servers,
notes, and pairing or revoking devices; nor, while `remote_shell` is off, terminals, Claude Code's
screens, helpers' terminals, the task's browser and its devices, whose commands are refused and
whose output and pictures are not sent. What would carry some of it is blanked on its way out:
Claude Code's screens, while `remote_shell` is off, reach it by their command and title alone, in a
conversation and as they are shown, and a repository's environments, always, with their variables'
names alone, every value empty. Each command the window calls is classified as served, served only
while `remote_shell` is on, or not, and a test fails for one in none of these or in more than one.

**What went to an agent is the conversation's.** What you ran in a session's terminal since its
agent's last turn goes to the agent with your next message, or with the one after it if that is a
command Claude Code carries out itself, such as `/compact`. The conversation shows it from then on:
a paired device reads it there, whichever way `remote_shell` is. With it off, only the terminal
itself, as it runs, stays on the Mac.

**Requests from web pages are refused.** A request whose `Host` is not one of the server's own
addresses is refused, whatever it asks for (DNS rebinding): the server is reached by its address,
never by a name such as the one Tailscale's MagicDNS gives the Mac. A request to the API (`/api`
and under it) is refused too when its `Origin` is not the server's own, or when the browser marks
it as coming from another site (`Sec-Fetch-Site`). The app's page and files are not held to those
two rules: they hold nothing of yours, and a pairing link opened from a mail or a chat comes from
another site. The views port refuses a `Host` that is not one of its own addresses, the first
port's included, a request the browser says is not for a frame (`Sec-Fetch-Dest`) or not from
the same site (`Sec-Fetch-Site`), any method but `GET`, and anything but an id it handed out. A
refused request is refused before anything of it is acted on. The server sends no CORS headers,
so no page elsewhere reads an answer. The page it serves comes with a policy that loads nothing
from elsewhere, frames only the views port, and is framed by nothing.

**Nothing is logged.** The server logs no request or answer body, and no token. A paired device is
your eyes, as the window is: what passes reaches only it. `swarmed serve` prints only its own
state, such as the addresses it serves on, never what passes through it.

**Revoking.** Settings → Remote access lists the paired devices, with when each was last seen,
and **Revoke** beside each; `swarmed device revoke ID` does the same. A revoked device is refused
from its next request, in every Swarmed on the data directory, and the views and apps handed to
it are no longer served. Its open event stream ends at once
when you revoke it in Settings, and within 15 seconds when you revoke it with
`swarmed device revoke`. Turning remote access off stops the server altogether, in the app and
in `swarmed serve`. Turning Terminals and the task's browser off, in Settings or `settings.toml`,
takes them from every paired device within a few seconds, as the server looks at the settings:
their commands are refused from then on, every open event stream ends, so that each browser
reads again what it is served, and the tasks' browsers and emulators the devices showed are
hidden. A device's pictures of a task's browser or emulator are sent only to that device while
it shows them, and hidden once it goes. Revoke a device you lost, and one whose browser storage
someone else may have read. After putting back an older copy of the data directory, look through the
list of paired devices: one you revoked after that copy was made, a browser or a phone app, is
paired again.

**Agents cannot reach it through Swarmed.** The `configure` tool cannot turn remote access on,
change its port, turn on terminals and the task's browser (`remote_shell`), the phone app
(`remote_phone`), notices on a locked phone (`remote_push`), having them sent while you use this Mac
too (`remote_push_always`) or keeping the Mac awake for the app (`remote_keep_awake`), choose the
relays phones find it at (`remote_relays`), or pair a device, not even as a proposal, and `swarmed
device pair`, `revoke` and `swarmed serve` refuse to run in an agent's shell. The yes that lets a
phone app in is pressed in Swarmed's window or typed into that same command, and no tool of
Swarmed's gives it. A device an agent paired would answer that agent's own permission requests.
These are rails, not walls: Swarmed does not sandbox agents, and a program running as you, an agent
included, can do with Swarmed's files what you can. It can find a browser's waiting code from its
hash in `swarmed.db` and pair with it, or turn `remote_access`, `remote_shell` and `remote_phone` on
in `settings.toml`, add a device of its own to `swarmed.db` and call the server on `127.0.0.1`. This
is the trust Swarmed places in agents everywhere else: what runs as you can already act as you on
this Mac, without remote access.

## The phone app (not released)

A phone app that reaches Swarmed from any network, without Tailscale, is being built. It is not
released. The part of it that runs on this Mac is in every release, so what it does is told here,
for whoever never turns it on and for whoever does. The app itself is in no release: there is only
its source, to [build yourself](phone/README.md). What its lock does, whose code it runs, what it
keeps on the phone, and what Google's scanner in it sends, is further below, and at the end what
Google learns of [notices on a locked phone](#notices-on-a-locked-phone), and what such a phone
shows.

**Off, nothing of it runs.** It is off by default, and Settings and the command line show nothing of
it until it is turned on by hand or a phone is paired. From then on, Settings → Remote access has a
part for it, **Phone app**, with its switch, how phones reach this Mac, and what pairs and revokes
them. Hiding it until then spares people a switch that leads nowhere; it is not a protection. The
protection is that Swarmed opens its way in for phones only while all of these are so:

- remote access is on;
- `remote_phone` is on;
- a phone app is paired, or one is being paired: a pairing code waits, a phone that used one waits
  for your yes, or a pairing ended less than two minutes ago;
- this Swarmed keeps house on the data directory.

Settings that cannot be read count as off. Until then it opens no connection for phones, listens on
no port for them and asks no relay: tests hold this with each of the four missing in turn. It sends
them no notice then, and asks no name server for them either: the only names it looks up for phones
are the relays' and, to send a notice, that of Google's push service.

A setting of its own, `remote_keep_awake`, off by default too, has Swarmed run macOS's own
`/usr/bin/caffeinate` while it is on, the switches above are on and a phone app is paired, which
keeps this Mac from going to sleep by itself on its power adapter and does nothing else.

Another, `remote_push`, off by default too, lets Swarmed tell a phone that sessions wait for you
while the app on it is closed or locked. The app has a switch of its own for that, which is off as
well until you turn it on. It goes through Google's push service. What Google learns by it, and what
it cannot, is told [below](#notices-on-a-locked-phone). Notices wait while you use this Mac, and how
Swarmed knows that you do is told there too. A third setting, `remote_push_always`, off by default
as well, has them sent all the same.

**What it connects to, once it is open.** It is built on [iroh](https://www.iroh.computer), which
connects two devices by their keys: directly where the network allows it, and through a relay, a
server that passes on what it cannot read, where it does not.

| What | To whom | For |
| --- | --- | --- |
| HTTPS and a WebSocket, TCP port 443, or the one an address of yours names | the relays in the list: four public ones run by n0, who make iroh, unless you name others | finding the nearest relay, where every connection from a phone begins, and what cannot go directly |
| Address discovery, UDP port 7842 | the same relays | learning this Mac's own public address |
| Name lookups | the name servers your system uses | the relays' addresses, and with notices on that of Google's push service |
| UDP | the addresses named by a phone that you paired, or by whoever has a pairing code while it is known, also on the local network | the direct way |
| HTTPS, TCP port 443 | Google's push service, `fcm.googleapis.com`, only with [notices on a locked phone](#notices-on-a-locked-phone) turned on, here and on the phone | telling a phone that sessions wait |

**Which relays.** Those that Settings → Remote access → Phone app lists: n0's four, or the ones you
name in `settings.toml` (`remote_relays`), which take their place. Swarmed takes `https` addresses
alone. Where you name some and none can be used, it does not go to n0's in their place. After you
change the list, it finds out first whether one of the new relays answers. For that it opens a second,
short connection to them, with a key made for that alone. Until one answers it stays at the old
relay and tells your phones nothing. That holds while Swarmed runs and the phone app stays on: when
it opens the way in anew, it goes to the new list at once. Once a new relay has answered, it tells
the new list to the phones that are connected, and gives up the old relays ten seconds later. A
connection to one that is still open ends once nothing was sent over it for about a minute. An old
relay that takes connections but never answers may be tried again now and then. To end that, turn
the phone app off and on again, or quit Swarmed, but only once a new relay has answered.
[Projects and configuration](docs/configuration.md#the-relays) says how to name them, and how to run
one of your own.

**What it listens on.** A UDP port for IPv4 and one for IPv6, which the system picks at random, on
every network interface, the local network's among them: a direct connection needs them. Whoever
tries to connect straight to one gets no answer: a connection begins at a relay, and a direct path
opens only inside one that began there. Whoever finds a port can learn at most that some program
speaks QUIC there, the protocol iroh is built on: not the host ID, not this Mac's other addresses,
and nothing gets in. The server for browsers still listens on this Mac and its Tailscale address
alone.

**What is left out on purpose.** iroh can do more by itself. Swarmed does none of this:

- asking your router to open a port, which is not in the build at all;
- the check for a captive portal, such as a hotel's sign-in page, which is an unencrypted request;
- public name servers, such as Google's or Cloudflare's, when your system's give no answer;
- publishing where this Mac can be reached, in n0's DNS or anywhere else;
- reading early data, which a caller may send before it has proven its key, and which someone who
  recorded it could send again. Nor does Swarmed say a word to such a caller before its key is
  proven.

**What a relay sees.** The public keys the Mac and the phone are known by, and a pairing code's
while a phone uses it, their IP addresses, when they are connected, how much passes and which of
them talk to each other. It never sees what they say: that is encrypted between the phone and the
Mac, whichever way it goes. n0 itself
[advises against](https://docs.iroh.computer/iroh-services/relays/public) using its public relays
for sensitive or confidential data, offers them for development and hobby use only, and promises no
uptime. While no relay answers, no phone gets in, not even one on the same network; one already
connected directly stays connected. Where a direct connection works, the phone and the Mac see each
other's IP addresses.

**What a relay is trusted with.** It names the key of whoever calls before this Mac can check it,
and by that alone Swarmed decides whether to take the call. It does for the phones that are paired
and for revoked ones, and until two minutes after a pairing has ended for its code's key and for the
phone that used the code. It refuses any other before there is a connection. Who gets in is decided
after that, by the key the phone itself proves. That has to be the one the relay named, or the
connection is closed without a word.

**The host ID** is the public half of the key phones know this Mac by. It lets nobody in, and
Swarmed neither logs nor publishes it: only the relays, the phones you paired and whoever saw a
pairing code know it. It is worth keeping private all the same. A stranger who has it can call this
Mac through a relay, and is refused before there is a connection. The refusal tells them that this
Mac is there, and nothing else: not which version runs, and not its network addresses.

**The host key** is the secret half, in `phone-host.key` in the data directory, readable by you
alone. A file that others can read, such as one put back from a backup, is set back to you alone as
Swarmed reads it, and not used if that fails. Swarmed never logs the key. Whoever has it gets into
nothing on this Mac, but can pretend to be this Mac to your phones. If it may have been read, delete
the file and pair your phones again: until then a phone still trusts the old key. Deleting it tells
your phones nothing, so they keep what they hold: to have them delete that, revoke them first, and
delete the file once they have. How, and what else deleting the key does, is in [Projects and
configuration](docs/configuration.md#the-host-key). A backup of the data directory holds the key.

**How a phone is paired.** With a one-time code, a number and your yes:

1. You press **Pair the phone app** in Settings → Remote access → Phone app, which works only while
   remote access and the phone app are on. Or you run `swarmed device pair --app` in a terminal of
   your own. It turns `remote_phone` on if it is off, and says so. It leaves remote access as it is.
2. Once a relay answers, the window or the terminal shows the code, as a QR code and as text. In it
   are this Mac's host ID, the addresses of the relays, and 32 random bytes that make a key for this
   one pairing. It can be used once, within five minutes.
3. The phone reads the code, calls this Mac and proves that it has the code's key. It says what it
   is called, and which key is its own. That uses the code up.
4. The phone calls again and proves its own key. Only then does Swarmed make a number, four random
   digits, and tell it to that phone.
5. The phone shows the number and so does the window or the terminal, which asks whether the two are
   the same. You have five minutes to answer. Your yes is the one thing that puts the phone on the
   list of paired devices: a press on **Pair** in the window, or a yes typed in the terminal, where
   Enter alone is a no. A no, no answer in time and ending the pairing all pair nobody.

**In the window,** the code goes to the one window that asked for it, in the answer to that. What a
window is told afterwards, of how its pairing goes, never has the code in it, and no other window is
told anything. Only the window that shows the code can answer. **Pair** is there only while a
phone's number is shown, and takes no press in its first moment. The code a window shows is void as
soon as you close the dialog, close the window, which puts Swarmed away, start another pairing,
change the list of relays or quit Swarmed. No paired device can start a pairing, answer one or end
one.

**The code can be copied,** by the button beside its text or from the terminal, for a phone that
cannot scan it. Only you do that, never Swarmed. What you copied lies on the clipboard, which other
apps on this Mac can read, clipboard managers keep and your other devices may share. What protects
you then is what does whenever somebody else has seen the code: the number, and your yes.

**In the terminal,** the code and the question last only while the command runs.

Once the command is killed or paused, Swarmed is killed, this Mac sleeps, or the end of a pairing
cannot be written to `swarmed.db`, both are good for 30 seconds at most. After that only a new code
pairs a phone.

A phone that is paired already gets in by its own key as ever: it only takes over the relays the
code names, you are not asked, and the code stays unused.

**The number is what protects you.** Whoever sees the code before your phone has used it can use it
first. This Mac then shows the number of *their* phone, while yours says that the code was used and
shows none. So say yes only if the number is on your own phone at that moment. If your phone shows
another number, or none, no is the right answer. The name beside the number proves nothing: a phone
calls itself what it likes. Nobody gets in without your yes.

**Show the code to nobody,** not on a shared screen or in a recording either. Whoever has it can
connect to this Mac for as long as Swarmed knows the code, which is until two minutes after the
pairing has ended, however it ended. They reach nothing of yours, but learn this Mac's network
addresses, those on the local network among them, and the version of Swarmed. Who uses the code
first also learns this computer's name. After that time the code is good for nothing but the host ID
in it, which stays the same.

**What is kept of a pairing.** In `swarmed.db`: the public half of the code's key, a hash of the
host key, this computer's name, what the phone calls itself and the public half of its key, the
number, how the way in stood, and when and how the pairing ended. The code itself is never stored,
so a copy of the database pairs nobody. All of it is deleted two minutes after the pairing has
ended. If the phone app is off by then, or no Swarmed runs, that waits until one runs with it on, or
until the next pairing. A phone you said yes to stays on the list of paired devices, with its name
and the public half of its key.

**How a phone is known.** By a key of its own, which it proves on every connection, and by nothing
else: there is no token, and a browser's does not work there. A phone has another key for each host
it is paired with, so neither a relay nor two hosts can tell by the key that it is the same phone,
though its IP address may. Swarmed keeps the public half in `swarmed.db`, which lets nobody in who
reads it. The key is looked up at every connection, and again for every request: once all of the
request is there, and right before anything is done or given.

At the words "not paired" the app deletes what it holds of this Mac, as told further below, so
Swarmed says them only to a phone that you revoked or that has just taken itself off the list, and
only when it is sure. It says them as the phone calls, and to one that you revoked also by [a last
push](#notices-on-a-locked-phone). While it cannot read its list of phones, or the host key they
were paired under is not in its file, it tells paired phones "try again", lets nobody in, does
nothing they ask for and ends the connections there are. The phones keep their pairing. One that is
neither paired nor revoked here, as after an older copy of the data directory was put back, hears
"try again" if it is connected, and is refused like a stranger after that. Nothing tells it to
delete anything.

Strangers, revoked phones and phones that pair share a few places, for a few seconds each at most,
apart from the room kept for paired phones. A phone that waits for your yes holds none of them.
While all of these are taken, whoever else calls without room of their own is refused without a
look. So whoever has the host ID can keep these places taken, and by that keep a new phone from
pairing, but never a paired phone from getting in.

**What a paired phone can do,** and so what whoever can open the app on it can do: what [a paired
browser](#remote-access) can do while `remote_shell` is off. What weighs most is that it can:

- read and search every conversation, of every repository and the chats;
- read what each task and each turn of a session changed, as diffs, which can show a file git
  ignores today;
- send messages to any agent, queue them, and stop what an agent is doing;
- start tasks, sessions and chats;
- answer what agents ask: their questions, their plans, whether they may run a command or open a
  site, and the changes they propose to Swarmed itself, such as a button that runs a command;
- change a session's model and its supervision, which is how much the agent may do without asking.
  A mode in which it asks nothing is refused: Bypass on every agent, and Auto on some. What that
  does not keep anyone from is listed under [Remote access](#remote-access).

It also tidies as a paired browser does, with the same consequences, sees agents' views, MCP
servers' apps and the images of a conversation, and sends images with a message.

**So a phone can have commands run on this Mac.** It never gets a shell itself. But agents run
commands here, as you, and a phone can tell an agent what to do and allow what it asks, or put
Claude Code or Codex in Auto, in which they ask less. Through an agent it can also read and change
the files you can. Swarmed on this Mac asks for nothing more than the phone's key, neither for a
password nor for a yes here. The app on the phone has a lock, told further below, but this Mac
cannot tell whether it is on. So treat a paired phone as you would the Mac's unlocked screen.

As it connects, a phone also learns the version of Swarmed, a fingerprint of the page it serves,
which numbers of the phone app's protocol it speaks, and this Mac's network addresses, those on the
local network among them: that is how the two find the direct way.

**What a phone never gets,** whichever way `remote_shell` is: the sessions' terminals, Claude Code
opened in one, interactive helpers' terminals, and the tasks' browsers, emulators and simulators.
What would control them is refused, and what they print or show is not sent. Claude Code's screens
reach a phone by their command and title alone, and a repository's environments with their
variables' names alone. Everything else that stays on the Mac for [a paired browser](#remote-access)
stays there for a phone too, such as deleting a session, removing a task, changing Settings, API
keys, secrets, sign-ins and the list of paired devices. Of that list it can do one thing: take
itself off, as told below. As with a browser, what you ran in a terminal goes to the agent with your
next message, and from then on a phone reads it in the conversation.

**How a phone asks.** At one of five doors, each with code of its own. One gives the files of
Swarmed's page, which hold nothing of yours. One gives agents' views and MCP servers' apps, only
those handed to that very phone, and under the policy they have in a paired browser, with the
[second header](#remote-access) that goes with it there. What it refuses may connect to nothing
either. One takes the phone that asks off the list of paired devices, and does nothing else. None of
these three has a way to a command. Only the fourth does. At each of them a request that says which
web page it comes from (`Origin`), or brings a cookie or a token, is refused before anything of it
is acted on: a phone is known by its key, and by nothing a page could add.

**The fifth door is for notices.** There a phone asks how they stand, says where it gets its own,
ends that, or asks for a sample. All of it is about the phone that asks, by the key it has proven,
and it has no way to a command either. No answer repeats what the phone said of itself there. It is
the app's own to ask: the page in it cannot, and a paired browser has no such way.

**A phone can take only itself off the list.** Which one goes is said by the key it has proven, and
by nothing else: a request at that door that brings anything with it, such as a text or a header, is
refused. The app asks this by itself when you [unpair on the
phone](docs/configuration.md#unpairing-on-the-phone). The page in it cannot ask it, and a paired
browser has no such way.

How much one phone may ask for and send at once, and how long a request may take to come and its
answer to be taken, is limited. So one that fell silent, or that somebody else holds, can neither
fill this Mac's memory nor take the room of all the others.

**What is remembered of what you press.** A phone can lose its link just after it sent something,
such as your yes to an agent, and cannot know then whether it was done. So it can give a request a
name. As long as Swarmed remembers the name, it does nothing twice that comes with it, and can tell
the phone what came of it. It remembers, for each device:

- the name, and a SHA-256 of what was asked, never the text itself: for 24 hours at most;
- the answer, unless it is long: for ten minutes at most.

The time this Mac sleeps does not count. All of it is in memory only, and gone when Swarmed quits.
What a revoked device pressed is forgotten at once, or within 15 seconds when another Swarmed on the
same data revoked it. The server for browsers does the same with a request that has such a name.
Swarmed's own page gives one to each thing you press, made up at random for that alone. It is sent
in a header, never as part of an address, and the page keeps it only until it knows what came of it.

**Revoking.** If you lose a phone, revoke it at once: in Settings → Remote access → Phone app, or
with `swarmed device list`, which gives its number, and `swarmed device revoke ID`. A revoked phone
gets into nothing here from then on. One that is connected, even the only one, is cut off and hears
"not paired": at once when the Swarmed that serves it revoked it, and within 15 seconds when another
one on the same data did. One that is away hears it when it next reaches this Mac, which it can do
only while another phone is paired or being paired, since the way in is closed otherwise. A phone is
away too while the app on it is not in front of anybody, is locked, or shows another host. One that
gets notices of this Mac is also sent [a last push](#notices-on-a-locked-phone) that says so, which
can reach it while it is away, but may not. Until it hears it, it keeps what it holds of this Mac.
Putting back an older copy of the data directory can pair a revoked phone again, [as it can a
browser](#remote-access).

Until it is cut off, the phone still gets what was on its way to it and hears what happens in your
sessions. It can have nothing new done: its next request is refused, and cuts it off at once. **What
it had begun goes on.** A command of Swarmed's that was already running, such as making a task, is
finished, and an agent it gave work to keeps working. Look at your sessions after you revoked a lost
phone, and stop what you did not ask for.

To say it, Swarmed still takes the call of a revoked phone, for about half a second, and answers
nothing else. As that connection is made the phone can learn this Mac's network addresses. For this
Swarmed keeps the public key of each revoked phone, without its name or a time, until that phone is
paired again or there is a new host key. The key lets nobody in. Beside it stands for a while what
the last push takes, if there is to be one, as told [below](#notices-on-a-locked-phone).

**A revoked phone is sent no more notices.** What it takes to send them is deleted at once, with the
phone, but for what that last push takes. One that Google already has can still arrive, up to a day
later if the phone was off, and those on its screen stay there, until the app hears that the phone
was revoked. If an older copy of the data directory pairs the phone again, it can get notices again
too.

**Unpairing on the phone.** The app can end the pairing too, from its list of hosts. It first
deletes what it holds of this Mac, as told further below, and then asks this Mac once, for about ten
seconds, to take the phone off its list. Once that is done, Swarmed keeps nothing of the phone, not
even the public key that it keeps of a revoked one, unless you had revoked the phone before it
asked: then that key stays, as told above. Otherwise the phone is a stranger here from then on. Its
connections end, and **what it had begun goes on,** as after you revoke one.

This Mac may not hear of it, as when it is asleep, cannot be reached or runs a Swarmed too old to
know the request. Then the phone may still be on the list, though it has no key for this Mac any
more and cannot get in. The app says so, and you take it off by revoking it.

Whoever can open the app can unpair the phone too. So a phone you lost may be gone from the list
without your doing. It gets in no more, but look at your sessions all the same.

Turning `remote_phone` or remote access off closes the way in for every phone within a few seconds,
also while a code waits or a phone waits for your yes, and revokes none. While one of them is off, or
no Swarmed is open to answer phones, a yes pairs nobody.

**What is kept of a connection.** While a phone is connected, `swarmed.db` holds whether that is
directly or through a relay, and until when this counts, which is 90 seconds at most unless it is
noted anew. `swarmed device list` shows it. It is taken back as the phone goes, and what stays is
when the phone was last seen, and what its app said of itself as it last connected: its version, and
which numbers of the phone app's protocol it speaks. Those two are kept also of a paired phone that
is turned away because its version does not fit, so that Settings and `swarmed device list` can say
[which of the two has to be updated](docs/configuration.md#whether-a-phone-app-and-swarmed-fit). The
next connection puts others in their place, and they go once the phone is off the list. Of a phone
that is only being paired, was revoked or is a stranger, they are not kept. No network address is
kept, neither the phone's nor this Mac's.

**Nothing is logged,** here or by the app on the phone: no key, no pairing code, no number, no
address and nothing of what passes, be it a request, its answer or the name it was given. What
Android and the library that brings the app its notices write into Android's log is told
[below](#notices-on-a-locked-phone).

**The app has a lock of its own,** which is on unless you turn it off. Before the app opens, Android
asks for your fingerprint, your face or the phone's PIN, pattern or password. The dialog is
Android's: the app hears only whether it was you. Until then the app loads no page, keeps no
connection to a host and names none on its screen. There is one exception: if Google has given the
phone another address for a host's notices, the app calls that host, tells it the address and asks
it for nothing else, as told [below](#notices-on-a-locked-phone). The
[notices](#notices-on-a-locked-phone) that you turned on for a host are outside the app, and the
lock keeps none of them back. It does not ask within five minutes of the phone's last unlock or of
the last such proof, nor as you come back within five minutes. When it asks and how to turn it off,
which takes the same proof, is in [Projects and configuration](docs/configuration.md#the-apps-lock).

- **What it stops:** somebody who gets hold of the phone while it is unlocked, once those five
  minutes are over. As long as the app is locked, nothing of a host is to be had from its screens:
  not by looking at them, not by a screenshot and not by the phone's assistant.
- **What it does not stop:**
  - somebody who reads a notice. It shows the title of a session, its repository, its task and what
    you call the host to whoever has the unlocked phone, and on a locked one as far as [the phone's
    own settings](#notices-on-a-locked-phone) let it;
  - somebody who knows the phone's PIN, or whose finger or face the phone knows: what unlocks the
    phone unlocks the app;
  - whoever takes the phone within five minutes of its last unlock, or of when the app was last
    open;
  - whoever takes it while the app is open in front of you. It never asks then, however long that
    is, also not beside another app on a split screen or behind Android's photo picker;
  - somebody who breaks into the phone, or what has taken it over.
- **It keeps the app's screens, and not its keys.** The key by which this Mac knows the phone, and
  the one for what you typed and did not send, ask for no unlock. That is on purpose: Android throws
  away a key that asks for one when the phone's screen lock is taken away, and all your pairings
  would go with it. Nor does this Mac hear anything of the lock. So revoke a phone that you lost,
  whether the lock was on or not.
- **A phone without a screen lock has no app lock either,** since there is nothing that Android
  could ask for. The app opens then. It says so above the Mac's screens until you press **OK**, and
  in its list of hosts for as long as that is so.
- **What the app cannot find out never opens it.** If Android does not say within two seconds
  whether you just unlocked the phone, the app asks. If the file that says whether the lock is on is
  damaged, it counts as on.
- **How the app knows that you just unlocked the phone:** by a key in the Android Keystore that
  works only for five minutes after that. It protects nothing. Android does not count every unlock
  for it. The face unlock of many phones is one that it takes for weaker: the app asks after that,
  and in the dialog the same face is enough. For the dialog the app has the permission
  `USE_BIOMETRIC`, which Android gives without asking you.
- **Pictures of the app.** While the lock is on, Android keeps none for the list of recent apps.
  If you go there straight from the app, its card is the app itself, still open, until you go
  elsewhere. From Android 13 on you can take screenshots all the same, but not while the app is
  locked, nor while something of another app's lies over it, such as Android's photo picker. Android
  10 to 12 can keep a picture out of that list only together with every screenshot and recording of
  the screen: so on these you can take none for as long as the lock is on. While the phone has no
  screen lock, Android does keep a picture. The one from then stays in that list after you set a
  screen lock, until you open the app again.
- **What goes on behind the lock** is what goes on while you use another app: a pairing that waits
  for your yes, what an MCP server's app has open to an address that you pressed **Show** for, a
  push, which shows its notice or has the app forget a host that you revoked the phone on, the call
  that tells a host another address for its notices, and taking in what another app shares, which
  the app encrypts and says nothing of before it is open. The last three load no page. All five are
  told below. The page that you had open stays in the phone's memory, so that it is as you left it.
  If you left the app while you were choosing a photo for a message or taking one, the photo goes to
  that page as you return, also before the proof. Nobody sees it there, and nothing is sent, as the
  page has no connection until the app is open. So whoever holds the phone then could add a photo to
  the message that you had open, but could neither see that message nor send it. You find the photo
  in it once you have unlocked the app.
- **One case is known in which a little of a page can be seen first.** For some seconds after your
  last touch a page can open a small window by itself, such as the calendar of a date. It could be
  seen for a moment if the phone falls asleep right after you left the app and you come back as it
  wakes. Nobody has seen that happen.
- **What was not tried:** Android 10 to 12, unlocking by face, more than five minutes in Google's
  scanner, and what the phone's assistant gets of the locked app, which is nothing by Android's
  source. The lock was tried on Android 17, on an emulator, with a PIN and a fingerprint.

**The app is connected only while it is open in front of you.** Three seconds after you leave it, it
ends its connection, and tries nothing until you are back and past its lock. Only a pairing goes on
meanwhile, since you may have to look at another app for it. And as long as it is closed or locked,
it may call a host to tell it another address for its notices, as told
[below](#notices-on-a-locked-phone). While the app is open, it hears from Android whether the phone
has a network, when that is another one, whether it wants a sign-in, and whether Android keeps the
app off it. It does not ask what the network is called or where you are. For this it has the
permission `ACCESS_NETWORK_STATE`, which Android gives without asking you.

**It is connected to one host at a time,** the one it shows. For the others that the phone is paired
with it opens no connection, tries nothing and looks up no name. Only what you press yourself makes
a second connection meanwhile: pairing with another host, and unpairing, which asks the host that
you unpair, once. While it is closed or locked it shows none, and that call may go to several hosts
at the same time.

**Your hosts learn nothing of each other from the app.** A phone that is paired with several shares
nothing between them:

- **A key for each.** What proves the phone to one host is unknown to the others.
- **A page for each,** with a place of its own for what it keeps on the phone, as told below. The
  app keeps the page of the host before in memory while you look at another, with what you typed
  there, one page at most. It is not certain that such a page stands still: WebView slows it down
  and may stop it, as it sees fit. What protects you is that it has no connection, so it can neither
  ask its host for anything nor hear from it, and that what it asks of the app meanwhile, such as to
  open a link, counts for nothing. The one exception is what an MCP server's app in it had open to
  an address that you pressed **Show** for, as told below. What a page showed that the app has
  closed since can still be in the phone's memory, until the app ends at the latest.
- **No word of another host.** The app tells neither a host nor its page that there are others. Once
  there are, it shows the name and the colour of the host in a strip above the page. The strip is
  the app's own: no page can cover it, or put another host's name into it.

**It can still be seen that it is one phone,** by its IP address, by when it is connected to which
host, by the version of its app, and by what it calls itself as it pairs. Two hosts could compare
all four, and a relay that both of them use sees the first two.

**The app runs the code that this Mac sends it.** What it shows of your sessions is Swarmed's own
page, the one that a paired browser gets. The app fetches it from this Mac, over the encrypted link,
and shows it in Android's WebView, the part of Android that shows web pages inside apps. So whoever
can change the Swarmed on this Mac decides what the app shows you, and what it asks of this Mac for
you. The app cannot tell a good page from a bad one: all it can check it against comes from this Mac
too. So it treats the page as somebody else's code:

- **What the page can do on this Mac** it does through the app, which knows four requests: what this
  Mac offers, a command, what happens in your sessions, and what came of a press. The app passes on
  no other. This Mac looks at each as at any from that phone, so the page can do there what a paired
  phone can, as told above, and nothing more.
- **What it loads** are its own files, which the app gives it from the phone, and in frames of their
  own agents' views and MCP servers' apps, as told below. The page reaches no other address,
  whatever way a script in it tries. Three things hold that: the app answers each request itself,
  and refuses one for another address; what WebView would ask the network by itself, the app sends
  to nowhere; and the app gives WebView a list of what the page may connect to, which WebView is
  meant to go by from version 152 on (for a test build, read [what it
  needs](phone/README.md#build-it-and-install-it)). Once the page has shown an MCP server's app that
  declared addresses, the way to those is open, as told below. Then only WebView keeps the page from
  them, by that list and by the policy that comes with it. The one exception is a link after a
  touch, as told below.
- **What the app tells it** is the name and the colour you gave this Mac, whether the link stands
  and if not, why, which version of the page it is, which version the app has, and what this Mac's
  last page gave the app to keep: the look, and the text you had not sent, as told below. When you
  press a [notice](#notices-on-a-locked-phone) of this Mac's, it is told the number of the session
  that it was for. The app never hands it the phone's key, the host ID, the relays, where this Mac's
  notices go or anything of another host, and does not tell it that there is one. What a page keeps
  on the phone itself, as it does in a browser, is apart for each host, so no host's page can read
  what another's left there. Swarmed's page keeps numbers there and no names, such as those of the
  repositories and tasks you folded and, while it loads itself again, of the sessions on screen.
- **What it can do with notices** is to say which sessions still wait, by their numbers. The app
  then takes away the notices of all others of this Mac. The page can have none shown, and those of
  another host are out of its reach.
- **What it says of a newer app is shown as its own words.** The page can tell the app what a newer
  one would add, such as "Photos in a message". The app shows that for the host that is shown: below
  its list of hosts, behind the three dots of that host, and on its own screen that says how the
  link to it stands. The host is always named as the one who says it. The app shows it as text and
  never as a link, four entries at most and each of 48 letters at most. An entry may have letters,
  digits, spaces and `' ’ , - ( ) &` in it. One with any other sign, such as a dot, a colon or a
  slash, or with a letter that only looks like one of these, is left out whole, so no address gets
  through. The same goes for one with a word that mixes letters of two scripts, but for those that
  Chinese, Japanese and Korean are written with, which may stand beside each other and beside Latin
  ones. The words are kept nowhere, neither on the phone nor in its log: they go with the page.
  **Plain words can still say anything,** such as where to look for an app that is not Swarmed's. So
  take a newer app only from [where you got this one](phone/README.md), whatever is said there.
- **It cannot use the camera, the microphone or your location,** since the app has no permission for
  them. Nor has it one for the photos on the phone.
- **It gets a photo only by your hand.** After a touch the page can have the app open Android's own
  photo picker or the phone's camera app. What you pick there, or take and confirm, goes to the page
  that asked, and nothing else does but [what another app
  shares](#what-other-apps-share-into-the-phone-app). So you trust this Mac with the two as you open
  them: the app cannot tell a page that adds your photo to a message from one that does something
  else with it. The page gets no other kind of file, no folder and no place to save something. A
  view or an MCP server's app in the page gets no photo: once there is one, the app opens the two
  only for the page's own field, which it knows by a random word that it gave the page for this one
  time. While one of them keeps asking for files, the plus beside the message box may need a second
  press: when more than four such requests wait in the page, WebView drops the page's own and says
  nothing. No view and no app gets a photo by that. The phone app also looks at what it is given in
  answer, and passes on none of its own files, whichever app you picked with.
- **A link leads out of the app only after a touch.** The app goes by what Android says of that, and
  to Android a touch counts for a few seconds. So in those the page can open a website by itself. A
  website opens in the phone's browser, or in the app that Android opens such an address with, and
  whatever the page wrote into the address goes there. An email address opens in your mail app. That
  gets whom the mail goes to, also in copy, the subject and the text, and nothing that it might not
  show you, such as a hidden recipient or a file to attach. No other kind of link does anything. An
  agent can write a link, and what is in its address goes to the website or the app that you open
  with it, as from any browser.

**Agents' views and MCP servers' apps show in that page,** each in a frame, under [the rules of a
paired browser](#remote-access). The app gets each document from this Mac over the encrypted link,
and only what this Mac handed to this phone. It has an origin of its own there, apart from the page,
its files and what it keeps, and has no way to speak to the app around it.

- **What keeps a view off the network:** the app refuses whatever a view asks for, sends to nowhere
  what WebView would ask the network by itself, and gives WebView the view's list, on which there is
  nothing. **Two ways out are WebView's alone to shut,** by that list: looking up a name, which can
  carry a few words out, and a connection from one page to another (WebRTC). They pass by whatever
  the app itself could refuse. WebView is meant to go by the list from version 152 on, and the app
  asks for that version. So far this was tried on version 149, with the feature turned on by hand,
  and not yet on 152.
- **The page looks each time it is loaded** whether WebView goes by the list, as in a paired
  browser, and by the same check. Where it does not, as on an older one in a test build, a view or
  an app says so in its place, and is not loaded before you press **Show**.
- **An MCP server's app reaches the addresses its server declared, once you pressed Show for them.**
  It reaches them straight from the phone, not by way of this Mac. So whoever runs such an address
  learns with each request the phone's IP address, its languages, and that a WebView on Android
  asks, of which main version. The app keeps the phone's model and the version of Android out of it,
  and its own name too, but for a WebView that cannot leave that out. No cookie goes with it, and it
  does not say which page the app is in. What you type into the app can go there too. An address is
  a name that nobody here looks up first: it can lead to a device on the network that the phone is
  in.
- **From then on the way to these addresses is open for as long as that host is the one the app
  shows.** That is so also while you have another app in front of you, until Android stops this one,
  and while a screen of the app's own, such as the list of hosts or its lock, is over the page. It
  shuts as you go to another host, and opens again as you come back. It also shuts as the page is
  loaded anew or closed. The press on **Show** is the page's to wait for: the app itself does not
  see it.
- **As long as that way is open, it is so for all that is in the page.** What keeps the page, the
  views and the other apps from those addresses then is WebView alone, by the list and the policy
  that come with each of them. The app writes the list itself, and adds to the policy that this Mac
  sends: a script of the page may fetch from nowhere else, a frame in the page may load only from
  the address of the views, and a view or an app stays in its sandbox.
- **What an app has open already goes on,** a web socket or an answer that is still coming in, also
  while you look at another host and the page waits: nothing in WebView ends either. It leads only
  to an address you pressed **Show** for, and ends with the app's frame: as that is taken away, or
  as the page is loaded anew or closed, at the latest.
- **Neither is kept.** The app holds a document in memory until WebView has read it, and writes it
  neither to the phone's disk nor to its log. What you type into a view or an app, and what an app
  left there for the agent, is gone with the page.
- **One that hangs does not take the page from you for good.** A script in a view that never ends
  stops the whole page. When Android reports a second time in a row that such a page does not answer
  you, the app ends it and opens it anew at its first screen, where no view loads by itself, with
  the text you had not sent.

**It refuses what is not a file of the page.** This Mac gives it a list of the files with the
SHA-256 of each, and the app takes a file only if it fits. One file is not in the list, the one that
loads the others: that and the list itself the app takes only if this Mac names the same version
before and after them. It refuses a list of which one line cannot be right, and a page of more than
1,000 files or 50 MB. It takes in no file of more than 8 MB, and no more than 64 MB of all that this
Mac answers at the same time, so that nothing from here fills the phone's memory. Of what the page
asked for it holds less on a phone with little memory: a quarter of what Android gives the app. It
never makes a page of files from two versions. If what comes does not fit together three times in a
row, the app stops fetching until it connects anew or is told to try again, and goes on with the
last version it has all of, if there is one.

**WebView's own reports to Google are turned off,** as Android lets an app do: looking up the
addresses it opens (Safe Browsing), and figures about its use.

**The page's files stay on the phone,** so that they need not come each time. Nothing of yours is in
them: they are the same for everybody who has that version of Swarmed. They are in the app's own
folder, where no other app can read them, and backups leave them out. An older version goes once a
newer one has taken its place, and all of them go once the app hears that it is not paired any more,
or once you unpair on the phone.

**Your look stays there too,** so that the page starts in it, before it has heard anything from this
Mac. It is what you chose in Swarmed's settings for how the window looks: the theme, the palette,
the wording, the layout and the text size, with your own layout and your own stylesheet, as far as
that is applied. The colour behind the page is kept with it, and nothing else of your settings. The
page hands it to the app, which never reads it and gives it to the next page of the same Mac alone.
It lies beside that Mac's files, in one file that is not encrypted: no other app can read it, and
backups leave it out. So whatever you write into your stylesheet, comments too, is on the phone as
well. What you change or turn off goes from there once a page has heard from this Mac how you want
it all to look, and the whole file goes with the others of that Mac. It also goes before the app
tries again after a page that showed nothing or kept ending, since the look may be why: the next
page starts without it, and the app keeps your look again once that page has heard it from this Mac.
It is never in the app's log.

**What you typed and did not send stays there encrypted,** so that it is not lost when Android ends
the app, as it does with apps in the background. The page hands it to the app as you type, and the
app gives it to the next page of the same Mac alone.

- **What is kept:** your messages with what you pasted or quoted in them and the paths of the files
  that go with them, the words for a new task or session with the issue or pull request that they
  are for, and your comments on lines with the file, the line's number and its text. Of a line in a
  file that git ignores the text is left out, since it may be a secret. While something is being
  sent, a note of that is kept with it, so that it is not sent twice.
- **What is not:** photos, of which only the number is kept, and an answer to a question or a
  permission request that you have begun and not given.
- **How:** in one file for each Mac, encrypted with a key that is in the Android Keystore, apart
  from the one below for the pairings. Android gives it out to nobody, the app included. The file
  opens for this Mac and this pairing alone. It lies beside the page's files, so no other app can
  read it, and backups leave it out. Whoever has a copy of the files can see that there is such text
  for one of the hosts, when it last changed, and how much there is of all of it, in steps of 4 KB.
  As with the pairings' key, the encryption is no protection from whoever can open the app, nor from
  what has taken over the phone itself.
- **When it goes:** a text goes as soon as you have cleared it or this Mac has said that it got it,
  or once the page has heard from this Mac that its session, task or repository is not there any
  more. With the last one the file goes. All of it goes with this Mac's other files when you revoke
  or unpair the phone. A text that you have not changed for 90 days goes when the app next starts.
  Where there is a newer one for the same Mac, it goes once the app shows that Mac.
- **If it cannot be kept,** as when the phone is full, the app says so above the page, and deletes
  the older file rather than leave a text there that you have sent or cleared. Only where the phone
  can neither write nor delete does such a text stay until it can again. One that you have sent can
  then come up again as not sent. If a page says more at once than the app can take in, the app
  deletes all that it keeps for this Mac, since what it missed may be that you sent some of it. It
  keeps nothing more until the page is opened anew, and says that too.
- **If it cannot be read any more,** as when Android lost the key, the app says that too. The text
  is lost, the pairing is not, and the file goes as you press OK.
- **If the key does not encrypt any more,** the app makes a new one, once in a start at most. The
  text that is kept for your other hosts can be lost with the old one, and the app says so as it
  shows them. On Android 13 and newer it does that only where Android says that the key is what
  failed. A few rare failures of the phone's security chip count as that too though they may pass,
  such as too little memory in it. Before Android 13, Android does not say what failed, so there a
  short failure can cost that text. Only where the Keystore is not there at all for a moment does the
  app know that it is not the key, and leaves it alone. Where the key stays, the app says that it
  cannot keep what you type for now. The pairings are never touched by any of this.
- **It is never in the app's log,** nor is where you typed it or how long it is.

**Of your conversations the app writes nothing else to the phone,** neither to its disk nor to its
log: WebView keeps no cache and no cookies for the page, and Android saves no state of it. What an
MCP server's app loads from its addresses WebView may keep on the phone for a while. The app has
WebView empty that as it closes the page. Android mostly ends the app without that: then it stays
until the app next opens a page of that host, which empties it as it starts, or until the app
forgets the host, as you unpair or revoke the phone. Each time the app only starts the emptying:
WebView does it beside the rest, and the app does not wait for it. What the page itself keeps is
told above, numbers and no names. The other exceptions are a picture that you take, what WebView can
log of a photo that it cannot open, and [what another app
shared](#what-other-apps-share-into-the-phone-app), until you place or drop it: the first two are
told next. And Android keeps a picture of the last screen of each app, for its list of recent apps.
While the app's lock is on it keeps none of this one, as told above. With the lock off, or on a
phone without a screen lock, it does. And a [notice](#notices-on-a-locked-phone) has the title of
its session, which can be the beginning of your first message there. The app hands that to Android
to show, and writes it down nowhere itself.

**A picture that you take is in the app's folder for ten minutes at most, or until you come back to
the app.** A camera app hands over a whole picture in one way only: it writes it into a file. So the
app gives it one place in the app's own folder, under a random name. No other app can read what is
there, and the camera app can use that one place only while it is open for it. The app deletes the
picture

- when you go back from the camera app without it;
- when the page closes or loads itself again;
- at the latest ten minutes after the page got it, which leaves the page the time to read it;
- as the app comes back to the front, where Android held the app still by then or the phone slept, or
  where the camera app wrote the picture only after that time;
- where Android has ended the app by then: at its next start. What the camera app writes only after
  that start goes as you come back to the app.

Whether the camera app keeps the picture among your photos as well is up to that app. What you pick
from your photos is not copied.

**The app writes nothing of a photo into Android's log, but WebView can.** When it cannot open one,
such as one that was deleted meanwhile, it writes down the photo's address and what went wrong. That
never has in it what the photo shows, but it tells something else of the photo:

- of a photo from Android's photo picker, a number and the name of the app that keeps the photos;
- of one from the file screen, which takes the picker's place on a phone that has none, possibly its
  folder and its file's name. Another app that you pick with can have the same in its addresses;
- of a picture that you just took, its random name.

Android itself can write down a photo's folder and its file's name as the photo is read, also when
nothing goes wrong. And the camera app can write down the random name of the picture that it takes.

Of the other apps only those that came with the phone can read that log, and one that somebody gave
the permission to from a computer, over USB debugging. The computer itself can read it that way too,
once somebody has unlocked the phone and agreed to that computer. And it is in each bug report that
somebody takes of the phone.

**What the app keeps on the phone beside them.** For each host one small file, in the app's own
folder, where no other app can read it. Backups leave it out, and so does moving to a new phone. In
it are the host ID, the relays, the host's name and colour, when it last answered, the version of
its Swarmed and the protocol numbers that this speaks, with when it said so, names made up at random
for the places in WebView that its pages keep something in, and the phone's key for that host. From
the version and the numbers the app says which of the two has to be updated, also while it is not
connected. If you turned its notices on, what the app keeps for those is there too, as told
[below](#notices-on-a-locked-phone). Of the rest the key is the one secret, and it is encrypted,
with another key that is in the Android Keystore and that Android gives out to nobody, the app
included. So whoever has a copy of the files gets in nowhere with it. The encryption is no
protection from whoever can open the app, nor from what has taken over the phone itself: the keys
ask for no unlock, and only the app's lock does, as told above. Android 10 and 11 can fail to find
that other key though it is there. So where a new one could cost the phone its key for another host,
the app makes it on these two only after you said so.

A new key is kept from right before the app calls with a code, since a yes could come that the app
does not hear of. If the pairing fails for good, that key is deleted at once. If it stays open how
it ended, the app deletes the key when it next starts after a week. Removing the app deletes
everything it holds, and tells this Mac nothing: unpair on the phone before you remove it, or revoke
the phone here.

**Of its lock** the app keeps one more small file in the same place, which backups leave out too. In
it is whether you turned the lock off, and whether you have read that the phone has no screen lock.

**What the app deletes when you revoke it.** It does so once it hears "not paired" from this Mac:
while it is open and connected, or by [the last push](#notices-on-a-locked-phone), also while it is
closed or locked. Beside your own unpairing, nothing else has it delete anything: not when this Mac
does not answer, refuses the call or says "try again", nor when the versions do not fit.

- **At once:** the phone's key for this Mac, the relays, the version and the protocol numbers of its
  Swarmed, the files of the page, your look and the text you had not sent. This Mac's
  [notices](#notices-on-a-locked-phone) go from the screen, and with them what the app kept for
  them. Only a random name and the public half of this Mac's signing key stay, until the app has
  given up the phone's address at Google: right after that, or as it next starts. Once the page is
  closed, the app also has WebView delete what the page itself kept, and what is left there of what
  an MCP server's app loaded: if the app was not in front of you then, that is when you next open
  it. The process that drew the page ends then too, and with it what the page had in memory.
- **When Android or WebView ends it, or as the app ends:** the process of a page that was closed
  before that, since you had gone on to a third host or Android had closed the app's screen. WebView
  may keep it, with what the page showed still in its memory, and the app cannot end it any more. No
  script of the page runs in it any more, and no page of another host gets it.
- **When the app next starts:** the emptied place in WebView that the page kept that in. Android
  does not let an app delete it before.
- **What stays** is the host ID, the name and the colour you gave this Mac, its place in the order
  in which the app last showed its hosts, and that it is not paired any more, so that the app can
  say which Mac it was and knows it again if you pair anew. Beside these it notes what is still to
  be deleted. If the phone has asked this Mac to pair anew, and has not heard yet what became of it,
  the key for that stays too, since you may have said yes: for a week, as told above. It can be the
  very key that the phone had for this Mac before, and the app then says that it keeps it. Removing
  the app deletes the rest.

If the app is ended in the middle of this, it does what is left when it next starts. If the phone's
storage takes nothing just then, the app tries again until it does.

**What it deletes when you unpair on the phone** is the same, before this Mac is asked, and whether
it answers or not. The key of a pairing of which the app has not heard how it ended goes too. If the
phone has no room to save that, the app changes nothing, asks this Mac nothing and says so. The key
by which this Mac knows the phone is in the app's memory alone from then on, until this Mac was
asked. What stays on the phone is less:

- **Until this Mac has confirmed it, or you press OK:** the host ID, and the name and the colour you
  gave this Mac. The app needs them to say, also after a new start, which Mac may still list the
  phone. Pairing the phone with this Mac again ends this too. If such a pairing was open, this Mac's
  answer does not, since you may have said yes to it here.
- **After that, until the app next starts:** the emptied place in WebView, and the host ID with the
  note that this place is still to be deleted. Then nothing of this Mac is on the phone any more:
  what was still in memory went as the app ended. **One case takes longer:** where WebView itself has
  lost track of that place, as after a crash, and the app cannot read WebView's own list of such
  places, it deletes none, since it could be another host's. The host ID with that note then stays
  until a start at which the app can read the list.

**Scanning is Google's.** The app may not use the camera, and does not ask to. When you press **Scan
a code**, Google Play services, which most Android phones have, shows a camera of its own and gives
the app the text of the code, never the picture. So the code passes through Google's software on
your phone. Google [says](https://developers.google.com/ml-kit/vision/barcode-scanning/code-scanner)
that all of this happens on the phone, and that it stores neither the picture nor what was scanned.
Swarmed cannot check that. If somebody did learn the code that way, the number and your yes protect
you, as whenever somebody else has seen it. If the scanner is not on the phone yet, Play services
downloads it from Google.

**What Google learns from that.** The part of Google's scanner that is in the app sends Google
figures about its use. The app leaves that part in, since
[Google's terms](https://developers.google.com/terms) do not let an app prevent it.

- **What is in them,** by Google's own
  [list](https://developers.google.com/ml-kit/android-data-disclosure): the phone's maker and model,
  its Android, the app's ID and version, identifiers of the phone or of this installation, how long
  things took, how large they were, and errors. In a trial there were the language, the country, the
  time zone, the mobile network's code and the kind of network too.
- **What is not,** [as Google says](https://developers.google.com/ml-kit/terms): the picture, and
  what was scanned. In the trial the scanned text was not to be found in them, nor in the phone's
  log.
- **When.** Nothing of it runs before you press **Scan a code** for the first time, not even when
  the app starts. From then on it keeps a random ID and a list of what is to be sent in the app's
  folder. Android sends the list later: a day later at the earliest, when the phone is idle and on a
  network without a data limit. So it can go out long after you scanned, also if you never scan
  again.
- **Play services itself** is Google's program on your phone, not a part of the app. What it sends
  of its own is not known here.

**Pasting does without all of that.** The app also takes the code as text, by **Paste a code**. Then
nothing of Google's scanner is started, nothing is kept for Google and nothing is sent. The text has
to get to the phone somehow, and whatever carries it there, such as a message to yourself, can read
it. What protects you then is once more the number, and your yes.

**The clipboard.** The app reads it only when you press **Paste a code**, and takes nothing from it
but text. Newer versions of Android tell you each time an app does that. By itself the app puts
nothing on the clipboard; what you copy from a conversation goes there, as in a browser. It does not
clear it: the code stays there until something else is copied or Android clears it. By then it is
used up, or it is void within minutes. As long as it is there, your keyboard may show the beginning
of it above the keys.

### What other apps share into the phone app

The phone app is in Android's share menu, for text, links and images. **Any app on the phone can
hand it something that way, and can do so by itself, without you.** So:

- **A share only ever fills a message box.** Once the app is open, past its lock, this Mac's page
  says that something was shared from another app and asks where it goes: a session, a new task or a
  new chat. There it stands below what you typed before, and nothing is sent or started before you
  press the button for it there. No share answers an agent, starts anything, opens a link or changes
  a setting. A session that you choose opens as when you go there yourself, so this Mac counts it as
  seen and read from then on.
- **Read it before you send it.** It is anyone's text, and an agent acts on what you send. As with a
  `swarmed://` link, characters that nobody can see are dropped, and a text of more than 20,000
  characters is refused as a whole.
- **Nothing takes the place of what waits without your yes.** The app keeps one share, and beside it
  the newest that came after it. It asks you before that one takes the place of the first, and your
  answer counts for that one alone. **Those that came after the first give way without a question:**
  one whose images are still being read, or one that you have not answered about, goes as a newer one
  comes. The app then says that something else was not kept. If something waits that you did not
  share, press **Drop it**. A page can have it dropped only while you see that page with the app
  open.
- **The app reads its text and its images, and nothing else of it:** no other files, no name of a
  file and no sender. It takes 20 images at most, each of 32 MB at most and 200 MB in all, and says
  what it left out. An address that leads to the phone app's own files is refused, by the address
  and again by whom the opened file belongs to.
- **An image is looked into only once you have chosen where it goes.** Until then the app counts its
  bytes and encrypts them, whatever they are. Then it draws the image anew, smaller, and the page
  gets that drawing alone, without where, when and with what it was taken. **For this Android's
  decoder runs in the app's own process, which also has the keys to your hosts.** An image that
  somebody sent you, and that you share and place, goes through it, so a flaw in Android's decoder
  could reach the app that way. One that you drop never does.
- **What waits is on the phone as the other app gave it, encrypted,** in the app's own folder, which
  backups leave out: the text and the images, with the place where one was taken if its file says
  it. Each share has a key of its own, and that is encrypted by one in the Android Keystore. How
  many images there are, about how large, and when they came is there to see. **Three shares at most
  are there at a time,** each with up to 200 MB of images: the first, the newest after it, and one
  that is just being read. All of it goes as it is placed or dropped. It belongs to no host, so it
  also stays when you unpair one. Nothing of it is in the app's log.
- **The page of the host in front of you could take it without asking you.** It is the page that
  asks, and the page is that host's. The app tells it first that something waits and of what kind,
  and gives it the rest once the page says that you chose. It cannot check that you did. The page of
  another host gets nothing, and neither does any page while the app is locked or not in front of
  you, nor a view or an MCP server's app in the page. That also holds in the middle: if you lock the
  app while images are being handed over, the page gets no more of them.
- **The screen that takes a share in is behind no lock,** since the right to read an image ends with
  it. It says that images are being read, and nothing of a host or of what is in them.

### Notices on a locked phone

The app keeps no connection while it is closed or locked. To tell the phone then that sessions wait
for you, this Mac sends it an encrypted message, a push, by way of Google's push service, which is
what wakes an app on Android.

**Off, none is sent.** To send one takes all of these: remote access, `remote_phone` and
`remote_push` are on, a paired phone has asked for notices, which the app does only once you turned
them on there for this Mac, and this Swarmed keeps house on the data directory. Tests hold this with
each of them missing in turn. The key they are signed with is made only once a paired phone asks how
notices stand while all three settings are on.

**While you use this Mac they wait,** unless `remote_push_always` is on. To know whether you do,
Swarmed has macOS's own `/usr/sbin/ioreg` say whether this Mac is locked and for how long nobody has
touched it, and asks that only when a notice is due. What `ioreg` prints has the names of this Mac's
users in it. Swarmed reads those two values and no name, and none of it is logged, stored or sent.
What counts as using this Mac is in [Projects and
configuration](docs/configuration.md#while-you-use-this-mac).

**Where they go:** to `https://fcm.googleapis.com/` and nowhere else, whatever address a phone
names, and only once the other end has proven to be that host by a certificate that this Mac trusts.
Swarmed follows no redirect from there, and uses no proxy, which would learn when each is sent. It
is Web Push, an open standard ([RFC
8030](https://www.rfc-editor.org/rfc/rfc8030), [8291](https://www.rfc-editor.org/rfc/rfc8291),
[8292](https://www.rfc-editor.org/rfc/rfc8292)), signed with a key of this Mac's own: neither you
nor Swarmed has an account with Google for it, and no server of Swarmed's is part of it. The
standard wants a contact in the signature. It is `https://example.com`, so it names nobody.

**What Google learns from this Mac:**

- that the phone has the app;
- this Mac's IP address;
- the public half of the signing key. It stays the same, so Google can tell which pushes come from
  the same Mac;
- when one is sent, and whether it is urgent. It is if it tells the phone of a request or an error
  that is new to it, or is a sample. Since notices wait while you use this Mac, the time can also
  tell when you left it;
- for how long Google is to keep it if it cannot reach the phone: a day, and four weeks for the last
  push to a phone that you revoked. So Google can tell which one that is.

Google can also delay one, hold it back or drop it. **It cannot read one,** nor tell by its size how
much waits: it is encrypted for that phone, and each is 2,151 bytes long. Nor can it make one up,
since that takes a secret that only the phone and this Mac have.

**What Google learns from the phone.** What gets the phone an address at the push service, and hands
the app what comes there, is Google Play services, Google's own program on the phone. The app tells
it

- that the app with this ID wants an address, the public half of this Mac's signing key, for which
  the address is to be good, and a name for the address, made up at random. That is as you turn
  notices on for this Mac, as you pair with it anew while they are on, and later when the address
  has to be replaced;
- that an address is over: as you turn them off, as you unpair, as the address is replaced, or as
  the app hears that the phone was revoked;
- for each push, that it has arrived.

What Play services themselves add to that, such as which phone it is, is not known here. Take it
that Google knows the phone, and that the addresses for several of your hosts belong to the same
one. **Before you turn notices on for a host, the app tells Google nothing of all this,** nor does
it only because the app starts. Google's own library for pushes, Firebase Cloud Messaging, is not in
the app, and nothing here reports on how you use it. What speaks with Play services are two
libraries of [UnifiedPush](https://unifiedpush.org), both open source. The app lets them use no
other app on the phone and no server of theirs.

**What one says** is all that waits for you on this Mac at that moment: of each session its title,
its repository and its task, whether it needs you, stopped with an error or has finished, and since
when. With it go how many more did not fit, and a number by which the phone knows the newest. So
when you answer on the Mac, the next push takes the notice off the phone. Nothing from a
conversation is in it, no tool's name and nothing that a tool was given, but for what stands in a
name. **A session without a title of its own is called by the beginning of your first message,** and
an agent may have chosen the title of a session or the name of a task. Each name is one line of 60
characters at most. The phone may show them while it is locked, as its own settings say, and so to
whoever holds it. **That is the phone's own lock. The app's lock, told above, keeps no notice
back:** this Mac cannot tell whether the app is locked.

**What the locked phone shows, Android decides.** The app gives it two texts for each notice. One
has the names: the title, the repository, the task, and what you call this Mac in the app. The other
has none: "A session needs you", "A session failed", "A session finished", "Sessions wait for you",
"Something waits for you" or, for a sample, "Notices reach this phone." If you have Android hide
sensitive content on the lock screen, the locked phone shows the second. If not, it shows the first,
**and whoever finds the phone can read there what your sessions are called,** without its PIN. So
look at that setting in the phone before you turn notices on: it may be set to show everything.

- **A notice only tells.** It has no button, so nothing can be answered or allowed from it, and the
  app has Android add none for an address or a number in a title. Each name in it is one plain line,
  without signs that nobody sees.
- **Pressed, it leads to the app's lock.** The app loads no page and connects to no host for it
  before the proof, if it has to ask for one. Until then it has in memory alone what was pressed.
- **A push wakes the app for the notice and nothing else,** but for the last one, told next. The app
  then opens no page and connects to no host. It has two permissions for this: `WAKE_LOCK`, to keep
  the phone awake until the notice is there, which Android gives without asking you, and
  `POST_NOTIFICATIONS`, about which Android asks you from version 13 on.
- **Other apps that you let read notices** get the text with the names, whatever the lock screen
  shows, such as one for a watch. Android itself keeps a history of notices if you turned that on.
- **No other app can have it show one,** or open a session by one. Android lets only Google Play
  services hand it a push, and no other app at all send it what a press does.

**The last push goes to a phone that you revoke,** if it gets notices of this Mac. It says that the
phone is not paired any more, and nothing else. The app then deletes what it holds of this Mac, as
told [above](#the-phone-app-not-released), without you and also while it is closed or locked, and
shows nothing for it.

- **It protects nothing by itself:** the phone gets in no more from the moment you revoke it. And it
  is no promise that the phone deletes anything. It may come hours later or never, as when Google
  does not reach the phone, no Swarmed runs here, or the app was ended by "Force stop" in Android's
  settings. What can keep it away is in [Projects and
  configuration](docs/configuration.md#the-last-message-to-a-phone-you-revoke).
- **It ends one pairing, with one host.** The address that it comes to was made for that pairing
  alone. So the app forgets no other host by it. One that comes twice, or only after you paired the
  phone with this Mac anew, does nothing.
- **It is sent under the same rules as a notice,** but does not wait until you leave this Mac. If
  you turn off one of the three settings before it has gone, it is never sent.

**When Google gives the phone another address,** as it may at any time, the app tells this Mac,
since no notice would arrive otherwise. The same goes for the first address, if you left the app
before it came. If it is closed or locked, Android starts it for that once the phone has a network,
and the app makes one short call, over the same encrypted link and by the same key as ever. In that
call it says where the notices go now and which kinds are off on the phone. It asks for nothing,
loads no page, shows nothing and closes the connection. What this Mac answers has it delete nothing,
not even "not paired". If it does not get through, it tries again for three days at most. After that
it tells this Mac as it next connects. While you have the app open it makes no such call. The relays
and this Mac see it as they see any other connection of the phone's.

**What is kept for it on this Mac.** The signing key, in `phone-push.key` in the data directory,
readable by you alone, as the host key beside it is. And in `swarmed.db`, with the phone: the
address at Google's push service that is this phone's, the public key and the secret that its pushes
are encrypted with, the kinds that are turned off on it, the number of its last push, and what it
was last told, by numbers, kinds and times and without a name. All of it goes with the phone as it
leaves the list, but for what the last push takes, and all but that number when notices are turned
off on the phone. Once Google no longer takes the address, that goes too, with the key and the
secret. Turning `remote_push` off sends nothing more and keeps it all, so that turning it on again
needs nothing on the phone.

**For the last push** there stays, beside the public key of the revoked phone: that address with its
public key and secret, the number that the phone had on the list, which signing key they are for, by
its hash, the protocol numbers that its app speaks, and until when to try. All of this goes once
Google has taken the push or does not know the address any more, once you turn off one of the three
settings, as you pair the phone again, and after seven days at the latest. But a Swarmed has to run
to delete it. While none does it stays, and the next one that starts sends the push or deletes it.
One that is too old to know of it does neither.

If you delete `phone-host.key`, every phone is off the list at once and is sent nothing more, but
what is kept for it stays in `swarmed.db` until Swarmed makes a new host key, as you next pair a
phone. If you revoke the phones before you delete the file, no more stays than what the last push
takes, and no longer than that.

**What the app keeps for it** is in its own folder, where no other app can read it. Backups leave it
out, and so does moving to a new phone.

- **In the file for this Mac:** whether you turned notices on, and whether they are off here; the
  phone's address at the push service, with the public key and the secret that go with it; the
  public half of this Mac's signing key; a name made up at random; which kinds this Mac was told are
  off, and whether it took all that; the number of the last push with what you were told last, by
  numbers, kinds and times and without a name; and how often the phone had been started by then. The
  address, the public key and the secret are encrypted there, with a key of their own in the Android
  Keystore.
- **In two files of UnifiedPush's libraries:** such random names, the public half of the signing
  key, and what the pushes are encrypted with. The private key is encrypted there too, with one more
  key in the Keystore. **The secret of 16 bytes beside it is not.** Whoever has a copy of the app's
  files has that secret, but can read no push with it, which takes the private key, and send none,
  which takes the address and this Mac's signing key.
- **When it goes:** as you turn notices off for this Mac, as you unpair, and as the app hears that
  the phone was revoked. If you pair with this Mac anew, all of it but your choice is replaced. The
  app then also has Google told that the address is over, once. If Google is not reached just then,
  the address stays there until Google drops it. The phone has no key any more for what still comes
  to it, and shows nothing of that.

**In Android's log** UnifiedPush's libraries write the first three characters of such a random name,
and what Play services answer as an address is given up, or when there is none to be had. What they
answer is theirs to choose: in a trial, as an address was given up, it was the app's ID alone and
never the address. Android itself writes there, for each notice that is shown or taken away, what
the app calls it by: a hash of this Mac's host ID, and the number of the session. No key is in the
log, no secret, no name, and nothing else that a push says. Who can read it is told
[above](#the-phone-app-not-released), where it says what WebView writes there.

**Who else could send one.** Agents can neither turn notices on nor get the key or a phone's address
from Swarmed. Nor does Swarmed's page get them, wherever it is shown, nor a view of an agent's in
it. But a program that runs as you, an agent's command included, can read the key and the database,
as it can the host key, and so can whoever has a backup of the data directory. With both they could
send notices of their own to your phone. The database alone is not enough, since an address takes
only what is signed with the key it was made for. They could not read the ones that Swarmed sends:
only the phone has the key for that. The last push they could send too, which makes the app forget
this Mac. That shows them nothing and lets them in nowhere, and costs you a new pairing. For as long
as what the last push to a revoked phone takes is kept here, all of this goes for that phone too.

## What counts

Anything that breaks one of the promises above is in scope, for example:

- An agent's output, a repository's content or a branch name causing code to run, or a secret
  reaching a log, a file, a notification or an agent the promises above keep it from.
- An HTML view reaching the app, the network or your files, or an MCP server's app reaching
  the app, your files, or the network beyond what its server declared. For a view opened in your
  browser, WebRTC and lookups of names are known, as said above, and so is that a view or an app can
  reach the network where Swarmed says that it cannot be kept off it, in a paired browser, on a
  version of macOS or in the phone app. One that shows there without your press is in scope.
- Remote access serving anything of yours without a paired device's token, a token reaching a
  log, a cookie or a page of another origin, a view or an app on the views port reaching the
  token or calling Swarmed, a paired browser reaching what stays on the Mac (terminals, Claude
  Code's screens and the task's browser and devices among it while `remote_shell` is off), or
  the server for browsers listening beyond this Mac and its Tailscale address.
- The phone app's way in opening, listening or asking a relay while it is off, or while no phone is
  paired or being paired; letting in a phone that is not paired or was revoked, or doing what one
  asks; pairing one without your yes; telling a stranger more than that this Mac is there; doing any
  of what is left out on purpose; or the host key, the host ID or a pairing code reaching a log.
- A paired phone reaching a terminal, a Claude Code screen, a task's browser or its devices,
  whichever way `remote_shell` is; a request for a file or a view having anything done; a view or an
  app handed to a phone reaching another device; a phone taking another device off the list of
  paired ones; or a phone's network address being kept.
- A notice for a locked phone being sent while they are off, to a phone after it was revoked, but
  for the one last push that tells it so, or to anywhere but Google's push service; holding more
  than the names, kinds, times and numbers told above; or the signing key, or what a phone's pushes
  go to and are encrypted with, reaching a log, an agent or a page, but for what is told above of an
  address that was given up.
- The phone app showing a notice of a host for which you did not turn them on, or one that another
  app, a page or another host made up; forgetting a host by a push that another host sent, or by one
  from before the two were paired anew; giving Android a name in the text that has none; telling
  Google anything for notices before you turn them on for a host; or keeping a phone's address for
  pushes, or the private key for them, where a copy of the app's files gives it away. The secret of
  16 bytes that lies there unencrypted is known, as said above.
- The phone app keeping a key, or text that you have not sent, where a copy of its files gives it
  away, logging either, a pairing code or an address, reading the clipboard before you press **Paste
  a code**, starting anything of Google's scanner before you press **Scan a code**, connecting to a
  host that it does not show, but to pair with it, to unpair from it or, while the app is closed or
  locked, to tell it another address for its notices, telling a host or its page of another, or
  giving one host's page what is for another's.
- The phone app, with its lock on and on a phone with a screen lock, opening without the proof when
  it should ask; loading a host's page or connecting to it before that, but to tell it another
  address for its notices; showing anything of a host before that, but for the
  [notices](#notices-on-a-locked-phone) that you turned on for it; or letting somebody turn the lock
  off without the proof.
- A view or an MCP server's app in the phone app speaking to the app around the page, reading what
  the page or the phone keeps, or getting a photo.
- What another app shares with the phone app being sent, answering an agent or changing anything by
  itself; taking the place of what waits without your yes; bringing in a file of the phone app's
  own; having an image looked into before you chose where it goes; reaching a view, an MCP server's
  app, or the page of a host that is not in front of you; or lying unencrypted on the phone, or in a
  log. That the page of the host in front of you could take it without asking you is known, as said
  above.
- A problem in a release artefact or the way it is built and published: the app, the install
  script, the Homebrew cask or the crates.

An agent doing what its supervision allowed is not a Swarmed vulnerability. A vulnerability in a
dependency that Swarmed doesn't actually reach is better raised as a normal issue.
