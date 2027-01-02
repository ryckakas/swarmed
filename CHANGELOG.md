# Changelog

[← Back to README](README.md)

Notable changes per release, in the format of [Keep a Changelog](https://keepachangelog.com).
This project follows [Semantic Versioning](https://semver.org). While it is pre-1.0, a
backwards-compatible change is a patch bump (0.1.0 → 0.1.1), and a change that breaks a `swarmed`
command or a file in the data directory moves to the next minor (0.1.x → 0.2.0). `swarmed-core`,
`swarmed-protocol` and `swarmed-serve` are published only for the `swarmed` command, each required
at its own version exactly, and make no promise about their API: any release may change it.

The release workflow publishes the section matching a tag as that release's notes, so an entry
here is what a user reads on the GitHub release page. Each pull request with a change a user would
notice adds its line under Unreleased.

## [Unreleased]

### Changed

- **Swarmed's own tools have a name of their own on every agent but Claude Code.** Codex, OpenCode,
  Antigravity, Grok Build, Cursor and agents you set up by hand get them as `swarmed_` and eight
  characters, such as `swarmed_k7m2qd9x`, made once for each installation and the same in every
  session. If a rule in such an agent's own settings names the server `swarmed`, change it to the
  new name, which is in `tool-server.name` in the data directory. On Claude Code they are still
  called `swarmed`.
- **A session on Codex, OpenCode, Antigravity, Grok Build or Cursor does not start where the
  repository sets up an MCP server whose name begins with `swarmed`.** It says which file does, so
  that you can rename or remove the server there.
- **A plan to approve is shown as one on Claude Code and Cursor, and a question to answer on Claude
  Code.** What any other agent asks is shown with all its details, to allow or deny. That goes for an
  adapter you set up by hand that runs Claude Code over ACP too: its plan is in the details of its
  request, and once you allow it, the session stays in Plan until you switch it.
- **Claude Code's MCP servers are listed as its files have them.** Settings → MCP servers and
  `swarmed mcp` show `${NAME}` as it is written there, as for the other agents. Sessions are given
  each server with its variables filled in, as before. The list reads no repository's `.mcp.json`:
  the servers in it belong to the sessions that work there.
- **A plan that Cursor presents without any text says so,** in `swarmed session run` too.

### Fixed

- **The activity chart names every model you used.** Only the first four models ever used had a
  colour and a name of their own, so one that came out later, such as Claude Opus 5.6, was drawn as
  "Other" for good. Every model used in the days shown now has both from its first turn. It keeps
  its hue whatever range you look at, and models that share one differ by shade. Models not used in
  those days are no longer in the key.
- **⌘↩ and ⌘⌫ in a text field no longer answer the agent's request.** While the agent waits for
  permission, they allow or deny it only from the message box, or with the keyboard in no field.
  Everywhere else you write they stay with the field, as in a commit message, a session's title
  while you rename it or a find box, and so they do in the terminal, the browser's page and the
  emulator. In an answer of your own to an agent's question, ⌘⌫ now deletes text instead of
  skipping the question.
- **`/config key=value` makes the setting also when there is something new to tell the agent.**
  After you had run something in the session's terminal, moved the worktree or changed the
  session's role or parent, and as the first message of a fork, Claude Code refused it, and the
  agent never heard of the rest. The answers to Swarmed's own `/config` questions failed the same
  way. Every command that Claude Code carries out itself is now sent alone, `/mcp reconnect` and
  `/compact` with instructions among them, and your next message to the agent brings what waited.
  **Tell now** on a waiting message while such a command runs puts it first in the queue, and it
  goes as the command is done; while the agent works on a `/goal` it is told at once, as before.
- **An agent that was ended from outside no longer looks done.** Where the system ended an agent as
  memory ran low, or another program did, its session stood as idle, even in the middle of a turn.
  It now stands as stopped with an error: it is unread, a notice tells of it, and the conversation
  says that the agent was ended from outside, not by Swarmed, with **Go on** below. An agent that
  was idle or that crashed counts too. `swarmed session run` and `swarmed session send` then end
  with an error. See [When an agent stops with an
  error](docs/coding-agents.md#when-an-agent-stops-with-an-error).
- **Notices and errors at the top of the window can be read in full, and their buttons pressed,
  with the browser or the Device pane open.** The panes lay over the end of the text and over
  **Dismiss**: of the usage notice, of an error, and of the notices about your stylesheet and about
  an update. All of them now stand above the conversation, beside the panes, and the panes keep
  their place and size when one comes or goes. In a narrow conversation the text wraps, and several
  notices at once scroll where they would take nearly the whole window. A link that came while you
  were typing now waits below the other notices instead of over them.
- **Grok Build asks you in Ask and Plan also where Claude Code's settings have `auto` as the default
  mode.** Grok reads those settings too. With `permissions.defaultMode` at `auto` its own reviewer
  decided instead of you, and a session in Ask showed you no request. Swarmed now tells Grok to
  ask, each time it starts it and as you switch a session to Ask or Plan. Where you set
  `GROK_AUTO_PERMISSION_MODE` to `true` for Grok, its reviewer decides as before. Other values of
  `defaultMode`, such as `acceptEdits`, still let some things through unasked: see
  [Supervision](docs/coding-agents.md#supervision).
- **A permission request of a sub-agent that Grok Build started says which sub-agent asks.**
  Before, it looked as if Grok itself had asked.
- **Only Swarmed's own session tools go unasked in a session with a role.** Swarmed goes by what the
  agent's program says a call is, and no longer by the title shown for it. So far that is Claude
  Code: what any other agent asks about these tools is treated like the rest of its requests.

## [0.4.42] - 2027-01-01

### Added

- **Share into Swarmed from other apps on the phone.** The phone app is not released yet. If you
  built it yourself, text, links and images from other apps can go into a message: the phone screens
  ask into which session, new task or new chat, and nothing is sent before you send it. It takes [an
  app](phone/CHANGELOG.md) built from this version or a newer one. See [Sharing from other
  apps](docs/configuration.md#sharing-from-other-apps).
- **Notices on a locked phone.** The phone app is not released yet. If you built it yourself,
  Settings → Remote access → Phone app now has **Notices on a locked phone**: with it on, this Mac
  can tell a phone whose app is closed or locked that a session needs you, stopped with an error or
  has finished, in an encrypted message through Google's push service. Each phone has to turn them
  on in the app too, which takes [an app](phone/CHANGELOG.md) built from this version or a newer
  one. The switch is off by default, and nothing goes to Google while it is off. For a phone that
  has notices, `swarmed device list` says in a new last field of its line whether they are on or
  stopped, and what to do then. See [Notices on a locked
  phone](docs/configuration.md#notices-on-a-locked-phone).
- **Notices on a locked phone wait while you use this Mac.** Once you have locked it or left it
  alone for two minutes, the phone is told what still waits. To have each sent at once all the same,
  turn on **Notices also while you use this Mac**, right below the switch for notices. See [While
  you use this Mac](docs/configuration.md#while-you-use-this-mac).
- **A phone that you revoke can forget this Mac while its app is closed or locked.** If it gets
  notices, Swarmed sends it one last message for that, which can come late or not at all. It takes
  [an app](phone/CHANGELOG.md) built from this version or a newer one. See [The last message to a
  phone you revoke](docs/configuration.md#the-last-message-to-a-phone-you-revoke).
- **Keep this Mac awake, while there is work or while Swarmed runs.** **Keep this Mac awake** in
  Settings → Sessions → General keeps the Mac from going to sleep by itself, on battery too. **While
  there is work** does so while agents, their sub-agents, setups or hooks work, and for one hour
  after the last of it. A command left running in the background does not keep it awake for longer.
  **While Swarmed runs** does so whether or not anything works. The display still goes to sleep.
  With the lid closed the Mac goes to sleep on battery, and may go on running on its power adapter.
  It is off by default. See
  [When this Mac stays awake](docs/configuration.md#when-this-mac-stays-awake).

### Changed

- **A view that did not load says so on a page elsewhere.** Where the link to the Mac was lost just
  as an agent's view or an MCP server's app was to load, its place stayed empty until you loaded the
  page again. It now says that it did not load, has **Load again**, and loads by itself once the Mac
  answers. A slow link is also no longer taken for a browser that cannot keep views off the network.
- **An MCP server's app is told that it is on a phone.** On the phone screens it hears that it runs
  on a mobile device, and whether that is used by touch, so that it can lay itself out for a finger.

### Fixed

- **The phone screens no longer go on saying that the Mac is away once it is back.** If the Mac
  offered other things than before as the link to it came back, such as after an update or after
  **Terminals and the task's browser** was switched, the line about the lost link stayed, and all
  that needs the Mac stayed off, until the link was lost once more or the page was loaded again.
  This was so in a phone's browser and in the phone app. Now all of it is there again as soon as
  your sessions are read.
- **Swarmed can read Cursor's models again.** Cursor could refuse to open a session in the
  temporary folder with “Workspace Trust Required” even when you were signed in. Swarmed now
  asks Cursor for the list without opening a session.
- **Swarmed keeps your Cursor models and chosen default** if Cursor returns a list with a
  missing, invalid or blank model ID. The refresh reports the problem.
- **A link to a place in the same view works in a paired browser.** A press on a link such as a table
  of contents has asked whether to open the view's own address, which led nowhere. It now goes to
  that place, as it does in the window.
- **A view that only has a link no longer says that something is missing.** Under a view with a link
  to a website stood that it asks for files from the network, and that parts of it may be missing. A
  link loads nothing, so that line now comes only where a view does ask for such files.
- **An MCP server's app no longer reaches an address below `localhost`, or an IP address however it
  is written.** Its server has to name the sites it reaches, and `localhost` and IP addresses were
  refused already. But a name below `localhost`, such as `https://app.localhost`, and an IP address
  whose last part is written with `0x`, such as `https://127.0.0.0x1`, were let through. So were a
  name below `invalid`, which nobody can have, and a port that is 0, above 65535 or written with a 0
  before it. If your MCP server declares one like that, its app now shows without it, and the
  address is named above the app as left out. See [Apps MCP servers attach to their
  tools](docs/coding-agents.md#apps-mcp-servers-attach-to-their-tools).
- **Agents find your programs again if your shell prints a lot as it starts.** Opened from the Dock
  or the Finder, Swarmed asks your shell for its `PATH`, so that agents, setup commands and stacks
  find what you installed. A shell whose start-up files print more than 64 KB, or leave a program
  running that can still print there, never got its answer through, and all of them had only the
  usual folders. Swarmed now hears it in both cases.
- **A message is no longer lost after an agent ended unexpectedly.** When Claude Code's process
  ended by itself, Swarmed went on counting it as running. The next message, or **Go on**, went to
  the agent that was gone, and the session showed that it was working while nothing was. Now the
  session has no agent from the moment its end is known, and what you send next starts it again. The
  end is now also noticed when something the agent started, such as a dev server, goes on running. A
  message the agent had not begun on waits first in the queue, for you to send again.

## [0.4.41] - 2026-12-30

### Added

- **Your agents stay up to date by themselves.** Once a day Swarmed now updates the agents you
  installed (Claude Code, Codex, OpenCode, Antigravity, Grok Build and Cursor) and reads again which
  models they offer, so that a new model is there to choose as soon as your agent has it. An update
  through Homebrew waits until no session runs on that agent. Settings, Agents has a new part
  **Updates** that says what was updated, what waits, and what failed and why. An agent whose own
  updates you turned off is left alone, and so is one installed in a way Swarmed does not know. This
  is on: turn off **Automatic agent updates** there, or run `swarmed agent updates off`, to update
  them yourself as before. See [Kept up to date](docs/coding-agents.md#kept-up-to-date).
- **Send photos from your phone.** The plus beside the message box on the phone screens adds photos
  from the gallery or the camera. They are made smaller on the phone, so that a dozen fit into one
  message, and only the picture is sent: where and when it was taken stays on the phone. A picture
  you copied can be pasted into the box as well. If the link to the Mac drops, the photos stay in
  the box. And if Swarmed is updated on the Mac while you choose or take one, the page waits for it
  before it loads itself again. See [On a phone](docs/configuration.md#on-a-phone).
- **Use an agent's view over your phone's whole screen.** On the phone screens, a view an agent
  shows and an MCP server's app now have **Full screen** at their top. Close it with the arrow or
  Back, and it is in its place in the conversation again, with all you did in it still there. If the
  agent needs you meanwhile, the line at the top says so. See
  [On a phone](docs/configuration.md#on-a-phone).
- **Start work from your phone's own screens.** The new tab **New** starts a task in a repository or
  a group, a chat, or another session in a task: write what it is to do and press one button. All
  that is chosen besides, such as the model, the permissions, the role and the branch, stands on one
  line above it, and is changed there. You can go on to something else while it starts, and what you
  typed is kept. If the link to the Mac drops, New says whether the Mac started it. See
  [On a phone](docs/configuration.md#on-a-phone).
- **Search from your phone's own screens.** The new tab **Search** finds repositories, tasks and
  sessions by name, and under those the sessions in which your words were said, closed ones too.
  Press a result to open it, and go back to find the others where they were. See
  [On a phone](docs/configuration.md#on-a-phone).
- **Read what an agent changed on your phone's own screens, and comment on it.** Beside a
  conversation, **Changes** now lists the files the whole task or one turn changed. Press a file to
  read its diff over the whole screen, and a line to comment on it; your comments, in one file or
  several, go to the agent as one message. What the agent asks meanwhile stays within reach, and a
  file that changes while you read it stays as it is until you ask for the newer one. In a group's
  task you choose the repository, and are told of comments that wait in another. See
  [On a phone](docs/configuration.md#on-a-phone).
- **Read what an agent changed from a paired browser, and comment on it.** In the full window, the
  task panel now shows the whole task's changes or one turn's, for a group's task too, each file
  with its diff. Press a line's number to comment on it; your comments, in one file or several, go
  to the agent as one message, or wait in the queue while it works. For a group's whole task, those
  in one repository go as one message. When the link to the Mac drops, what you were reading stays,
  and so do the comments; where the Mac may have got them before it dropped, the line that counts
  them says "maybe sent already". A diff longer than about 400 KB is cut, and the tab says so.
  Committing, pushing, the pull request, and comparing pictures stay on the Mac. See
  [What a paired device can do](docs/configuration.md#what-a-paired-device-can-do).
- **Tidy up from your phone's own screens.** Press a session long, in Tasks or on its card in
  Waiting, or press the three dots of its conversation, and a sheet lets you pin, snooze, rename or
  close it, and put its task away or bring it back. Closing and putting away always ask first there.
  The closed sessions of a task now unfold under it, to be reopened, and a finished task has **Bring
  back** at the end of its row. See [On a phone](docs/configuration.md#on-a-phone).
- **Tidy up from a paired browser.** In the full window you can now snooze, pin, rename, close and
  reopen a session, and put a task away or bring it back. Closing a session or putting a task away
  asks first where it would stop an agent at work. Deleting a session and removing a task, which
  cannot be undone, stay on the Mac, as does pinning a task. See
  [What a paired device can do](docs/configuration.md#what-a-paired-device-can-do).
- **Answer your agents from one list on your phone.** The phone screens open on **Waiting**: a card
  for each session that needs you, where you allow, refuse or answer without opening it, then the
  sessions that stopped with an error and the replies you have not read. Nothing on it moves by
  itself, so no button slips under your thumb: what is answered stays where it is, and what is new
  joins at the end. In a conversation, a line leads straight to the next session that waits. See
  [On a phone](docs/configuration.md#on-a-phone).
- **Screens made for a phone.** A paired browser on a narrow screen now shows a list of your tasks
  and their sessions in place of the window, and a conversation over the whole screen: read it as it
  goes, answer a permission request or a question right above the message box, send, queue and take
  back messages. Everything is large enough for a thumb, and Back closes what is on top. The whole
  window is still there, under the three dots, and leads back from the foot of its sidebar. See
  [On a phone](docs/configuration.md#on-a-phone).
- **Your phone says when it cannot reach the Mac.** A line at the top tells whether the phone is
  offline or the Mac has not answered, and since when, with **Try again** beside it; it goes by
  itself once the Mac answers. Until then nothing that needs the Mac can be pressed, what you write
  stays, and nothing you pressed before is sent later. If the link breaks just as you allow
  something or send a message, Swarmed says that it does not know whether the Mac got it, and looks
  it up as soon as it can: nothing is lost, and nothing is sent twice by itself. See
  [On a phone](docs/configuration.md#on-a-phone).
- **Swarmed finds out whether the Mac got what you pressed.** If the link drops just after you allow
  something, answer a question, send a message or start a task from a paired phone or browser, it
  asks the Mac what came of that as soon as the Mac can be reached. The button says "Checking…" and
  takes no second press meanwhile. Then it is done, or you are told that the Mac did not get it, and
  can press again. Where the Mac no longer knows, Swarmed looks whether it is there, and what you
  wrote stays until it is. See [On a phone](docs/configuration.md#on-a-phone).
- **A page open in a paired browser loads itself again once Swarmed was updated on the Mac.** It
  comes back in the sessions that were on screen. While something you typed there is not sent, it
  waits and says where that is, with a **Reload** button for loading it at once. A question's
  half-given answer now also stays when you open another session or the link to the Mac drops, and
  so does the edit of a waiting message, for as long as its message still waits. A part that
  cannot be loaded, such as the terminal, offers **Try again** and **Reload** in its place instead
  of taking the whole page down, and loads by itself once the Mac can be reached again. See
  [After Swarmed is updated](docs/configuration.md#after-swarmed-is-updated).
- **An architect decides for you, so you can talk to it alone.** What the sessions that work for
  an architect would ask you now goes to the architect: a planner's plan to approve, a step to
  allow such as a commit or a push, a question to answer. It also merges their pull requests once
  the checks are green. You can still answer first, each decision is noted in the conversation it
  was made for, and a request comes back to you, with a notification, if the architect stops
  without answering it or no longer decides it. This is on: turn off **Architects decide for you**
  in Settings, Sessions to be asked everything yourself, as before. See
  [An architect decides for you](docs/coding-agents.md#an-architect-decides-for-you).
- **Agents can push what they fix on a pull request, if you want them to.** Until now, the message
  about failed checks or a conflict always ended by telling the agent not to push. Turn on **Push
  the fixes** in Settings, under Pull requests, and it asks the agent to commit the fix and push it
  to the pull request's branch instead, both in what **Send to this session** writes and in what
  Swarmed sends by itself. It is off by default. With it on, a fix is on GitHub before you have
  read it, and the checks run again, which costs time and may send the next failure. With **Send
  failures and reviews** on too, the two go round without you, until as many failures as you allow
  in an hour were sent in a row without a message from you: then sending pauses and says so, until
  you write in the task or press **Resume**. Whether an agent may push without asking you stays
  with its session's mode, and on a pull request from a fork it is still told not to push. See
  [Pull requests](docs/configuration.md#pull-requests).
- **A phone that unpairs itself is gone from the list of paired devices.** The phone app is not
  released yet. If you built it yourself and unpair on the phone, the phone goes from Settings →
  Remote access and from `swarmed device list` by itself, and there is nothing left to revoke. If
  this Mac does not hear of it, as when it is asleep, the app says so, and you revoke the phone as
  before. See [Unpairing on the phone](docs/configuration.md#unpairing-on-the-phone).
- **See which phone app is too old, before it stops working.** The phone app is not released yet. If
  you built it yourself, Settings → Remote access → Phone app and `swarmed device list` now name the
  version of the app on each phone, and say whether that app or Swarmed has to be updated: at once, or
  in time before a later update keeps the phone out. See
  [Whether a phone app and Swarmed fit](docs/configuration.md#whether-a-phone-app-and-swarmed-fit).

### Changed

- **Settings' long pages are split into tabs.** Sessions, Agents, Appearance, Shortcuts, Skills, MCP
  servers and API keys now have their parts as tabs across the top, as Storage and activity had, so
  that you no longer scroll past one group to reach the next. Every agent has a tab of its own, with
  a tick once it is ready to use. **Find a setting** and the command palette say which tab a setting
  is under, and open it there. If you turned on the phone app, which is not released yet, it has a
  tab of its own in Remote access, with the phones you paired.
- **A time is written as your language writes it.** In American English that is "7:22 PM", and no
  longer "07:22 PM", wherever a limit, a snooze or a session that goes on by itself says when. In many
  other languages nothing changes.
- **The app needs macOS 11 (Big Sur) or later.** A library it is built with uses a part of macOS
  that older versions do not have.
- **A comment on a line is kept as you type it.** There is no Save any more: **Done** only closes the
  box, and emptying it takes the comment away. What is still half written counts among the comments
  and is sent with them. This holds for a task's changes, a file read in the panel and the review of
  a pull request. A task's file or its diff stays as it is while you write on one of its lines, and
  the box says when it may have changed since; it is read again once you are done.
- **The line that sends your comments stands at the foot,** under the changes and under a file read
  in the panel, so that the code you comment on stays where it is as the line appears. In a low
  window, the cards above now leave the changes enough room for it and the box you write in.
- **A comment no longer takes the place of one made on other code at the same line number.** Where
  the code changed since, both are kept, counted and sent, each with the line it was made on, and
  each shows only on its own code. In the review of a pull request, the one whose line reads
  otherwise by now is left out and named before you send, as before.
- **A comment on a file git ignores goes without the line's text from its diff too,** not only from
  the file itself, since such a line can hold a secret. The Changes tab says so above the lines.
- **Put away asks first while work goes on in the task.** It names the sessions that are at work,
  wait for you or left something running in the background, whose agents it would stop. It also asks
  while an interactive helper of the task is open, and says that it is closed and cannot be
  reopened. A task where nothing is under way is put away at once, as before; on a phone's screens
  it always asks. See [Finished tasks](docs/configuration.md#finished-tasks).
- **The question before closing a session says all that it ends.** It now also says when work left
  running in the background stops, and that an interactive helper cannot be reopened, of which it
  said until now that it could be brought back.
- **A paired browser loads Swarmed faster over a slow network.** The Mac now sends the page and
  your conversations compressed: opening Swarmed on a phone takes about 0.7 MB instead of 2.4 MB,
  and a long conversation comes to about a third of its size. What your agents do while you watch
  is still sent the moment it happens.
- **A mode in which an agent asks nothing is chosen on the Mac alone.** That is Bypass, and Auto on
  OpenCode, Grok Build, Antigravity and agents you set up by hand. From a paired browser, a session
  can no longer be started in one or put in one, and a schedule or a watch that starts such sessions
  can no longer be accepted. Where your default is one, what you start from there starts in Ask, and
  a plan you approve there goes on in Ask. A session you set to one on the Mac stays in it. See
  [What stays on the Mac](docs/configuration.md#what-stays-on-the-mac), and
  [SECURITY.md](SECURITY.md#remote-access) for what this does not keep anyone from.
- **`/config permissionMode=…` is no longer sent to Claude Code.** Some versions of it wrote that
  mode into your own settings, for every Claude Code session after, also outside Swarmed. What an
  agent may do without asking is chosen in the session's mode menu. Every other setting goes through
  `/config` as before.
- **The download is about 11 MB bigger.** Swarmed now carries the code by which a phone app will
  reach it from any network. The app is not released, and this code is off: it connects to nothing
  and listens on nothing until you turn it on yourself to pair a phone.
  [SECURITY.md](SECURITY.md#the-phone-app-not-released) says what it does then.
- **In Firefox and Safari, agents' views and MCP servers' apps wait for a press.** Neither browser
  can keep one off the network whole, so one that wants to can send out what is in it. When you pair
  such a browser, it now says so in the view's place and loads it once you press **Show**, which
  holds until you load the page again. In Chrome, and in Swarmed on the Mac, they show by themselves
  as before; a Chrome too old to keep them in asks as well. See
  [What a paired device can do](docs/configuration.md#what-a-paired-device-can-do).
- **Paired devices have the whole width in Settings.** In Settings → Remote access the list stands
  below its label now, with one line for each device under its name. A name or a line that is too
  long is cut, and shown whole as you hover over it. If you turned on the phone app, this is so for
  Paired phones, and Paired browsers look as before.

### Fixed

- **In a paired Chrome, agents' views and MCP servers' apps are kept off the network whole.** The
  limits they had there did not cover every way a browser has to reach it. A view now reaches nothing
  at all, and an app only what its server declared. Swarmed checks that your Chrome keeps to this
  each time the page is loaded. See [SECURITY.md](SECURITY.md#remote-access).
- **In Swarmed on the Mac, agents' views and MCP servers' apps are kept off the network there too.**
  The limits they had did not cover every way either. Swarmed now also turns off two features of the
  web view macOS gives it, and none of the ways we tried gets out any more. Should a version of macOS
  not allow that, each view and app waits for you to press **Show**, and says why.
- **A view you open in the browser stays in its frame.** **Open in browser** now shows an agent's view
  in a sandboxed frame on a page of Swarmed's own, so it can no longer send the page elsewhere. As in
  the window, it keeps nothing in the browser, saves no file and puts up no dialog, and when it is
  printed, a very wide view can be cut at the edge of the paper. A browser cannot be told in a file
  to keep a view off the network whole: [SECURITY.md](SECURITY.md) says what is left.
- **A long view opened in the browser scrolls.** The wheel did nothing there. Now the wheel and the
  keys both scroll it.
- **Links in a view opened in the browser work.** Pressing a web or mail link there did nothing. The
  page now shows the site it leads to and the whole address, and opens it in a new tab once you press
  **Open**.
- **You see where a link in an agent's view or an MCP server's app leads before you open it.** The
  line that asks now shows the site by itself, above the whole address as your browser reads it. The
  address stays as it is until you answer, and a press just as the line comes up or moves does
  nothing, so **Open** opens what you read. While it is in sight, the conversation waits where it is
  and goes on to the latest once you have answered. So it is with **Send**, when an app asks to send
  a message.
- **Links that nobody touched are no longer looked up.** Some browsers look up the names of links
  ahead of a press, and agents write the links in a conversation. Swarmed's page in a paired browser,
  the views in it and a conversation exported as HTML now tell them not to.
- **Extra usage of another subscription no longer stays on show.** After signing in to a Claude
  subscription without extra usage, the coins, the context card and `swarmed limits` kept the
  amount and the monthly cap of the one before. Both now go as soon as Claude Code says that the
  account has none, which it does when it starts for a session and when you press the coins.
- **Back works after you moved about inside an agent's view.** On the phone screens, when a view had
  gone to another place in itself, as one with tabs of its own may, and you then closed it, or the
  conversation, with its arrow, the next Back did nothing. It now closes what is open. In Safari
  before 26.2 and Firefox before 147 it can still take more than one press.
- **A view in a conversation stays as you left it when the connection comes back.** On the phone
  screens, an agent's view or an app loaded again once the link to the Mac was back, and what you had
  typed in it was gone. It no longer does, and the place you read at stays too.
- **What you open just as the link to the Mac returns is no longer refused.** In a paired browser it
  could say "The Mac did not answer." though the Mac was back and about to answer.
- **A page opened just as the link to the Mac dropped gets your look and your prompts once the link is
  back.** In a paired browser it kept the default theme and wording until you loaded the page again.
  Where the link dropped a moment later, it could be your own stylesheet, your layout or your saved
  prompts alone that stayed away.
- **The cards on your phone's Waiting tab are as high as your text size needs, from the start.** With
  larger text set on the Mac, a card could keep the height for normal text as the page opened: what
  the agent asked was cut off, and Allow and Deny were only to be found by scrolling in the card.
- **Changing a session's model or effort no longer undoes a change of its mode made at the same
  moment.** Sent just as you chose another mode for the session, or fast mode, `/model` and `/effort`
  could put the old choice back. They now change the model or the effort alone.
- **Auto mode keeps showing you what Cursor and Codex ask for,** even if a later version of theirs
  names its modes differently. Before, Swarmed would have allowed everything unasked.
- **A session's new title is no longer lost half typed.** Going to another session by a shortcut
  while you typed it dropped it, and so did an error as it was saved. It is now there again as you
  come back to the session, to be saved or, with Esc, dropped.
- **⌘↩ and ⌘⌫ in a comment on a line no longer answer the agent.** While it waited for your
  permission, ⌘↩ in the box of a comment allowed what it asked, and ⌘⌫ refused it, instead of
  closing the box and deleting what you typed. They now stay with the box, in the Changes tab and in
  a file read in the panel. From the message box they answer as before.
- **Comments on a group's whole task name the repository.** The agent works in the folder that holds
  all of them, where a path such as `README.md` did not say whose file was meant. Each path now
  begins with the repository's folder.
- **The Changes tab always shows a file's own lines,** also where git is set up with a diff program
  of its own. Until now the lines could be that program's, and a comment could land on the wrong
  one.
- **One failed read of your projects no longer takes the open conversation off the screen.** In the
  app as in a paired browser, an error stood in its place until they could be read again. It is now
  a line above what you have open, which stays.
- **A task's Android emulator no longer moves to another port although its own was free.** It
  could happen when Swarmed started another program at the moment it looked at the port. The
  emulator then came up under another serial than the one it had.
- **An answer to an old permission request no longer reaches a newer one.** An agent may
  number its requests from the start again each time it is started. A window or a phone that still
  showed a request from before could then allow whatever had that number now, a plan included,
  without anyone having seen it. Swarmed now gives each of these requests an id of its own, and an
  answer to one that is long settled does nothing.
- **The question whether to close a session no longer comes back by itself.** If the session was
  closed elsewhere while you were asked, the question came up again as soon as you reopened it. The
  dialog now also says **Closing…** until the session is closed. If the Mac's answer gets lost, the
  dialog goes, and the list shows whether the session was closed.
- **A snooze that fails after you closed its dialog is no longer lost in silence.** The window says
  what went wrong, as it does for everything else.
- **A task's browser you stop from a paired browser stays stopped if the link drops just then.** It
  was started again as soon as the Mac could be reached.
- **Saving a setting no longer cuts off a paired device now and then.** While a setting was saved,
  the file with all of them was empty for an instant. If Swarmed looked just then, it took remote
  access for turned off, and could cut off a paired device. It could also be that, with the disk
  full, all your settings were lost. The file now changes in one step, and if it cannot be saved, it
  stays as it was. So do the files of your agents, MCP servers, actions and saved prompts, of the
  skills you keep back, of your custom layout and the terminal, and `style.css`.
- **Agents find `gh`, `npx` and your other tools also when Swarmed opens as you log in.** Right after
  the Mac started, your shell could take longer to say its `PATH` than Swarmed waited, and until you
  opened Swarmed again no agent found what Homebrew or a version manager installed. Swarmed now goes
  on asking, and agents get the usual install folders until your shell has answered. See
  [Your shell's `PATH`](docs/configuration.md#your-shells-path).

## [0.4.40] - 2026-12-25

### Added

- **The cards in the task panel fold.** Press the line a card begins with, such as a
  repository's name in a group's task, the pull request's number or what is not committed yet,
  and the rest of the card folds away under it; the card with Files, Changes and Background folds
  to its tabs. What stays open gets the room. A folded card still says what matters: how the
  checks stand, a setup that runs or failed, a commit, a push or a message being written, and a
  `commit` or `push` hook that runs or held your work. What you typed in it stays, and so does
  what you folded when Swarmed starts again: for each task by itself, and for your actions in the
  whole repository. See [The task panel](docs/features.md#from-issue-to-pull-request).
- **Your repository's checks now run before every commit and push, whoever makes it.** Set a
  `commit` or `push` hook in the repository's configuration or in an environment, such as your
  linter and your tests, and Swarmed runs it before each commit in a task and each push from
  it: yours from the window or with `swarmed task commit` and `swarmed task push`, and every
  agent's own `git commit` and `git push`. One that fails stops it. The agent is told why, so it
  can fix it and try again, and you see what the hook printed in the task's panel, where you can
  stop it, send what it printed to the agent, or commit or push anyway. `max_hooks` limits how
  many run at once. An agent can propose these hooks for you to accept. Nothing is written into
  your repository, and its own git hooks still run. A session that is already open is held once
  its agent starts again. See
  [Commit and push hooks](docs/configuration.md#commit-and-push-hooks).

### Fixed

- **Copy link in a session's header has its label in the middle.** The label sat at the top of
  the button, higher than Export's and the other buttons' beside it. It is now centred, and
  Copied and Not copied, shown for a moment after a press, are centred in the same room.
- **A new task's first message no longer shows twice in its conversation.** When a task's setup
  was quick, the message could reach the window both in the conversation it read as the task
  opened and again as it was sent. It was always stored and sent to the agent once; now it shows
  once too.
- **A session an agent starts no longer stops at a skill you kept for yourself.** Claude Code
  runs a skill marked `disable-model-invocation` only when the message calls it as `/name`.
  Agents were not told, so a session started to follow such a skill stopped at its first step and
  waited for you to type the command. An agent now names the skill in `skill` of `spawn_session`
  or `start_task`, and Swarmed calls it for the new session, on any agent, so a flow you started
  can put its steps in sessions of their own. A name no skill has is refused at once. For a skill
  used later on, or by a session that already runs, agents are told how to write its name. See
  [Skills in the sessions an agent starts](docs/coding-agents.md#skills-in-the-sessions-an-agent-starts).

## [0.4.39] - 2026-12-23

### Added

- **Read and answer your sessions from your phone, whatever agent runs them.** Turn on Remote
  access in Settings and pair a phone or another computer on your
  [Tailscale](https://tailscale.com) tailnet with a one-time code or its QR code: in its
  browser you see the sidebar and every conversation as it goes, send and queue messages, answer
  permission requests and questions, stop a turn, and start a task, a session or a chat, for
  Claude Code, Codex, OpenCode and every other agent alike. Agents' views, MCP servers' apps and
  the images in a conversation show there too, each view and app sandboxed in an origin of its
  own from a second port, and you can paste an image into a message. The task panel and
  Settings stay on the Mac and say so, and so do terminals, the task's browser and devices
  unless you turn them on too (below). It listens only
  on this Mac and its Tailscale address, never on your local network, and nothing gets in
  without a paired device's token. Settings lists the devices with when each was last seen, and
  revokes them. `swarmed device pair`, `list` and `revoke` do the same from the command line.
  Off by default, and agents cannot turn it on. See
  [Remote access](docs/configuration.md#remote-access) and [SECURITY.md](SECURITY.md).
- **Remote access with no app open: `swarmed serve`.** On a machine where no window is open,
  such as a Mac mini or a server, `swarmed serve` serves your sessions to the browsers you
  paired, as the app does. While it runs, it also sends schedules, looks for watches, follows
  pull requests and puts finished tasks away, as the app does. It turns Remote access on as it
  starts and says so, and turning it off anywhere stops it serving. Beside an open app it waits,
  and takes over once the app quits. It needs the `swarmed` that Swarmed's release installs: one
  from `cargo install` carries none of the window's files. Agents cannot run it. See
  [Serving with no window](docs/configuration.md#serving-with-no-window).
- **Terminals and the task's browser from your phone, if you turn them on.** A second switch
  under Settings → Remote access, Terminals and the task's browser, serves them to your paired
  browsers too: type into a session's terminal, open Claude Code in one and see its screens such
  as `/usage`, watch and answer interactive helpers, drive the task's browser with what you are
  signed in to there, and start the task's devices and use its Android emulator in the Device
  pane. Shown on the Mac and a phone at once, they are one: the last to show or size them sets
  their size. A paired device can then type into a shell on your Mac, so a lost one is to be
  revoked at once; turning the switch off takes them back from every device within a few
  seconds. Off by default, kept as `remote_shell` in `settings.toml`, and agents cannot turn it
  on. `swarmed serve` says which way it is. See
  [Terminals and the task's browser](docs/configuration.md#terminals-and-the-tasks-browser) and
  [SECURITY.md](SECURITY.md).

### Changed

- **A planner starts a planner for work outside its part.** When a planner finds work that
  needs a branch of its own, such as a separate fix or a follow-up that stacks on its pull
  request, it starts a task with a planner in it, which works for it and reports back to it:
  at once when you asked for that work, and after asking you when it is only its own idea. It
  starts that planner only in a task of its own, never beside itself, where the two would plan
  over each other. Sessions with a role may now work for one another four in a row, so that
  planner can start its implementers under an architect too. See
  [Roles](docs/coding-agents.md#roles).
- **A pull request's failed checks fold away.** When many checks fail, the card listed every
  one of them and what each reported, pushing the rest of the task panel out of sight. Press
  the "checks failed" headline to fold the list down to that line, with Send to this session
  and Log still beside it, and press it again to show it. The fold is kept for each task until
  Swarmed quits.

### Fixed

- **An issue's tasks no longer squeeze its title.** In the Issues view, the tasks started for an
  issue stood beside it, so a few long task names left its title a word wide and very tall. They
  now take a line of their own under the issue, led by "Tasks" so they are not taken for its
  labels, and show their whole names.
- **Searching a Jira source's issues finds the start of a word, a key or an address.** Typing
  `ephe`, an issue's key such as `TEAM-123`, or its address
  (`https://acme.atlassian.net/browse/TEAM-123`) into the Issues view's search showed the
  matching issue for a moment, then emptied the list when Jira answered, since Jira's search
  matches whole words and never a key. Now each word is searched as the start of a word, and a
  key or an issue's address on the source's site lists that issue when the source holds it. The
  list also never shows fewer issues than it matched while you typed.
- **A stack's log shows what was printed, without boxes and codes.** When a stack's `start`
  command printed in colour, as devenv's warnings are, **Show log** drew each colour change as a
  box followed by codes such as `[35;1m`. The log now shows the words alone, and a line drawn
  over itself, as progress is, only as it last read. When the log is long, it begins on a whole
  line. `swarmed task start`, which runs a stack in your terminal, still prints the colours.

## [0.4.38] - 2026-12-22

### Added

- **An iOS Simulator and an Android emulator for each task.** Pick a simulator and an Android
  virtual device once in Settings → Sessions → Devices, and each task gets its own, made the
  first time it is started, from the phone in a session's header, by its agents or with
  `swarmed task device`: the simulator in a window of its own, the emulator in the Device pane
  (below) or a window of its own. What one task installs never meets another's.
  Agents are given its id (`SWARMED_IOS_DEVICE`, `ANDROID_SERIAL`) and told to build and test on
  it and on no other, and XcodeBuildMCP is pointed at the task's simulator. A device is stopped
  when its task is put away, when Swarmed quits and once unused for a while; at most two run at
  once unless you change it, and Clean up lists those of tasks that are gone. Android's quick
  boot is a setting, off by default: about 15 seconds to boot, and nothing lost on a crash.
- **The task's Android emulator, live beside the conversation.** The Device pane, beside the
  Browser pane, draws the task's emulator with no window of its own: tap, swipe, scroll and type
  on it, and press Back, Home, Recent apps, Power and the volume. It opens from the phone in a
  session's header, and by itself when an agent of the task on screen starts the emulator. Its
  pictures are made only while the pane is on screen and never kept, and only plain ASCII text
  reaches it. To keep the emulator in a window of its own, choose so in Settings → Sessions →
  Devices → Show the Android emulator; a change applies at its next start.

## [0.4.37] - 2026-12-21

### Added

- **`swarmed://` links into Swarmed.** `swarmed://open/REPOSITORY` and
  `swarmed://open/REPOSITORY/TASK`, `swarmed://session/ID`, and `swarmed://new/REPOSITORY?q=TEXT`
  (`swarmed://new?q=TEXT` for a chat) open Swarmed on a repository, a task or a session, or fill
  New task with a prompt, from a note, an issue, a message or a script. A link never sends
  anything: its text waits in New task for you to read, and never replaces what you typed. A
  session's header and a task's row offer Copy link, and `swarmed link` reads and writes links.
- **Draw on an image before you send it.** An image pasted into the message box, or attached
  from the task's worktree, has Draw on it: arrows, boxes, a pen and text in the palette's
  colours, and a black box, with Undo. Attach puts the drawn version in place of a pasted image,
  so a black box hides part of it from the agent, or beside an attached file, whose original
  stays attached. Draw on it again opens what you drew, to change it before it goes.
- **Ask before agents open a new site.** Turn it on in Settings → Sessions → Browser, and an
  agent's browser tools open a site on no list in the task's browser only once you allow it, in
  a card in its conversation: once, for the task, for the repository or everywhere, or refuse
  it. The task's own addresses always open, your local network can be asked about or allowed,
  and Settings and `swarmed sites` keep the lists of sites allowed and refused. It guards the
  task's browser, not the agent's commands, which still reach any site.

## [0.4.36] - 2026-12-20

### Changed

- **Building the `swarmed` command on Linux needs Zig 0.17.** Each terminal's screen is now kept
  by libghostty-vt, Ghostty's terminal core, which `cargo install swarmed` builds from source on
  Linux with Zig 0.17 on your `PATH`. On macOS it downloads Ghostty's prebuilt library instead.
  Either way the first build needs the network.

### Fixed

- **A terminal you open again shows what it showed.** Swarmed now keeps each terminal's screen
  as you see it, rather than the last 200 KB of what it printed, which a program that redraws in
  place, such as Claude Code, soon filled with its redraws. Opened again, a terminal shows its
  history, about as many lines as your `scrollback` setting asks for or 16 MB of them, whichever
  comes first, and a full-screen program such as vim or htop as it was, its arrow keys and mouse
  still working and what was behind it there again when it ends.
- **The agent reads your terminal as it shows.** A progress bar or a frame a program redraws in
  place reaches the agent once, as last drawn, rather than once for every redraw, and a screen
  whose rows a program places, such as htop's, arrives as those rows rather than one line.

## [0.4.35] - 2026-12-20

### Added

- **One task across several repositories: groups.** A group names two or more repositories you
  added, such as an API and its web app: **New group…** beside Add repository in the sidebar, or
  `swarmed group add store api web`. A task in it is a task in each repository at once, on one
  branch, their worktrees side by side in one folder, `~/swarmed/<group>/<task>/<repository>/`,
  where the group task's sessions work. Its agent is told each repository's worktree and
  branch, and keeps each repository's work in its own. Each repository's task is an ordinary one,
  listed under it with its own panel for changes, commit, push and the pull request, and set up
  side by side with the others in its own environment, with its own ports; its hooks can use any
  member's port as `{{member.api.port.http}}`. The group task is set up once every member is,
  and **Run setup again** sets up those that failed. Removing or putting away the group task does
  the same to every member, with each one's checks, and a pin on any of them keeps them all;
  removing a group leaves its repositories and their own tasks as they are. A group task cannot
  yet take an existing branch, a pull request or an issue, and New task in the window offers no
  branch to start it from, but `swarmed task new <group> <task> --from <branch>` and an agent's
  `start_task` start each repository's new branch from its own branch of that name. An older
  Swarmed on the same data lists a group as a repository it cannot use; the member tasks stay
  ordinary tasks it can use.
- **A group task's pull requests together.** A group task's panel has a section for each
  repository, with its commit, push and pull request and that pull request's checks, by that
  repository's own git and `gh`; its Changes tab picks a repository by name, and the group task's
  row shows each repository's pull request badge. A member's pull request is drafted linking its
  siblings' pull requests, and opening one adds its link to each sibling's open one too, unless
  you untick it (`swarmed task pr --no-link-siblings`). News of each repository's pull request
  reaches the session you wrote to last of the member's and the group task's, its notification
  naming the repository (`login api#12`), and with Send failures and reviews on, that agent is
  told which repository's worktree to fix it in. `swarmed task pull <group> <task>` prints every
  member's pull request.
- **A group task's turns, rewinds and new tasks across every repository.** A group task's
  session keeps a checkpoint of every repository's worktree with each turn: one turn's changes
  list every repository's files, by repository, and **Edit from here** takes the files back in
  all of them together, or in none, naming the repository that refuses; **Put the files back**
  restores them all. **Who wrote it** in a member task's diff names the group task's sessions'
  turns too. An agent's `start_task` in a group task's session starts a new task in the same
  group, and with `from`, each repository's new branch starts from its own branch of that name,
  as `swarmed task new <group> <task> --from <branch>` does.
- **Read a task's files in the window, and comment on any line.** Pressing a file in the Files
  tab shows it in the task panel, its lines numbered and its code coloured as code blocks are; a
  long file is cut as a diff is, an image is drawn, and anything else is said in words. The icon
  at the end of a file's row still opens it in your editor. A line's number comments on it, as on
  a changed line in Changes, and those comments go to the agent with the diff's in one message;
  a comment on a file git ignores, such as `.env`, goes without the line's text. The file is
  read again when the task's agents change files, and on Refresh. `swarmed task file
  <repository> <task> <path>` prints one.
- **Who wrote each line.** **Who wrote it**, a switch in the Changes tab's head, marks each line
  the whole task's diff adds with the turn that wrote it, in its session's colour, in several
  when sessions were at work at the same time, and plain for a line written between turns, by
  you, a hook or a `git pull`. Pointing at a mark names the session and the turn's first words,
  and pressing it shows that turn. It is read from the checkpoints already kept, so it reaches
  back as far as they do: the latest 50 turns of each session. `swarmed task changes
  <repository> <task> <path> --who` prints the diff with each added line's turn beside it.
- **Changed images compared, changed pages previewed.** In Changes, a changed image is shown as
  images, its diff one press away: side by side, by swipe, with a divider you drag or move with
  the arrow keys, or as an onion skin, with a slider for the new one's opacity. Each version's
  size is said in pixels and bytes, and an added or deleted image is shown alone. A changed HTML
  or Markdown file gets **Preview** beside its diff, of the file as it is now: HTML in the same
  sandboxed frame as an agent's view, loading nothing, and Markdown drawn as GitHub issues are,
  its images as links. An image in a format the window does not draw (TIFF, HEIC, BMP, AVIF),
  one too large to show, and a PDF open in the system's viewer. All of it works for the whole
  task and for one turn. `swarmed task changes <repository> <task> <path> --old` or `--new`, and
  `swarmed session turn-diff <id> <message> <path> --old` or `--new`, write a file out as it was
  or as it is.

### Fixed

- **The context meter moves while Claude Code works.** It showed "–%" through a session's
  whole first turn, and on later turns stood at the last turn's figure until the turn ended.
  Now Claude Code is asked how full its context is as its first turn starts, and the figure
  follows each request it makes as the turn goes on, as Claude Code's own status line does. The
  card's breakdown stays the one from the last report, with what came since as a part of its
  own, **Since the last breakdown**.

## [0.4.34] - 2026-12-19

### Added

- **A context meter in the session's top bar, with when to compact and Compact now.** A small
  bar and percentage at the end of a session's top bar show how full its context window is,
  turning red from 80%. Clicking it, or the status line's context badge (now opened by a click,
  not on hover), opens one card: what fills the window, near what Claude Code compacts,
  **Compact at** to have this session compact at Auto (the window Claude Code picks for the
  model and your account, which can be the model's whole window), 200K, 400K or 1M (passed to
  Claude Code as it starts, so your Claude Code settings stay as they are), and **Compact
  now**, with an optional line for what to keep. Compacting is shown as work under way, Compact now waits for a turn
  under way to end, and every compaction, yours or Claude Code's own, leaves a line in the
  conversation with the tokens before and after. `swarmed session compact` and
  `swarmed session set --compact-window` do the same from a terminal.
- **Every model Claude Code offers, for each account.** The model menus now list what Claude
  Code's own `/model` offers the session's account, not only its four aliases: the aliases first,
  then pinned versions such as Fable 5.1 and Opus 4.8, folded under Pinned versions. Each model
  is shown by Claude Code's name for it, with its description under the pointer, and the effort
  menu offers only the levels the chosen model takes. The list is asked of Claude Code without
  calling a model, kept per account, and read again by itself when Claude Code is updated, or
  when you click **Read the models again** in Settings → Agents. Agents may start sessions on
  any of them, and `swarmed agent models claude` prints them.

### Fixed

- **Switching plan mode with ⌘⇧P keeps fast mode on.** The shortcut turned a session's fast
  mode off as it switched plan mode on or off; now it changes only the supervision, and the
  model, effort, fast mode and Compact at stay as they were.

## [0.4.33] - 2026-12-16

### Added

- **Send a conflict with the base to the agent, as a failure.** When a task's open pull request
  conflicts with its base, its card in the task panel and the latest "conflicts with its base"
  line in the conversation offer **Send to this session**: it puts a message into the message box,
  for you to read and send, asking the agent to fetch the base and merge it in (not rebase),
  resolve the conflicts and push nothing. With failed checks too, the one button puts both in one
  message. This works with sending news by itself off or paused, and nothing reaches the agent
  until you send it. `swarmed task pull <repository> <task> --message` prints the same message.
- **Choose how each kind of notice notifies you, the sound, and mute a repository.** Settings →
  Sessions lists each kind of notice (needs you, finished, stopped with an error, moved its
  worktree, checks failed or passed, reviews and comments, conflicts, merged or closed, a task
  removed by itself, paused by itself) with Sound, Quiet or Off: Quiet puts it in the
  notification centre with no sound and no lit screen. One sound plays for every notice with a
  sound, the system's, none or one of macOS's such as Glass, and Try lets you hear it. The bell on
  a repository's row in the sidebar mutes all of its notices, needs you included, while the Dock
  and the inbox still count its sessions. Nothing changes until you choose, and an agent can only
  propose these changes. `swarmed notify` lists and sets each kind and the sound, and `swarmed
  project mute` and `unmute` do the rest.

### Fixed

- **Jira issues load again.** Atlassian changed the shape of what its server answers, so every
  Jira list, issue and site picker said the answer could not be read. Swarmed also asked
  Atlassian for too few permissions: the site picker said the scope was insufficient, and the
  sign-in ended once its first token ran out. Sign out of Jira in Settings and sign in again to
  get the missing permissions. When Jira refuses a search, as for a project key that does not
  exist, its reason is now shown in plain words instead of raw JSON, and a sign-in that comes
  without a name says "Signed in".

## [0.4.32] - 2026-12-15

### Added

- **Several Claude Code accounts, chosen per repository and task.** Keep a work subscription
  apart from a personal one: add an account in Settings → Agents, under Claude Code, with a
  directory of its own, and sign it in once with the command shown there
  (`CLAUDE_CONFIG_DIR=~/.claude-work claude`, then `/login`). A repository can have a default
  account, the new-task window picks one beside the environment, and a session keeps its task's.
  Its settings, plugins, skills and MCP servers are those of that account, and the usage coins,
  the limit notice and going on after a limit follow each account on its own. From the command
  line, `swarmed account` lists, adds and removes accounts and sets a repository's default, and
  `--account` chooses one on `task new`, `session run` and `limits`.
- **Go on with another account when a usage limit stops a session.** Turn on **Switch account
  after a limit** in Settings, under Storage and activity, and a Claude Code session a limit
  stopped goes on at once on your next account that is not known to be at a limit, `main`
  among them: a new session appears beside it, is handed the conversation and sent "Continue
  where you stopped.", while the first stays as it was. The rest of the work is paid by that
  account's subscription. A worker's new session works for its parent in its place, and the
  parent is told. With **Continue after a limit** on too, switching comes first, and the first
  session still goes on at its reset if the new one's first turn fails, as on an account never
  signed in; when no account is free, the conversation says so and the session waits for the
  reset. Off unless you turn it on, and agents cannot turn it on.
- **Start a task from a Linear or Jira issue, as from a GitHub one.** A repository's issues can
  come from a Linear team, or a Jira project or JQL filter on an Atlassian site, instead of
  GitHub: choose it with **Change…** in the repository's Issues view. Sign Swarmed in to Linear
  or Jira once in your browser, from that view or Settings → API keys under Issue trackers: it
  reads them through their official MCP servers, read only, and keeps the sign-in in the macOS
  Keychain, never handed to an agent. An organisation's Atlassian administrator may have to allow
  it first. The Issues view and New task list and read the tracker's issues, and a task started
  on one records its key: its pull request ends with `Fixes ENG-123` for Linear, which closes the
  issue on merge, and names the key in its title and description for Jira, which links it. From
  the command line, `swarmed issue source` sets where a repository's issues come from,
  `swarmed issue sign-in` and `sign-out` sign Swarmed in and out, and `task new --issue ENG-123`
  takes a key. Watches and `#` mentions still cover GitHub only.
- **Swarmed, the game, has a disk launcher that only the Brood Mother drops.** Beat her and, one
  time in two, she leaves behind a hard-hitting gun with two modes; press F to switch between
  them. In bounce mode its amber disk strikes the first of the swarm it meets, then ricochets on
  to the next and the next, five times at first and up to eleven as your weapon is upgraded,
  every hit at full damage. In pierce mode its blue disk cuts slowly through everything in its
  line, hitting each harder than a bounce, and keeps striking the Brood Mother all the way
  through her. Obstacles stop both. A game you saved before keeps going.

### Fixed

- **Answering the agent goes to the latest message.** Approve plan, Keep planning, Allow, Deny,
  and answering or skipping a question now bring the conversation to its bottom and follow what
  the agent does next, even if you had scrolled up to read what it asked. That holds whether you
  click, press ⌘↩ or ⌘⌫, or answer from the inbox. In the app, clicking Approve plan at the
  bottom no longer stops following.
- **Opening a tool call at the bottom keeps following.** In the app, opening a folded tool call
  or a run of calls for the first time, at the bottom of a conversation, left the view short of
  it, with part of the call below the view, and stopped following what the agent did next. It
  now stays at the bottom, with the opened call in view down to its end, whether you click it or
  open it from the keyboard.

## [0.4.31] - 2026-12-14

### Added

- **Swarmed, the game: restart at any time.** R, or the new restart button over the game, starts
  a new run. During a run, or on the victory screen, the game pauses first and asks whether you
  are sure: Enter restarts, Escape or P go back to where you were. On the title or after game over
  it starts at once, as there is nothing to lose. Your best score is kept either way.
- **A menu bar icon lists what waits for you and what runs.** Turn on **Menu bar icon** in
  Settings → Appearance and an icon in the menu bar shows the Dock's count beside it. Its menu
  lists the sessions that need you, failed or hold an answer you have not read, each with how
  long it has waited, then those at work or with work left in the background, each by its title,
  repository and task; choose one to open it. Open Swarmed, New task and Quit follow. The sac's
  brood circles while anything runs, slowly while only commands run in the background, and is
  gone once nothing does. It is off unless you turn it on, as it shows session titles to anyone
  who sees the screen, and only the first Swarmed on a data directory shows it. macOS only.
  `swarmed inbox` prints the same list from the command line. An agent can turn it on for you
  too.
- **An agent asks for a secret by name, and you type its value into a card.** An agent that needs
  a credential, such as a test API key, asks for it by the variable's name and says why; the
  conversation shows a password field, and Keep stores the value in the macOS Keychain for that
  repository. The value never enters the conversation, so search, forks, the cloud and other
  sessions never see it. Every agent of the repository's tasks gets it as `$NAME` from its next
  start, and the agent that asked is started again so that it has it at once. Every command those
  agents run can read it. Settings → API keys lists each repository's secrets by name, to replace
  or remove, and `swarmed key list|set|rm --project REPO` does the same from the command line.

### Changed

- **Swarmed, the game: the flak cannon reaches further.** Its shells burst twice as far from your
  trooper, and their shards fly a third further, so it hits out to over a third of the screen. It
  still hits hardest up close.
- **Swarmed, the game: the arc caster reaches a third further.** Its lightning strikes the first
  of the swarm from 146 px ahead of your trooper, up from 110 px. How far it leaps on from one to
  the next is as before.

## [0.4.30] - 2026-12-14

### Added

- **Take in a conversation started in a terminal.** **Conversations from a terminal**, a button
  on a repository's row, lists the conversations you began in that repository with Claude Code or
  another agent, and the **From a terminal** card on the new-task screen every Claude Code
  conversation on your machine. The one you pick becomes a session that shows the whole earlier
  conversation and carries it on with your next message. One from a task's worktree is moved into
  that task, and a Claude Code one still open in a terminal is refused until you close it there.
  Claude Code's from any other folder goes on as a copy, and the one in the terminal stays as it
  was: in a new task branched where that folder is, with its uncommitted changes unless you leave
  them out, adding the repository if Swarmed lacks it; in the task whose worktree holds that
  folder; or in a new chat for a folder in no repository. Copies need Claude Code 2.1.223 or
  later. Nothing is written into the agent's files. `swarmed session outside` lists them and
  `swarmed session take-in` takes one in.

### Fixed

- **A conversation at its bottom follows a turn's end and what comes after it.** As a reply
  already was, the line that ends a turn is now followed into view, and so is what arrives after
  it without you sending: a turn the agent starts by itself when a command it left in the
  background ends, or a message from a pull request or another session. In the app the view
  could stop at the turn's end, leave that line below it and show the latest-message button
  though you had not scrolled. Scrolled up, the view still stays where you left it.

## [0.4.29] - 2026-12-13

### Added

- **Memories: read what Claude Code remembers of a repository.** A Memories button under the
  `/memory` screen, and ⌘⇧K, list the memories Claude Code saved for the repository, its
  `MEMORY.md` index first, and show the one you pick. **Open in editor** opens it in your editor
  to fix or delete it; Swarmed writes nothing into them. The folder is the one `/memory` names,
  worked out as Claude Code usually names it until you type `/memory` once. `swarmed memories`
  lists them and prints one.

### Fixed

- **Sending a message goes to the latest message.** A conversation you had scrolled up in now
  goes back to the bottom when you send from its box, sent at once or queued, and follows the
  reply. A queued message that goes in later by itself leaves the view where you put it.
- **A conversation at its bottom keeps following the reply to its end.** It could stop as you
  typed your next message, as the session opened, at a display's scale, or as a notice showed
  above it, and leave the reply growing out of view though you had not scrolled.
- **Voice input hears you through Bluetooth headsets and AirPods.** It heard only silence once
  the headset switched to its call profile as the microphone opened; it now follows the headset
  through the switch. It listens through the input System Settings › Sound names as it starts,
  and moves to the one named then if that input goes away while it listens.
- **Voice input says when Dictation is off.** Apple's recogniser listens only with Dictation on
  (System Settings › Keyboard › Dictation; Siri can stay off), and voice input now says that,
  instead of pointing at the microphone. When the microphone gives only silence, it says that
  and where to look.

## [0.4.28] - 2026-12-13

### Added

- **Voice input: say it into the message box.** A microphone button beside Attach files, in a
  session's box and in New task's, and ⌘⇧M held to talk: what you say goes in at the caret as
  text you can edit, and nothing is sent until you send it. It is recognised on your Mac by
  Apple's Speech framework: the audio never leaves the Mac, and a language with no model there
  is refused rather than sent to a server. macOS asks for speech recognition and the microphone
  the first time you dictate; once allowed, programs Swarmed starts, agents' commands among them,
  can use the microphone too, as in a terminal. Turn it off, or choose its language, in Settings;
  agents can do neither. Voice input needs macOS 13 (Ventura) or later, and is not offered on
  older systems, where Swarmed runs as before.

- **Export a conversation as a file.** **Export…** in a session's header saves what was said as
  Markdown or as one HTML file that runs and loads nothing, to keep or hand on. Thinking, tool
  calls, tool results, terminal output and pasted images go in only if you tick them; what a
  rewind took back never does. `swarmed session export` prints it from the command line.

### Changed

- **No page in Swarmed can use the microphone, the camera or the screen.** Swarmed itself
  refuses them to every page it shows, an agent's view or an MCP app among them.

## [0.4.27] - 2026-12-12

### Added

- **Ask about a session on the side: /btw.** `/btw` and a question in any session's message box,
  or ⌘;, opens a side pane where the session's agent answers from what was said, without tools
  and without adding anything to the conversation: the session's agent never hears of it, and a
  turn under way goes on. Quote an answer into the message box, or keep the side chat as a fork;
  closing the pane stops a question still being answered. Side questions run on the model the
  session runs on, as its agent last said, unless Settings, Agents names a cheaper one per agent.
  `swarmed session btw` asks from the command line, and `--keep` keeps the answer as a fork.

- **Go anywhere, run anything: ⌘K.** A box that goes to any repository, task or session by
  typing part of its name, a branch its worktree was on, or its pull request or issue number,
  closed sessions and put-away tasks included, and runs any shortcut, action, saved prompt or
  setting. It offers only what would do something now; a saved prompt goes into the message box
  without being sent. With nothing typed it lists the sessions you opened last, and its last row
  searches what was said for the words typed. `swarmed find` finds the same places from the
  command line, one line each.

- **Role defaults choose the mode a role starts in.** Settings, Sessions, Role defaults has a
  Starts in menu for the architect, the planner and the reviewer, the roles that change no files:
  plan mode or Auto. Unless you change it, the first two start in plan mode and the reviewer in
  Auto (`supervision` under `[role_defaults.<role>]` in `settings.toml`). Auto counts only on
  Claude Code; on other agents these roles start in plan mode. Agents cannot change it.
- **Failed checks and reviews go to the agent by itself.** Turn on Send failures and reviews in
  Settings, under Pull requests, and a task's failed checks with their logs and what they
  reported, a conflict with its base, and new reviews and comments from people with write access
  and GitHub Apps go to the task's agent without you pressing anything, queued, never into a
  turn. GitHub's text goes to the agent only, marked as data; the conversation shows one line of
  what was sent. The agent is told to fix it in its worktree and push nothing, and nothing is
  replied to on GitHub. Off by default, and at most 3 times an hour per task unless you set it;
  past that it pauses until you press Resume on the pull request, or run
  `swarmed task pull <repository> <task> --resume`.

- **Split view: up to four sessions on screen at once.** ⌥-click a session in the sidebar to
  open it beside the one you are in, and arrange them side by side, stacked or in a grid from
  the first pane's header or with ⌘⇧\\. ⌘\\ goes back to one session and out again, ⌘⇧[ and
  ⌘⇧] move between them, and the task panel and the shortcuts follow the one you are in. An
  agent can open a session it starts beside its own.
- **A session in a window of its own.** ⌘-click a session in the sidebar, or use the button in
  its header, to pop it out into a window of its own, with what you had typed; "Dock back" puts
  it back into the main window. Choosing a popped-out session brings its window forward, and no
  notice is shown while you are looking at any of Swarmed's windows.
- **Send later in New task.** ⌘⌥↩, or the clock in New task's box, starts the task later, at a
  time you pick from the same choices as snoozing or a time of your own. The schedule keeps
  everything New task holds: the prompt, the agent and its setup, the role, the issue, the pull
  request or branch, the environment, attached files, mentions and pasted images, with one
  schedule for each of several agents. `swarmed schedule add --new-task` takes `--role`,
  `--issue`, `--pr`, `--environment` and `--file` for the same.

### Changed

- **Reviewers start in Auto mode.** On Claude Code a reviewer now starts in Auto instead of plan
  mode, so it runs the app, its tests and the task's browser to see a change work without asking
  you about each step. Its rules still keep it from changing files itself. On other agents it
  starts in plan mode as before. To keep reviewers in plan mode, set Starts in to Plan mode under
  Role defaults.
- **A reviewer no longer hands fixes to implementers.** It reports its findings, each with the
  fix to make, to the session it works for, and the planner hands them on. A reviewer starts no
  sessions at all.
- **⌘⌥↩ never sends at once.** In a message box with nothing to send later, such as a chat's New
  task, it now does nothing instead of sending what you typed at once.
- **Swarmed, the game, lets you keep power-ups for when you need them.** Super weapons, shields
  and medkits are no longer used the moment you pick them up: they are kept, shown at the bottom
  left, and used with keys of their own. Hold K or X to fire the super weapon; the beam burns
  down only while you fire it, and your gun fires again as soon as you let go. Press L or C to
  raise a shield and H or Z to heal two pips with a medkit, up to three of each kept; one more
  picked up scores points instead. A medkit at full health is kept rather than wasted, and no
  longer upgrades your weapon or repairs the barrier. A run you left in the middle comes back
  with no shields or medkits kept yet.

### Fixed

- **`serde_json` 1.0.157, for RUSTSEC-2026-0650:** in 1.0.154, JSON crafted around serde_json's
  private RawValue key got past its nesting limit, so such JSON in an agent's or a tool's output
  could overflow the stack and end the app. The key is special only with serde_json's
  `raw_value` feature, which Tauri turns on. 1.0.157 also fixes RUSTSEC-2026-0649 and
  RUSTSEC-2026-0659.

## [0.4.26] - 2026-12-10

### Added

- **Agents can keep a view up to date.** An agent that shows HTML in the conversation can give
  the view a name and refresh it later, when you ask or on a schedule: a Sentry or Loki
  dashboard, a build's progress. The view changes in place, where it was first shown, instead of
  a new copy piling up, and a line where it was refreshed takes you to it. When the agent sends
  only new data, the view redraws itself without reloading, so a sort or a filter you set in it
  stays. Views an agent writes into its reply as `html-view` blocks are not updated.

## [0.4.25] - 2026-12-09

### Added

- **An action's command can run in the background.** Tick "Run in the background" on an action
  that runs a command, such as one that opens an infra dashboard, and its button starts the
  command out of sight instead of typing it into the session's terminal: the message box stays.
  It runs in your login shell in the task's worktree, with no input, and the task's Background
  tab lists it with what it printed and a Stop button, while the session is marked as having
  work in the background. A command that fails at once says so at once. What it prints is
  yours alone: it does not go to the agent. It ends with its session or task, from the app or
  the command line, or when Swarmed quits, with whatever it left running. `swarmed action save --background` keeps one, and `swarmed action run` runs one.

### Fixed

- **Swarmed, the game, shows Q and E to switch guns over the game and when it is paused.** Only
  its title screen listed every key, and a saved game opens paused, past the title, as starting
  again after the end does, so the keys to switch guns were hard to find. The line of keys over
  the game now has them, as well as J to fire, and the paused screen lists every key under how
  to go on, as the title does.

## [0.4.24] - 2026-12-08

### Added

- **Swarmed, the game, has sound.** Shots, rockets and the beam's hum, the swarm popping,
  splatting and crunching as it dies, acid spat, a stinger's warning before it darts, the Brood
  Mother's roar, her wind-up before a charge and her fall, hits on your trooper and its barrier,
  power-ups, and short tunes for a new sector, victory and the end. It is all made by the game
  itself, with no sound files, and plays only once you have pressed a key or clicked in the game.
  To mute it, press M or click the speaker button over the game, which mutes it without pausing
  your game; the game remembers the choice.
- **Swarmed, the game, has a rapid fire power-up.** Each one you take makes your trooper fire
  faster, up to five, when it fires twice as fast, and the top bar shows how many you have, from
  X1 to X5. It is not timed and stays from level to level, but a hit that costs health takes one
  away before it takes a weapon upgrade. It drops more often than any other power-up, on top of
  them: the others drop about as often as before, and from sector 4 on, more power-ups drop than
  did. The bars of what is left of a super weapon and a speed boost are shorter, to make room.
- **Swarmed, the game, has guns to find.** From sector 2 on, now and then a power-up is a new
  gun: a slug gun whose heavy slugs punch through what they kill, a pulse laser that strikes
  everything in its lines at once, a flak cannon whose shells burst into shards at close range,
  hitting hard if you dare to get near, a ripple gun whose shots weave as they fly, and an arc
  caster whose lightning leaps from one of the swarm to the next, even over obstacles. A gun you
  find is yours for the rest of the run; press Q or E to switch between the guns you have, and the
  top bar names the one you take up. Your weapon upgrades and rapid fire count for every gun, so
  switching never loses them, and each gun looks and sounds its own. A game you saved before keeps
  going, with the blaster in hand.

### Fixed

- **What a clean-up deletes leaves its dialog and its card as it goes.** Clean up in Settings
  kept listing what it had already removed, marked Removed or Deleted. Its button offered to
  delete it all again, and the card kept its old count until everything was measured again.
  Each item now leaves the dialog, its card's count and size and the total at the top as it is
  deleted. What could not be deleted stays listed, unticked, with why, so the button waits until
  you tick something; with nothing left, the dialog says so.
- **A diff in the Changes pane has a scrollbar to scroll it sideways.** A line too long for the
  pane could only be read by selecting its text and dragging. Each diff had its bar at its own
  end, often out of view, and macOS hid it until you scrolled. The pane now scrolls sideways as a
  whole, with a bar always drawn at its bottom edge; the file names and notes stay where they are
  as the code moves.

## [0.4.23] - 2026-12-07

### Changed

- **Swarmed, the game, is more of a swarm.** Waves are bigger from the first level on, mostly
  small fry: tiny mites in buzzing clouds and skitters, and no acid-spitters in the very first
  wave. Later levels bring stingers that line up and dart across the screen (a dashed red line
  warns where), hatchers that spawn more mites, husks that nothing breaks and that block every
  shot, and mist that hides what flies inside it. The trooper flies across the whole screen. The
  Brood Mother charges across all of it from level 2, faster each level, and from level 3 a press
  closes in from behind during her fight. The swarm grows tougher level on level, and its colour
  shows how tough: blue, gold, red, then magenta. New power-ups: a speed boost, a beam that burns
  through a whole line for a few seconds, and a load of homing rockets. Power-ups drop less often
  in later levels, and a hit now costs a weapon upgrade as well as health, but every level starts
  with full health, and a health power-up taken at full health upgrades your weapon instead.
  Losing says "You've got swarmed". A game kept from an earlier version starts over.
- **Swarmed, the game, has a barrier power-up.** It puts a blue plate in front of your trooper
  that takes three hits for you, each costing neither health nor a weapon upgrade, and it lasts
  until it breaks, from level to level; the top bar shows what is left of it. While it is
  damaged, a health power-up mends one hit of it and nothing more, and a barrier taken while
  yours is whole scores points instead. The shield that blocks everything for a few seconds is
  still there too.

## [0.4.22] - 2026-12-06

### Added

- **A task notification in your message is drawn as a card.** When you paste or type the
  `<task-notification>` text Claude Code writes as background work ends, as you might from
  claude.ai or the Claude app, the message shows how the task ended, its summary and the usage
  it reports, instead of the raw tags. Its other fields and the text exactly as sent are under
  **Details and raw text**, to read and copy. It is still your message, marked as before, and
  nothing in it is acted on; text that is not a whole notification shows as it was.
- **Your own issues are marked.** In a repository's Issues and on New task, an issue assigned
  to you says "assigned to you" on its row and one you opened says "by you", in the accent
  colour, and an issue you opened says "opened by you" at its head. `swarmed issue list` ends
  each row with the same. Swarmed asks your `gh` for your GitHub login once while it runs, the
  first time there is an issue to mark; signed out, or without `gh`, no issue is marked and
  nothing else changes.
- **Issues say how many comments they have, and a list how many issues there are in all.** In a
  repository's Issues and on New task, each issue's row ends with its comment count, and the
  count beside the heading, or New task's **All**, says how many issues the filter picks even
  past the 50 a list holds, with a line under the list saying how many of them are listed.
  `swarmed issue list` ends each row with the count and says the same under a list. The counts
  come in one query of your `gh` after the list, never with what the comments say; when GitHub
  cannot give them, the list is shown as before, without counts.
- **The inbox says how long each session has waited.** In ⌘I, each session that asks, failed
  or holds an unread answer says for how long ("20 min", "2h"), with since when in full under
  the pointer. On New task, the sessions to pick up again after the ones that wait for you are
  listed the one you worked in last first, across repositories, instead of in the sidebar's
  order. `swarmed session list` ends each row with when the session was last active and how
  long it has stood as it does. A session made by an older Swarmed on the same data counts from
  its last activity until its status next changes.
- **Saved prompts have a label and an order.** In Settings → Prompts, give a prompt a few words
  as its label and move it up or down with the arrows. New task's chips show the first few in
  that order, each by its label, or by `/name` when it has none, and the `/` list shows the
  label beside the name. `swarmed prompt` lists, saves (`--label`), moves and removes them, and an
  agent asked to keep a prompt can give it a label too. A prompt saved again or renamed keeps its
  place; a new one goes last.
- **Schedules and watches show how each run went at a glance, and a closed session is one click
  from running again.** In Schedules and watches, a schedule's last run and each run a watch
  started are marked in the colour of how they went: green went, blue waits its turn, sand was
  skipped or missed, red was not sent or failed. One paused because its session was closed
  offers **Reopen and resume**, and why one is paused is worded in your chosen style, as is the
  line that says one was paused. `swarmed schedule list` and `swarmed watch list` say the same
  as before.
- **Ask for a review from the merge dialog.** While a pull request waits for an approving
  review, **Ask for a review…** on its review row lists who can be asked: GitHub's suggested
  reviewers first, then the people the repository can assign, found by typing part of a login or
  a name, and marked when they are suggested or asked already. Choosing one asks them through
  your own `gh`, as you; the row then says whom you asked, and if GitHub refuses, its own words
  are shown. The list is read only when you open it, and always ends with opening the pull
  request on GitHub instead. `swarmed task review` does the same from the terminal, and can ask a
  team (`org/team`).
- **Go on with a session that stopped with an error.** When an agent exits with an error, an
  overloaded API say, **Go on** on its card in ⌘I, or under the line in the conversation that
  says how it stopped, starts the agent again on the same conversation and tells it "Continue
  where you stopped.". The message says it was sent when you chose Go on, never as typed by you.
  It is refused for a closed session and while another Swarmed runs the session. `swarmed session
  go-on` does the same from the terminal.
- **Checks a branch rule requires are marked.** On a task's pull request, each check a rule of
  the repository requires says "Required", and a build matrix says how many of its jobs are. The
  merge dialog names the required checks that have not passed, or says no rule requires the ones
  that failed, so you know before you force a merge whether GitHub will refuse it. `swarmed task
  pull` ends a required check's line with `required`. It is read through your `gh` each time you
  read the pull request (opening the task's panel or the merge dialog, merging, asking for a
  review), never on a timer; until then a check says nothing either way.
- **A failed check says what it reported.** Under "Test failed" on a task's pull request, and on
  the failed check's row, Swarmed shows the line the check reported, such as "2 of 148 tests
  failed in auth/session.test.ts": the check run's title or summary, else its first failure
  annotation. Your `gh` reads it only when the panel shows the failure, once per commit, and
  never on a timer; a line says so while it reads. It is shown as plain text, never kept, and
  never sent to an agent: **Send to this session** puts in what it did before. A commit status
  or another CI's check has none. `swarmed task pull --summaries` prints the same.

### Changed

- **Saved prompts stay in the order you keep them in,** no longer sorted by name. A key
  `templates.toml` does not know, or a prompt in it that cannot be read, now costs only itself
  where it used to keep every prompt from being offered: it is named with the rest of what
  Swarmed cannot understand, and written back as it was. A file that is not TOML is kept as
  `templates.toml.unreadable` before a prompt is saved over it.
- **Also run on… finds agents and models by typing.** On New task, the other agents and models
  to send the same prompt to are found by typing part of an agent's or a model's name, as
  branches are, instead of being scrolled through in one long menu. Each choice names its agent
  as well as its model, so the same model under two agents is told apart, and an agent's
  default says it is its default. Choosing one adds it over the box as before.

### Fixed

- **The count at the top of the sidebar opens what it counts.** It counts exactly what the
  inbox lists, so it no longer says "1 unread" for a session whose agent is at work again, or
  one in a task put away, and then opens an empty inbox. It leaves out the session on screen,
  whose answer you read as the window comes forward, so a click on the count no longer makes it
  vanish instead of opening the inbox. A session whose agent stopped with an error counts as
  needing you, as the inbox lists it. The Dock's count is unchanged.
- **The up arrow offers only what you typed.** The message Swarmed sends when a usage limit
  resets, or when you choose Go on, is no longer recalled into the box as if you had typed it.
- **New task's issues card no longer pops in.** While Swarmed asks GitHub for a repository's
  issues, the card stands at its full size with placeholder rows and says "Asking GitHub…", and
  the issues take their place without moving anything on the screen. When there are none, or
  they cannot be listed, the card keeps the same size and says why. An issue's long title keeps
  to one line and shows in full under the pointer, so the card no longer grows.
- **More places hold their room while they load.** New task's branch chip, the Issues view, the
  pull request lists, the Background tab, the terminal of what a command printed and the
  built-in MCP servers show placeholders at the size of what comes, so nothing jumps or rewraps
  when it arrives. The branch chip keeps one width whatever branch it shows: a longer name is
  cut short, and shows in full under the pointer.
- **The Swarm dictionary explains the castes and many more of the swarm's words.** Settings →
  Swarm dictionary now has Caste and the four castes (Queen, Broodkeeper, Worker and Sentinel),
  each with its plain role and what it is for, found by its sidebar short form too, such as
  "guard". It also explains many words it left out: usage (Hunger, Borrowed biomass), what a
  session or something left running is doing (Foraging, Returned, Culled), the stack's states,
  Serves and Serving it, Sealed, Hibernating and Rouse, Split this spawn, Rewind to here, New
  brood, Found a colony, Molt complete and more. A word that stands for two things, such as Cull
  for deleting a session and for stopping what was left running, is explained for each.

## [0.4.21] - 2026-12-06

### Added

- **The status line's badges can have colours again, from the custom layout.** Its new
  `status_line` gives every badge a colour, each piece one of its own (the branch, the model,
  the cost and the rest), a script's values theirs in turn, and what the badges are drawn on, in
  dark and in light; `tinted` washes each badge in its own colour. The docs give the colours the
  badges had before 0.4.20. Each colour has to be readable on its badge, as a sidebar level's
  has to be on its row. See [The custom layout](docs/configuration.md#the-custom-layout).
- **Swarmed, the game, on New task.** With swarm words (True swarm or Weak swarm in Settings →
  Appearance), a pixel trooper over New task's heading fights off a few swarmers each time it
  opens. Click it to unfold a sideways shooter: waves of swarmers, power-ups for health, a better
  weapon and a shield, and a boss at the end of each level. Arrows or WASD move, Space fires, P
  pauses. It pauses by itself when you fold it, click into the box, switch windows or start a
  task, and goes on only when you say so. Your best score and the game in progress are kept on
  this machine: after a restart, the game comes back where you left it, paused.

## [0.4.20] - 2026-12-05

### Changed

- **The session view, the sidebar and the task panel, redesigned.** Under a session's title, how
  it is doing, what it left running, its agent and the menus for its role, whom it works for and
  cloning it sit in one row of chips. A permission request is a card, with the question beside a
  shield, Allow first, and the shortcuts on Allow and Deny. Your messages have Copy, a finished
  tool run says Done, and code blocks name their language. The task panel holds its parts in
  cards: your actions with the stack, committing with comparing, and the pull request with
  putting the task away. A pull request shows its review as a chip and its checks as counts over
  a bar; unfolded, they come by workflow, a build matrix as tiles, with filters, and a find box
  when there are many. A failed check is set apart, with a way to send it to the session and one
  to open its log, and Guide, Merge… and Put away share one row. Checks still running are drawn
  in blue, the colour of work going on, in the sidebar's badge too, which also shows a mark for
  how its checks stand. The sidebar's New task button shows its shortcut, and its foot has icons.
- **Dialogs and the settings, redesigned.** Every dialog has a roomier head, with an icon where it
  helps, and its buttons in a footer set apart. New task lists your saved prompts, the
  repository's open issues and the sessions to pick up where you left off. The issues dialog
  filters with one press and colours labels by meaning. A question shows its steps and your
  answers so far, and the merge dialog asks when and how to merge in one place. The inbox (⌘I)
  says what each session asks, and allows a plain tool request from its card, with Allow or ⌘↩,
  without opening the session. Rewind shows the whole message and the turns that go with it. The
  settings have their menu in groups, with Find a setting, Storage and activity is in five parts,
  and schedules and watches are easier to scan.
- **The task panel's top scrolls when it is taller than the window**, with a pull request's
  checks unfolded in a short one, so that putting the task away and the tabs below stay in reach.

### Fixed

- **Pull request lists load in repositories with many checks.** With dozens of checks on each
  pull request, GitHub gave up on a list after ten seconds and it came back empty with a 502 or
  504. A list now asks GitHub for counts of each pull request's checks separately, which it
  answers in a second or two, and if only that fails, the pull requests are listed with a line
  saying why their checks are missing. A list's counts leave out cancelled runs and count every
  attempt of the others, so a check run again after failing still shows its failure there; a
  pull request you open shows each check as it stands. `swarmed pr list` prints the same counts
  in a last column, and says why when they could not be counted.
- **Pull request lists hold the 50 latest changed.** A list asked GitHub for the 50 newest
  opened and only then put the latest changed first, so in a repository with more than 50 open
  pull requests, an older one that changed today could be missing. Review requested, Mine and
  All open, in the window and in `swarmed pr list`, now each hold the 50 that changed last.
- **Numbered lists show numbers past 9 whole.** A numbered list in an agent's reply, or in other
  text Swarmed formats, left room for one digit, so numbers of two digits or more were cut at its
  edge: "19." showed as "l9.". A list now has room for its widest number, past 99 too.

## [0.4.19] - 2026-12-05

### Added

- **Review pull requests in the window, other people's included.** The pull request button on a
  repository's row, or ⌘⇧U, lists its open pull requests: those awaiting your review, yours, and
  all of them. Pick one to read its description, conversation and files, with the threads
  already on its lines, and mark files viewed as on GitHub. Comment on lines as on a task's diff,
  then send the comments as one review with a summary and Comment, Approve or Request changes; if
  someone pushed since you read it, Swarmed says so instead of sending. Reply to threads, and
  start a task on a pull request's branch with the comments you pick as its first message, which
  you read before sending; one from a fork gets a copy of its branch, with no remote added.
  Everything goes through your own `gh`, and the command line has it too: `swarmed pr list
  --requested`, `pr show`, `pr review`, `pr reply`, `pr viewed` and `task new --pr`.
- **A guide to a pull request, written by an agent.** The Guide tab of the Pull requests view,
  or the Guide button on a task's pull request, has an agent read the diff and the pull request's
  own text and lay out the order to read it in: stops with the lines each points at, Look closely
  where a maintainer has to decide, the mechanical changes grouped apart, and every file it did
  not cover listed. Step through it with Next and Back (⌘⌥→, ⌘⌥←), comment on its lines into the
  same review, and ask about a stop in the task's session or a new chat. The agent gets no tools
  and no worktree, and is told the pull request is data, not instructions. A guide is written
  only when you ask, kept for you alone, and said to be out of date once someone pushes. Pick the
  agent and model under Settings → Agents; `swarmed pr guide` prints it.
- **Find the branch to start a task on by typing.** New task's branch menu now opens a box to
  type in: any part of a branch's name finds it, in any case, such as `vat` for
  `feature/vat-export`. ↑ and ↓ move through what matches, Enter or a click chooses, and Esc or
  clicking elsewhere closes the menu with the branch as it was. Starting on a new branch from the
  base is always offered, and the menu says while it is still reading the branches and when none
  matches.
- **A pin keeps what it is on.** A pinned session can no longer be closed or deleted, and a
  pinned task, or one with a pinned session, can no longer be put away or removed, until you
  unpin it. That holds for you, for an agent closing a session it started, for the rules that
  put tasks away and remove them, and for Clean up, which no longer lists such a task. Nothing
  takes a pinned one along either: a repository holding one is not removed, and a session is
  not closed with those that work for it, nor a task put away with the sessions of other tasks
  that work for its own, while one of those is pinned. The buttons that would do it are off and
  say to unpin first, and a refusal leaves every agent and stack running as it was.
- **Open a session's claude.ai artifacts from its header.** Once a Claude Code session has read,
  published or opened an artifact, an artifact button appears first among the buttons above
  its conversation: a menu of every artifact the session worked with, the latest first and by
  title, that opens the one you choose in your browser. It is still there when you come back to
  the session later, with no need to find the link in the conversation.

### Changed

- **Long messages in a conversation fold to three lines.** Your own messages and those another
  session leaves, including ones from a schedule, a watch, claude.ai or a usage limit's reset,
  show their first three lines as drawn under where they came from, so a long prompt no longer
  buries the work after it. **Show all** under one opens it whole and **Show less** folds it
  again; each stays as you left it while the conversation goes on and when you come back to the
  session. A message that fits shows as it is.
- **Storage and activity lists models and worktrees folded.** In Settings, the cost of each
  model and the size of each worktree are each folded under one line, closed whenever the
  settings open, so the totals, the chart and the other figures read first. The worktrees' line
  still says how many there are and what they take up together. Click a line, or press Enter or
  Space on it, to open its list.

### Fixed

- **A clean-up shows how it goes, and cannot be started twice.** Clean up in Settings now says
  what a clean-up is deleting and how far it has come, with a bar, and the dialog marks each
  item as it goes. Closing the dialog or the settings no longer hides it: it goes on, and
  reopening either shows where it is. Once it ends, both say how it ended: everything deleted,
  or what was not, with why, or why it did not go ahead. One clean-up runs at a time, so a second
  click while one runs no longer starts the same removals over again.
- **Tasks put away count all of their size in Clean up and Storage and activity.** With dozens
  of large worktrees, measuring every one at once ran each past its time limit, and the ones not
  measured were silently counted as nothing: hundreds of gigabytes could show as a fraction of
  that. Folders are now measured a few at a time, each measured once when both lists ask for it,
  and one that still is not measured in time is said as not measured instead of counted as
  nothing. `swarmed cleanup` shows the size of such a folder as `?`.
- **Removing a task deletes its browser's cache too, on macOS.** Chrome keeps the cache of a
  task's browser apart from its profile, in `~/Library/Caches/swarmed/browsers/`, and removing
  the task left it behind: hundreds of megabytes over a few dozen tasks, which Storage and
  activity did not count. The cache now goes with its task, the Browsers figure counts it, and
  Clean up lists the caches earlier versions left, also where the profile is already gone.
  Tasks put away keep theirs, as they keep their profiles.
- **Analytics no longer shows an agent's unreported cost as free.** Turns that report no cost
  (Codex, Cursor and Antigravity never report one) used to add $0.00 to the cost figures and the
  activity charts. They are now left out and counted apart: a model whose agent said none reads
  "not reported", and a figure that covers only some turns says how many, and whose are missing.
  A turn of an agent that said nothing new of its cost no longer counts as costing nothing either.
  `swarmed costs` says the same, "not reported" or how many turns a sum covers, and
  `swarmed analytics` has a last column more, `priced`, with how many of the turns said what
  they cost.
- **Grok Build's turns are priced where it says what they cost.** What Grok Build says a turn
  cost, the turns it takes up by itself included, now counts in the cost figures and charts. It
  says one only where xAI priced every call in the turn, which it often does not on the
  `grok login` sign-in: a turn priced in part, or not at all, reads as not reported.

## [0.4.18] - 2026-12-01

### Added

- **What the model thought shows in the conversation, folded.** Claude Code's thinking, where
  the model shows it, and the thoughts an ACP agent such as Cursor or Codex sends apart from its
  reply show under a **Thought** line you press to read. A reply that starts with reasoning in
  tags of its own, such as `<think>` or a `<contemplator>` your own rules ask for, shows that
  part folded the same way, and the reply out of its `<final_answer>` tag.
- **Choose the model Cursor and OpenCode sessions start on.** When a session picks no model,
  Swarmed starts Cursor and OpenCode on a default of its own, the first model listed. Settings →
  Agents now marks that default, and clicking another model makes it the default, say when
  Cursor's Auto routes to a model your account refuses. Reading Cursor's models again keeps your
  choice for as long as Cursor still offers it. `swarmed agent default ID MODEL` does the same
  from a terminal.
- **Remove every task put away at once, from Settings → Clean up.** Tasks put away keep their
  worktree, and with it whatever was built there, which can come to gigabytes each. Clean up
  now lists them with their size and removes those you tick, all ticked to begin with, as the
  forced **Remove…** with the branch does. A task with uncommitted changes is listed apart and
  goes only if you tick it, and a branch with commits found nowhere else is kept and said.
  `swarmed cleanup put-away --delete` does the same from a terminal. Storage and activity shows
  what the worktrees of tasks put away take up in a line of their own, where they were mixed in
  with the others before, and `swarmed usage` marks each of them `put away` in a column more.

### Changed

- **A long list of an agent's models is folded in Settings → Agents,** under one line that says
  how many there are and which is the default. Cursor lists some fifty; a short list stays open.

## [0.4.17] - 2026-11-30

### Added

- **Claude Code sessions read and publish claude.ai artifacts.** Swarmed now starts Claude Code
  with its `Artifact` tools turned on (`CLAUDE_CODE_ARTIFACT=1`), which it otherwise offers only
  with its own screen, where your account offers them. Untick claude.ai artifacts in Settings
  to turn them off.
- **Interactive helpers, for tools Claude Code has only on its own screen.** A Claude Code
  session can start a helper that runs Claude Code in a terminal you watch and answer in its
  session's place, for such a tool: `Artifact` where it is not offered headless. The sidebar
  shows when it waits for you, the session that started it gets only the report it sends, and is
  told if it stops without one. Nothing of its screen is given to an agent.
- **Grok Build's sub-agents, shown apart from the conversation.** A sub-agent Grok starts shows
  under the call that started it, whether it runs in the background or Grok waits for it: open
  it to read what it says and does. It is listed in the Background list and marks the session
  while it works, and shows what it handed back once Grok says it finished. Swarmed cannot stop
  one.
- **Cursor's CLI as a known agent.** Install it from Settings → Agents or with
  `swarmed agent install cursor`, and sign in once with `cursor-agent login` in a terminal, or
  store a Cursor API key in Settings → API keys, which reaches it as `CURSOR_API_KEY`. Swarmed
  runs `cursor-agent`, never `agent`, a name Grok Build's installer takes too. Ask and Auto run
  Cursor in its agent mode, where edits go through and it asks before shell commands and MCP
  tool calls; Plan runs it in its plan mode, and you approve its plan in the conversation as you
  do Claude Code's, after which Cursor carries it out in the same turn. Its models are asked of
  Cursor, Auto first, and each session sets its model as it starts, then the nearest effort and
  the fast option the model offers. Cursor keeps one model choice for all its sessions, and the
  effort and fast mode last set for each model, so choosing them in Swarmed also changes what
  `cursor-agent` starts on in your terminal; a session that does not ask for fast mode has it
  turned off, so it never carries over at its higher price. Its sub-agents show under the call
  that started them, it carries its own conversation on after a restart, it gets the other
  agents' MCP servers and skills, and the servers in its `~/.cursor/mcp.json` and the skills in
  `~/.cursor/skills` reach them. Not available: Cursor's own auto-review, which it ignores over
  ACP, and token and usage figures and the text an MCP tool returned, which Cursor does not
  send.

### Changed

- **A task or session is named by the agent it runs on.** Names used to come from Claude Code's
  Haiku whatever the agent, so a task on Codex was left with the start of its prompt once Claude
  Code's limits were reached. Now each agent names its own, with its own login, on its default
  model or on the one you choose for it in Settings, in its own section under Agents
  (`naming_models`). Claude Code names on its default model too, no longer on Haiku: choose
  Haiku there to keep naming quick and cheap. `swarmed task name` takes `--agent`.
- **Ask before commands no longer runs an ACP agent in a mode named `ask`.** It takes the
  agent's read-only mode, else its default, else its agent mode: an `ask` mode, such as
  Cursor's, may only answer questions and refuse to change anything. An agent that has none of
  these stays in the mode it starts in.
- **Never ask (`bypass`) now runs an ACP agent in its agent mode** when it has no full-access
  mode, where before it was left in the mode it was in, so that leaving plan mode never leaves it
  planning. Swarmed allows every request it sends, as before.

### Fixed

- **Worker replies left waiting by a long orchestrator turn.** An agent that kept one turn
  open while it polled its workers never got their replies, which waited in its queue until
  the turn ended. Agents are now told plainly to end their turn when only other sessions' work
  remains: messages still arrive when a turn ends, one at a time. An agent that polls a worker
  with `read_session` anyway now also gets what that worker sent it and still waits, up to
  five messages at a time, which then count as received and do not arrive again; they are not
  added to the conversation beyond the tool's answer. Only the agent's own call hands them
  over: one its sub-agent or a script makes gets the conversation alone. `list_sessions` and
  `read_session` also say how many messages wait and from whom.

## [0.4.16] - 2026-11-29

### Added

- **Grok Build, xAI's coding agent, as a known agent.** Install it from Settings → Agents or
  with `swarmed agent install grok`, and sign in once with `grok login` in a terminal: an xAI
  API key is not enough. Swarmed starts it in its ask mode and answers its requests by the
  session's supervision, sets its effort, shows the tokens each turn used once it ends, and
  carries its own conversation on after a restart. It gets the other agents' MCP servers, the
  browser ones pointed at the task's Chrome, and its own servers and skills reach the other
  agents. A command it leaves running in the background is listed in the Background list and
  marks the session until Grok says it ended, with its exit code, and the turn Grok then takes
  up by itself ends as soon as Grok says it is done. Not shown yet: its sub-agents apart from
  the conversation.
- **An agent can reopen a closed session it started** when work for it comes back, such as
  a fix round on the pull request it opened, instead of you finding the session and reopening
  it by hand. `list_sessions` now also lists the closed sessions it started that still work for
  it, with who closed each, and `send_message` with `reopen` brings one back: its agent goes on
  with its conversation as it was and the message in it, and a task that was put away comes back
  with it. It works whoever closed the session, you too, never for one that works for another
  or that it did not start, and only while Workers per session leaves room. In plan mode you are
  asked first, as for starting a session. A plain message still never reaches a closed session.

### Fixed

- Removing a schedule or watch in the desktop app now asks you to confirm its prompt and
  destination before stopping future runs.
- **repolore no longer waits on an empty old server.** After your old setup went to the Trash,
  an app that still had repolore registered when it started, such as Claude Desktop, could
  bring the old shared server back with nothing in it. The built-in kept waiting for that server
  as long as the app ran. A server with no setup and no index has no model to load, so the
  built-in now goes on without waiting for it.

## [0.4.15] - 2026-11-29

### Added

- **Codex subscription usage.** Codex sessions show the plan's usage and remaining weekly
  allowance through the coins button and context card. Opening the overview or pressing
  **Ask again** refreshes it using your signed-in Codex CLI, without a model turn. Figures
  stay separate from Claude Code's. `swarmed limits --agent codex` reads the last figures;
  add `--refresh SESSION_ID` to request fresh ones.
- **Propose changes to a plan.** Open the session's message box from a plan approval prompt,
  keep your draft, and send feedback to discuss revisions. The session stays in plan mode
  until you approve the plan, with its role restrictions still in force.
- **Schedules.** A prompt sent at a time, or again and again, while you are away: a dependency
  check every Monday, the flaky tests every night, a nudge to an agent at 9:00. The clock beside
  New task lists your schedules and adds one: once at a date and time, every few hours, daily,
  or on the weekdays you choose, in local time; into a session, into a new session of a task
  each run, or, for a one-off, into a new task. Each row says when it runs next and how its last
  run went, with Pause, Run now, Edit and Remove. **Send later…**, the clock in a session's
  message box (⌘⌥↩), makes a one-off of what you typed. A scheduled prompt waits its turn behind
  a busy agent; a run due while the previous one is still busy, or missed while Swarmed was not
  running, is skipped and counted, and a one-off more than a day late is not sent. The
  transcript marks what a schedule sent, and ↑ in the message box passes over it.
  `swarmed schedule add|list|pause|resume|run|remove` does the same from the command line.
- **Watches.** Start a prompt when something happens on GitHub: a workflow run fails on main,
  someone opens an issue labelled `bug`, or a pull request that is not yours. The clock beside
  New task, now **Schedules and watches**, lists them and adds one: what to look for in which
  repository, your prompt with places such as `{{issue.title}}` filled in from what GitHub says
  (always marked for the agent as data, never as instructions), and where it goes in that
  repository: a session, a new session of a task, or a new task, which for an issue closes it
  when its pull request merges. Only what appears after the watch is made counts, each item
  once. The app asks your own `gh` every few minutes and listens on no port; a watch starts at
  most 3 runs an hour unless you set it, then pauses itself and tells you. The transcript marks
  what a watch started. `swarmed watch add|list|pause|resume|remove` does the same from the
  command line, and an agent can only propose a watch for you to accept.

### Fixed

- Session tools keep working when another Swarmed instance starts or quits. If a helper
  cannot reach Swarmed, its error includes the operating system's reason.
- Permission prompts show the full action details the agent supplied, including commands,
  working directories, file changes, and MCP arguments. When details are unavailable, the
  prompt now says so.
- Long activity messages in the transcript now fit on one line with an ellipsis, keeping the
  working indicator and running token count visible.
- Long tool titles and commands fit on one line in collapsed calls and groups. Open a row to
  see its full title, or open an individual call to see its full input and output.

## [0.4.14] - 2026-11-28

### Added

- **Snooze a session.** Not now, but not done either: press ⌘⇧D, the clock on a session's row
  or the one in its header, and choose in 1 hour, this evening, tomorrow morning, next Monday
  or a time of your own. The session leaves its task's list, the inbox and the Dock's count,
  and waits in a Snoozed fold under its task, with its time and a Wake button. Its agent keeps
  running. It comes back by itself at its time, and earlier when you write to it, it asks for
  something or it fails; a turn that ends well, or a message another session leaves it, does
  not wake it. A task whose last session you snooze folds, and unfolds when one wakes. The
  morning's and the evening's hours are in Settings → Sessions → Snooze times.
  `swarmed session snooze <id> --until <time>` or `--for <duration>`, and
  `swarmed session wake <id>`, do the same from the command line.

### Fixed

- **Several questions at once can be answered.** When an agent asked several questions
  together, a click anywhere, on one of the answers too, could make the whole card vanish
  until the session was opened again, so the questions could not be answered. The card now
  stays until it is sent.

## [0.4.13] - 2026-11-28

### Added

- **Snapshots keep up with the base branch.** Name the files your dependencies are pinned in,
  such as `snapshot_keys = ["pnpm-lock.yaml", "composer.lock"]` in a repository's config or an
  environment's **Dependency files**, and once they change on the base branch, the next task
  started from it is kept as the snapshot in place of the old one, so new tasks stop
  reinstalling more each week. Its setup says so. A task started from another branch or a pull
  request's never replaces one. The snapshot list in the app and `swarmed snapshot list` say
  when a snapshot is behind the base. Without the key, nothing changes.
- **Done tasks can remove themselves.** In Settings → Finished tasks, **Remove when put away**
  takes a number of days: a task put away that long ago is removed by itself, as a forced
  **Remove…** does, so done tasks stop piling up on disk. Its worktree, its sessions and your
  notes on it go, and uncommitted changes in it are lost, which the field warns of; its local
  branch is kept if its commits exist nowhere else, and a remote branch is never touched. It
  never happens while work goes on in the task, only the app does it, and a notification and a
  line in the window say which task went. 0, the default, never removes.
- **Codex, OpenCode and Antigravity say the tokens a turn used.** Once one of their turns
  ends, the line where it ends says what it used, counted as a Claude Code turn is, and so do
  `swarmed session send` and the status line's **Tokens** piece. They still count nothing while
  they work.

### Changed

- **Commands left running are flies.** While only commands run in a session's background, a
  small faint fly for each (up to three) now drifts round its mark, each at its own pace, in
  place of the dashed thread that seemed to stand still. With reduced motion turned on in the
  system, it is a still ring as before.
- **Swarmed built-in folds away.** In Settings → MCP servers, the Swarmed built-in block is
  folded, as each agent's own servers are, and its heading still shows each built-in's state.
  A dot pulses on it while something inside runs.

### Fixed

- **A failed install of the built-in repolore says why.** It said only "exit status: 1"; now
  it says what the installer said. When a cooldown in your uv configuration (`exclude-newer`)
  hides the repolore Swarmed needs, it says so, and what you can do: update again once that
  release is old enough, or run the command yourself past the cooldown. An out-of-date
  repolore's row also says that a setup of yours not copied yet can be copied once it is
  updated.

## [0.4.12] - 2026-11-28

### Added

- **repolore, built in.** Swarmed can run [repolore](https://github.com/ryckakas/repolore),
  which searches your own pull requests, reviews, issues and docs on GitHub, as its own MCP
  server: Settings → MCP servers, under **Swarmed built-in**, or `swarmed mcp builtin`. It is
  off until you turn it on. Swarmed installs it, shows the command first, keeps its settings and
  index in its own data folder, and gives it to every session, whichever agent runs it. Turning
  it on copies the setup you already have, with its repositories and index, or starts fresh;
  your own setup is never changed. So that only one repolore holds its model at a time, it waits
  until repolore is registered nowhere else and your old server is no longer in use, and lists
  what is left: each registration with its own remove command, shown before it runs, and the
  idle sessions still on the old server, to restart. **Open repolore** opens its own page for
  everything else, a session's start refreshes its index when one is due, and once it has taken
  over, your old setup can go to the Trash. It needs repolore 0.5.1 or newer.

## [0.4.11] - 2026-11-27

### Added

- **A stylesheet of your own.** For what the custom layout has no field for, such as a wider
  conversation or rounder corners, turn on **Your stylesheet** in Settings, under Appearance:
  `style.css` in Swarmed's data folder, applied after the app's own styles so that it wins.
  Write it in Settings, where saving applies it at once, open it in your editor, or ask an agent
  to write it. Since CSS can hide anything in the window, a Deny button included, a change made
  to the file outside Settings is shown to you, line by line, and applied only once you press
  Apply, and Swarmed's own tools give agents no way around that. It loads nothing from elsewhere:
  no web fonts, no remote images. The app's colour and size variables stay from version to
  version; its class names may not. If a stylesheet ever hides the switch that turns it off, hold
  ⌥ while Swarmed starts, or run `swarmed layout stylesheet off`.
- **See how many tokens a turn is using while it runs.** Beside what a Claude Code session is
  doing, its turn counts the tokens used so far, with an arrow for which way they go: up while a
  request is read, down while its answer comes in. Only what the model reads anew and what it
  writes counts, not the conversation it reads again from the cache with every request. A
  sub-agent counts on its own, in its own pane. The line where a turn ends says what it used
  ("Turn finished in 12s, 3.4k tokens"), so does `swarmed session send`, and the status line
  has a new **Tokens** piece that adds up the session's turns. Other agents report nothing of
  the kind while they work, so they show none.

### Changed

- **Everything a sidebar row shows stays put under the pointer.** A pinned pin, a note that holds
  something, a task's browser globe, a session's mark, whom it works for and its agent's icon no
  longer slide aside as you point at the row to press them. The buttons that only show then (the
  highlight, the cloud, an empty note, a pin not pinned) now come right after the name and take
  their room from it, and the pin sits between them and what the row always shows, so pressing
  it leaves it where it is.

## [0.4.10] - 2026-11-27

### Added

- **See everyone who works for a session, all the way down.** The session's header counts every
  session that works for it, however far down and in whichever task, on one line by how they
  are doing ("9 working for it: 1 needs you, 2 working, 6 idle · 2 closed"). Press it to unfold
  their tree: nested as they work for one another, each with how it is doing and, in another
  task, that task's name and pull request badge. Press a line to open the session, or the badge
  to open the pull request. The closed ones are folded below, each with Reopen, so a finished
  chain stays readable.
- **Close a session with every session that works for it.** When others work for the session you
  close, however far down and in whichever task, the close dialog lists them with how each is
  doing and offers to close them too, unticked unless you tick it. Putting a task away asks the
  same about sessions of other tasks that work for its sessions; their tasks stay as they are.
  If another Swarmed runs any of them, nothing is closed. From the command line,
  `swarmed session close <id> --with-workers` and `swarmed task done <project> <task>
  --close-workers`.
- **How many sessions may work for one is yours to set.** Settings → Sessions → Workers per
  session (`max_workers`) sets how many open sessions may work for one session before its agent
  starts no more, from 1 to 20; it was a fixed six, which stays the default. When an agent is
  refused one more, it is told the setting's name, so it can tell you what to change. Agents
  cannot change it themselves.
- **Agents choose the model and effort of the sessions they start.** `spawn_session` and
  `start_task` take a `model` and an `effort`: a model the agent offers and an effort it has,
  or the agent is told the list to choose from. The session starts on them from its first turn,
  however quick its setup, and the starting agent and `list_sessions` say what each session
  runs on. Left out, a session runs on its role's defaults, else on its starter's, as before.
- **Each role can have a model and effort of its own.** Settings → Sessions → Role defaults
  (`role_defaults`) starts every new session with a role on them, such as a reviewer on Fable
  at medium effort, whoever starts it: you or an agent. A model or effort chosen for the
  session wins. Agents cannot change these.
- **Code blocks and tool calls can be copied with one press.** Pointing at a code block in an
  agent's reply, a plan, a sub-agent's conversation or an issue shows a copy button in its top
  right corner, which the keyboard reaches with Tab too. It copies the code as written: no
  fence, no language name, no colours, and no newline left at its end. An opened tool call's
  input and result have the same button. It says **Copied** for a moment, or that the copy did
  not go through, and pressing it selects nothing, so the Quote button stays away.

### Changed

- **What runs moves.** A session with work left in the background no longer shows a ring that
  stands nearly still: while sub-agents are at work, a small grub for each (up to three) circles
  its mark, or an arc in the plain style, and while only commands run, a faint dashed thread
  creeps round it, quieter. A pull request's badge has a light passing across it while its
  checks run, a task's browser badge turns slowly while its browser runs, and a sub-agent at
  work in the sidebar is a tiny crawling grub. With reduced motion turned on in the system, each
  stands still as before.
- **A task folds by itself once its last open session is closed.** Closing or deleting the
  last open session of a task, yourself, by an agent or from another window, folds the task in
  the sidebar instead of leaving "No sessions" and the closed line under it. Unfold it to see
  its closed sessions and reopen one; it stays unfolded until its last open session goes
  again. A task being set up is left as it is. An unfolded task with only closed sessions no
  longer says "No sessions" above them.
- **A task's pull request and issue badges stay put under the pointer.** They now come after the
  task's note and the buttons that only show while the row is pointed at, right before its +, so
  they no longer slide away as you move to press them.

### Fixed

- **`swarmed session set` reaches an agent the app runs.** A model, effort or supervision set
  from the command line for a session whose agent runs in the app is passed on to that agent
  within a second, as a change in the session's header would be, and the command says whether it
  was passed on or is taken when the agent next starts.
- **Tables in replies no longer break short words in the middle.** A column of a table in an
  agent's reply, a plan or an issue is at least as wide as its longest word, so a heading such
  as `Task` or a name in code such as `own-links` breaks only at a space or a hyphen. A table
  wider than the conversation, such as one with a long path in it, scrolls sideways on its own,
  and the conversation does not. A long address in a sentence still breaks at the edge of the
  line.
- **A session's agent icon is the last thing on its row in the sidebar.** It comes after whom
  the session works for ("for #123"), its mark and its time to go on by itself, so the icons of
  a task's sessions stand in one column, and a role sits right beside "for #123". A press on the
  icon still opens the session.
- **A narrow sidebar no longer scrolls sideways, and every name keeps a few letters.** The
  buttons a row shows only under the pointer (pin, note, cloud, issues, environments) take no
  room until it is pointed at or reached with Tab, in classic as in senior. The narrower the
  sidebar, the shorter a row draws what follows its name, step by step: a pull request's number
  without its #, then no task icon, then an issue's ring without its number, then a pinned pin
  and a filled note that wait for the pointer; a session's mark shortens its words, and its time
  to go on shows only its clock. Pointed at in a sidebar narrower than its default, a task's row
  with badges leaves out its cloud and then an empty note, and a session's row beside a mark,
  its time to go on or "for #123" leaves out its pin, unless it is pinned, and then its
  highlight. Tab still reaches each of them, and so do shortcuts: ⌘D pins, ⌘⇧H highlights, ⌘⇧N
  opens the task's note, and the session's header hands work to the cloud. Every + stays in
  one column, and a pinned session's pin now stands before its agent icon, so the icons do too.
- **A long waiting message no longer takes the whole conversation.** A message waiting in the
  queue shows its first three lines, with an ellipsis when there is more, and its files and
  buttons stay beside it. Press it to see and edit the whole text, in a box that scrolls inside
  itself. The queue shows about three messages, then scrolls under its heading, so the
  transcript and the message box stay within reach whatever waits.

## [0.4.9] - 2026-11-27

### Added

- **Math in agents' replies is drawn as math.** A formula an agent writes in `$$…$$`, `\(…\)`,
  `\[…\]` or a fenced `math` block is drawn by KaTeX, which comes with the app, so nothing is
  fetched from the network. A single `$` stays a dollar sign, so replies about prices and shell
  variables (`$5 and $10`, `$HOME`) read as before; Settings → Sessions → Math also draws `$…$`
  where it reads as math, or turns math off. Code is never drawn as math, a formula KaTeX cannot
  read shows as written, and copying a formula gives its TeX.
- **Links in your own messages open.** An address you wrote in a message (`https://`, `http://`
  or one starting with `www.`) is a link in the conversation and in the queue of waiting
  messages, and opens in your browser when pressed, as a link in an agent's reply does.
  Punctuation that ends the sentence after it, and a bracket closed around it, are not part of
  the address.
- **Code and paths in your own messages look like code.** What you wrote between backticks is
  drawn as code, without the backticks, as in an agent's reply, and so is a path: absolute,
  from your home (`~/`), or relative with a folder and a file name (`ui/src/setup.ts`), with a
  line and column after it if you wrote them. A path in the task's worktree, or in a chat's
  folder, opens in your editor when pressed, at the top of the file. The rest of what you
  write stays as you typed it: a heading, emphasis or a list is not drawn as Markdown.

### Changed

- **An architect or a planner leaves plan mode once you approve its plan.** It goes on in Auto
  mode, so starting, following and closing the sessions that carry the plan out no longer asks
  you about each step; it is still told to hand the plan on and change no files itself. A
  reviewer stays in plan mode. See
  [How a role is kept to](docs/coding-agents.md#how-a-role-is-kept-to).
- **A reviewer can hand fixes to implementers.** Asked to get its findings fixed as well, a
  reviewer starts implementers for them with `spawn_session`, and reports what was found and
  fixed.

### Fixed

- **Sessions with a role no longer ask you before each session tool.** Listing, reading and
  messaging other sessions and closing them go through without a question, in plan mode too, so
  a reviewer can report its findings. Starting sessions and tasks does as well once the session
  is out of plan mode, so a planner whose plan you approved starts its implementers unasked; in
  plan mode you are still asked about each start, since what is started changes files. Allow
  rules of your own could not do this: in plan mode Claude Code asks before every MCP tool that
  is not read-only, whatever they say. An agent that names these tools otherwise than Claude
  Code does may still ask.
- **Agents close the sessions they start with `start_task`.** An architect or a planner that
  hands work to an implementer in a task of its own can close that session with
  `close_session` once it has reported back, as it can a session it spawned beside itself, and
  so makes room to start more. The task, its worktree, branch and pull request stay. A session
  you started stays yours to close, even one you set to work for an agent, and one whose task
  is still being set up is not closed.
- **A setup with nothing to run no longer flashes its panel.** Starting a task on the
  repository's own setup, where there is nothing to set up, showed the setup panel and the
  sidebar's setup line for a moment before they went again. A setup now shows only once it has
  run for most of a second, and at once if it fails or is stopped; a longer one shows as before,
  with how long it has run counted from its start. What you type meanwhile still waits for it.
- **A closed pull request no longer looks like a draft.** Its number is struck through on the
  task's badge in the sidebar, in the task panel, and where a message or the `#` menu names a
  closed pull request or issue. It stays grey: red still means a failed check.
- **In the senior layout, a task's + lines up with the others.** The button that starts a
  session on a task's row sat about 4px right of the + on the chats and repository headings, so
  the column of + buttons broke at every task. They are in one column now, as in classic, and
  stay so at any icon size a custom layout sets.
- **A highlighted session's title has room again in a narrow sidebar.** The drop that opens a
  row's colours stayed in view on a highlighted task or session, so in a narrow sidebar a
  session with a mark as well had no room left for its title. The drop now shows only while
  you point at the row, reach it with the keyboard or have its colours open, in every layout,
  and takes no room otherwise: the bar at the row's right edge shows its colour. In classic,
  every task and session row has that room for its name again, highlighted or not.
- **Purple marks and highlights no longer look red.** Purple was half the palette's link colour
  and half red, so in the swarm palette, whose link colour is magenta, it came out next to red,
  and in the others a greyish mauve. Each palette now has a purple of its own, in dark and in
  light, which stands apart from its red, its blue and its link colour, and a custom layout's
  `purple` still takes its place.

## [0.4.8] - 2026-11-26

### Added

- **Agents start tasks.** Ask an agent for work that needs a branch of its own, such as a fix to
  another pull request or the next pull request of a stack, and it starts a new task for it
  with Swarmed's `start_task` tool instead of switching its own worktree to another branch. The
  task is set up as New task sets one up, its session starts on the prompt once the setup is
  done, and it reports back to the session that started it. `swarmed task new --from <branch>`
  starts a task's branch from another branch the same way. See
  [What Swarmed gives every agent](docs/coding-agents.md#what-swarmed-gives-every-agent).

- **Who works for whom.** A session can work for another session of the same repository, in
  any task: it reports to that one, and the sidebar lists it under it, nested to any depth, or
  with a `for #7` link when that one is in another task. Sessions an agent starts with
  `spawn_session` or `start_task`, or with `swarmed session run` from its shell, work for that
  agent's session. Choose it yourself from the menu in a session's header, which also shows the
  session it works for and those that work for it, or with `swarmed session parent` and
  `swarmed session run --parent`. Agents are told who works with them when they start, and
  again with the next message when you change it. `list_sessions` and `read_session` say it
  too, and `swarmed session list` adds it at the end of each line. See
  [Who works for whom](docs/coding-agents.md#who-works-for-whom).

- **Roles.** Give a session a role, architect, planner, implementer or reviewer, in the
  new-task view or the session's header, and its agent keeps to the role's rules: a planner
  plans and hands each change to implementers, an architect splits a feature into tasks with a
  planner in each. Change it while the session runs and the agent is told with your next
  message; the conversation shows where. Sessions an agent starts get a role its own may start,
  and the sidebar shows each session's role. `swarmed session role` and `--role` do the same
  from the command line. See [Roles](docs/coding-agents.md#roles).

- **Roles are kept to.** An architect, a planner or a reviewer starts in plan mode, or in its
  agent's read-only mode, and taking the role off puts back the supervision it had. Approving
  its plan keeps it there and has it hand the plan on, to planners or implementers, instead of
  building it itself. A planner another session started can start its implementers, up to three
  sessions with a role in a row. See
  [How a role is kept to](docs/coding-agents.md#how-a-role-is-kept-to).

## [0.4.7] - 2026-11-26

### Added

- **Apps from MCP servers.** When Claude Code calls a tool whose MCP server attaches an app to
  it (MCP Apps), such as a chart, a map or a form, Swarmed shows the app under the call. It runs
  sandboxed, from an origin of its own, and reaches the network only where its server declared,
  after you press Show. A link or a message it wants to send waits for you, and context it
  leaves for the agent shows as a chip above the message box, to go with your next message; a
  tool of its own server it calls goes through the agent, which decides it as its own call.
  See [Apps MCP servers attach to their tools](docs/coding-agents.md#apps-mcp-servers-attach-to-their-tools).
- **Highlight a task or a session in a colour of your own, where it is.** The drop beside a
  row's pin, or ⌘⇧H on the focused row or the open session, opens a palette of the five colours
  marks use, and None. A highlighted row keeps its place and gets a bar of its colour at its
  right edge, so what it is open, unread or waiting for still shows as before; the session's
  header and the inbox show a dot of it. Writing to the session, closing and reopening it and
  restarting keep it; a fork starts without one, and agents cannot set one. A custom layout can
  give each of the five colours its own value (`green`, `blue`, `yellow`, `red`, `purple`, in
  dark and in light), which marks follow too. `swarmed session highlight <id> <colour>` and
  `swarmed task highlight <project> <task> <colour>` do the same, and `--off` takes it off.
- **Open a changed file in your editor from the Changes tab.** Pointing at a file's line in the
  task panel's Changes tab shows a button at its end that opens the file in the editor from
  the settings, in its worktree's window, as the Files tab does. Its diff stays as it was. A
  deleted file has nothing to open, so its line has no button.

### Changed

- **A session with work left in the background no longer looks idle.** Its status mark in the
  sidebar gets a ring: a clear one that breathes slowly while sub-agents are at work, and a
  faint one while only commands it left running run, such as a dev server. Pointed at, the mark
  says what runs ("2 sub-agents, 1 command in the background"), and so does the session's
  header. A folded task or repository shows the ring too, ranked below working and above idle.
  The session stays idle all the same, and takes your messages at once. It reads the same
  after a restart and in a second Swarmed, and `swarmed session show` says it as well.

### Fixed

- **A row pinned stays above the rows not pinned.** A repository, task or session pinned
  again after you moved it could stay where it was, below rows not pinned, until the sidebar
  was next drawn: an older reading of the list could arrive after the newer one and take its
  place. The sidebar now keeps the newest.
- **Dragging a task among the others goes where you drop it.** A repository with tasks put
  away counted them, though they are listed apart in Done, so a task dragged or moved with
  ⌥⌘↑/↓ could stop short or not move at all. A task brought back still comes back where it
  was.
- **The + for a new chat lines up with the others.** On the chats' heading in the sidebar it
  sat further right than the + on each repository's heading.
- **A sub-agent's long prompt or answer no longer pushes its conversation out of reach.** In a
  sub-agent's pane, What it was asked and what it handed back can each be folded, and opened
  they scroll inside a height of their own, giving way where the window is short, so the
  conversation between them always keeps its room. In the task panel's Background list, a long
  summary of a finished sub-agent shows its first lines, with Show all to read the rest in a
  box that scrolls.

## [0.4.6] - 2026-11-25

### Added

- **Point the agent at an element of the page.** **Pick** in the Browser pane, or ⌘⇧C, puts
  the page in Chrome's own inspect mode: the element under the pointer is outlined, and a click
  puts it into the message box as a token, `[Element 3: button "Save" on /settings]`. Sent, the
  agent gets its address, a selector that finds it, its role and name, a few computed styles,
  its text and HTML marked as the page's content, and a picture of it kept with the session.
  Several can go in one message; the transcript shows each with its picture, which opens
  large. Esc stops picking. See
  [Pointing at an element of the page](docs/coding-agents.md#pointing-at-an-element-of-the-page).

- **Agents browse in the task's browser, where you watch them.** Your own Playwright MCP and
  Chrome DevTools MCP servers are pointed at the task's Chrome, so an agent that checks a page,
  or a skill that says to use them, acts in the Browser pane beside the conversation, on the
  task's profile, instead of opening a window or a fresh profile of its own. Each session has
  an address of the task's browser in `SWARMED_BROWSER`, which also starts it, so a session
  that never browses starts nothing. Every agent is told to use it, and the new
  `show_browser` tool opens the pane on an address, in a tab of the session's own. The pane
  marks the tabs agents acted in, says which session acted last, and goes to the tab an agent
  works in. Claude Code's own servers and those Swarmed hands other agents are covered; a
  server another agent keeps in its own configuration is not. See
  [The task's browser and your browser tools](docs/coding-agents.md#the-tasks-browser-and-your-browser-tools).

- **A Chrome of each task's own, live beside its sessions.** The globe in a session's header
  opens the **Browser** pane: the task's page, drawn live, with tabs, an address bar, back,
  forward, reload and its console. Click, scroll and type in it as in any browser, paste with
  ⌘V; a dialog the page opens is answered there. It runs on the Google Chrome, Chromium,
  Microsoft Edge or Brave you have, without a window, on a profile of the task's own, so a
  login there stays with the task across restarts and never mixes with your own browser's or
  another task's. It opens on the task's dev server when that runs, and stops when the task is
  put away or removed, when Swarmed quits, and after 30 minutes unused (a setting). A task
  whose browser runs is marked in the sidebar. No browser installed: the pane offers to
  install Google Chrome with Homebrew, showing the command first. `swarmed task browser`
  starts it and prints where its DevTools endpoint answers, for tools that drive a browser.
  The page is drawn at your screen's density, lighter while it scrolls and sharp once it
  stops; started again, it opens the pages it had open. Each task remembers whether its pane
  is open, so going to another task's session neither opens its pane nor starts its Chrome.
  To have Chrome draw the page itself, **Settings → Sessions → Browser → Show it** puts it in
  a window of its own beside Swarmed, where agents' browser tools act all the same.
  See [The task's browser](docs/configuration.md#the-tasks-browser).

- **See the images a tool returns.** A screenshot from a browser tool, or an image file the
  agent read, used to show as `[image]`; it now shows under the call, large when pressed, with
  **Open** to see it in your system's viewer. The last image of a turn also stands at the end
  of the agent's reply, so it shows with folded tool calls. Claude Code and ACP agents that
  send images in their tool calls are covered; PNG, JPEG, GIF and WebP up to 10 MB, at most 8
  per result. The images are kept with the session, for you alone, and deleted with it; see
  [Screenshots and other images tools return](docs/coding-agents.md#screenshots-and-other-images-tools-return).

### Fixed

- **Tasks started at once in one repository are all created.** Now and then one of them
  failed with git's `failed to read .git/worktrees/<name>/commondir`: git writes a new
  worktree's records one file at a time, and another git reading them meanwhile gave up.
  Swarmed now runs its worktree commands on a repository one at a time.
- **The coins now get your usage as it is when you ask.** Claude Code answers from its own
  copy of the figures for a minute after it fetched them, in every Claude Code on your
  machine, so opening the coins or pressing Ask again in that minute changed nothing, even
  right after your usage was reset. The question now waits until Claude Code fetches the
  figures again, and the overview counts down to it. Every step shows: the coins pulse and the
  overview says it is refreshing, with a bar, while the figures last heard stay in full colour,
  and the answer lights them up and says when it came, to the second, and whether anything
  changed.
- **The usage notice no longer says requests are refused when they are not.** With extra
  usage turned on and under its cap, a limit reached is billed, not refused, even before a turn
  has been billed: the notice said refused whenever the latest turn had not run on extra
  usage. A figure of 100% from asking, which may be 99.5%, no longer counts as a limit reached
  until a turn says so, and a model's own weekly limit says it stops that model alone.
- **One row per usage limit.** The row called "weekly, extra usage included" was not extra
  usage: it was a model's own weekly limit, such as Fable's, as Claude Code reports it after a
  turn, shown beside that model's own row and left behind when the two differed. It is now
  shown on the model's row. Before Claude Code has named the model, it shows as "Weekly model".
  That limit used up no longer holds back sessions set to go on when a limit resets, since it
  stops only that model.

## [0.4.5] - 2026-11-25

### Added

- **See what one turn changed.** Swarmed now keeps the task's worktree as it was before each
  message went to the agent and when its turn ended. The Changes tab can show the whole task,
  as before, or one turn of the session on screen: the files it changed, edits made by shell
  commands included, each with its diff, and the other sessions that were at work at the same
  time. `swarmed session turns` and `swarmed session turn-diff` show the same in the terminal.
  The latest 50 turns of each session are kept, outside your repository and without the files
  it ignores; see [What a turn changed](docs/configuration.md#what-a-turn-changed).
- **Mention another session with `@`.** Type `@` in the message box to point the agent at
  another session: the list shows the sessions of the same task, and typing finds the rest it
  can read. The agent is given the session's id and title and reads what it needs with
  `read_session`, which can now also read a long conversation from its start. A session it
  cannot read is refused before anything is sent. A sent mention shows as a chip that opens the
  session, and `swarmed session send --session <id>` does the same from the terminal; see
  [Mentioning another session](docs/coding-agents.md#mentioning-another-session).
- **Mention a pull request or an issue with `#`.** Type `#` in a repository's message box to
  pick one of its pull requests or issues: the list shows the latest changed, digits narrow it
  by number and words search GitHub. The agent is given each one's number, title, state,
  branches and address, to read more with `gh`. A message waiting in the queue goes with each
  one's state as it is when it is sent. A sent mention shows as a chip coloured by its state
  that opens it on GitHub; `#` with nothing picked stays text. From the terminal,
  `swarmed session send --pull <n>` and `--issue <n>` do the same, and `swarmed pr list` lists
  what `#` offers; see
  [Mentioning a pull request or an issue](docs/coding-agents.md#mentioning-a-pull-request-or-an-issue).
- **Edit from here: take a session back to before one of your messages.** Beside Fork from here,
  and as `/rewind` (`/checkpoint`, `/undo`) in a Claude Code session, which no longer refuses
  it. Choose the conversation only, or the files too: the worktree goes back to the checkpoint
  taken before that message, and **Put the files back** undoes that while nothing changed them
  since. The message goes back into the box to edit and send again. Claude Code resumes its own
  conversation there and forgets what came after; other agents start a new one told what was
  said up to it. What was taken back stays in the transcript, folded. Commits stay on the
  branch, and it is refused, with the reason, while an agent could write into the worktree or a
  rebase or merge is under way. `swarmed session rewind` and `swarmed session put-back` do the
  same from the terminal; see
  [Taking a session back](docs/coding-agents.md#taking-a-session-back-to-before-a-message).

## [0.4.4] - 2026-11-25

### Added

- **Swarmed follows your tasks' pull requests and tells you what changed.** Checks that failed,
  all checks passing, a review or a comment from someone else (who, never what they wrote), a
  branch that conflicts with its base, a merge and a close each show as one line in the
  conversation of the task you wrote to last, and as a notification while you look elsewhere.
  What changed while Swarmed was closed is said at the next start, once. Where checks failed,
  **Send the failure to the agent** puts them, with the last lines of each failed job's log,
  into the message box for you to read and send. `swarmed task pull --follow` prints each change
  in the terminal. Configuration's [Pull requests](docs/configuration.md#pull-requests) says what
  Swarmed asks GitHub and how often.
- **Merge a task's pull request from its panel.** **Merge…** opens a dialog with where it goes,
  the commit it is at, its checks and its review, and the methods the repository allows, starting
  on the one you used there last. Its button merges the way its menu chose: **Merge**, which
  points you to **Force merge** while a check failed, and **Bypass requirements** if you
  administer the repository. **Enable auto-merge** has GitHub merge it once its requirements are
  met. Only the commit you saw is merged, no branch is deleted, GitHub's refusals are shown in
  its words and a merge queue is named as one. `swarmed task merge` does the same in the
  terminal.
- **Put finished tasks away.** **Put away** in a task's panel, or **Put away instead** when you
  remove it, stops its agents and its stack and lists it in a folded **Done** group at the end of
  its repository, with nothing deleted: the worktree, the branch, your notes and its sessions
  stay. Once its pull request merged, the panel, the line that says so and the merge dialog
  offer it. **Bring back** lists it with the others again, and so does working on it.
  Settings can put tasks away by themselves, each rule off until you turn it on: a set number of
  days after their pull request merged, or after their sessions sat idle that long, never while
  one of them is at work. Whether putting away also closes the sessions is a setting of its
  own. `swarmed task done` and `swarmed task undone` do the same in the terminal.
- **Start a task from a GitHub issue.** The issue button on a repository's row, or ⌘⇧I, lists
  its issues through your own `gh`: everyone's or those assigned to you, opened by you or
  mentioning you, open or closed, and words to look for. Pick one to read it with its comments,
  drawn as GitHub draws them: folded `<details>`, `<kbd>` keys and the other HTML GitHub allows
  to format text, never a script, a style or a form, and images as links, never loaded.
  **Show source** shows the text as written, which is what the agent reads, and the issue says
  when the drawing leaves part of it out. **Start a task** opens New task with a prompt that
  names the issue and asks the agent to read it, for you to read and send. The task remembers
  its issue: the sidebar shows its number, the panel its title and whether it is still open,
  and the pull request text Swarmed writes ends with `Closes #N`, so merging closes the issue.
  Without `gh`, or off GitHub, the list says why. `swarmed issue list`, `swarmed issue show`
  and `swarmed task new --issue` do the same in the terminal.

### Changed

- **Pull request badges no longer ask GitHub each on a timer.** One list of open pull requests
  per repository serves every badge and panel, asked only by the first Swarmed on the data
  directory, sooner while checks run and less often once nothing moves; a repository without a
  pull request open is not asked at all. A task whose pull request is not on that list (merged,
  closed or someone else's) is asked about once when the app starts.

### Fixed

- **A task's first prompt no longer shows as waiting after it was sent.** In a repository with
  no setup, or a quick one, the prompt went to the agent and also stood first in the session's
  queue, to be sent a second time when the turn ended.
- **Run setup again no longer freezes Swarmed** for a task that has a session whose first
  prompt is not waiting in its queue: one already sent, or one a restart took out of it.

## [0.4.3] - 2026-11-24

### Added

- **Paste an image, such as a screenshot, into a message box to attach it.** It shows above the
  text with a × to take it off, in a session's box, the new-task view and a waiting message
  being edited. Sent, it is kept in the session's own folder in Swarmed's data directory,
  readable by you alone, and the agent is given its path. Sent messages show their pasted
  images, which open in Preview when pressed. PNG, JPEG, GIF and WebP up to 20 MB can be
  pasted; anything else, such as TIFF, is refused with the reason. The images are deleted with
  the session, and a fork gets copies of its own.
- **Quote part of an agent's reply into your message, and write what you make of it under the
  quote.** Select words in one reply and press **Quote** beside them, or ⌘⇧L. The quote stands
  in the message box as one token, `[Quote #1: "the first words…"]`, which Backspace and Delete
  take out whole; a message can hold several. The agent is sent the quoted words in numbered
  tags, with your words after them, and the transcript shows them as a quote. A message brought
  back with ↑, or a waiting message opened to edit, has its quotes and large pastes as tokens
  again, no longer pasted out in full.
- **Pin a repository, a task or a session to the top of its list in the sidebar.** Press the pin
  that shows when you point at a row, or ⌘D for the focused row or the open session. A pinned
  row stays above the rows beside it that are not pinned, keeps its pin, and moves only among
  the pinned ones; unpinned, it goes back to the top of the others. A closed session keeps its
  pin for when it is reopened. On the command line: `swarmed project pin`, `swarmed task pin`
  and `swarmed session pin`, and `unpin` for each.
- **A Claude Code session a usage limit stopped can go on by itself when the limit resets.**
  The line that says the limit stopped the turn offers **Continue at 14:05**; pressed, the
  session is sent "Continue where you stopped." at that time, ahead of anything you queued
  meanwhile, and the message says it was sent by itself. A small clock beside the session in
  the sidebar shows the time; pressing it cancels, and so do writing to the session, Stop and
  closing it. **Continue after a limit** in Settings, under Storage and activity, does this for
  every refused turn. Sessions one limit stopped go on a few seconds apart. It is kept when
  Swarmed quits, and one whose time came while Swarmed was closed is sent when the app next
  opens. Nothing asks Claude Code for usage to do it. On the command line:
  `swarmed session continue-at-reset <id>`, `--cancel`, and `swarmed session show` names it.

### Fixed

- **What waits for a task's setup is sent once, and all of it.** A message typed into a session
  made while its task was still being set up stayed waiting after the setup finished. A first
  prompt that `swarmed task setup` or `swarmed task start-anyway` sent while the app was open
  was sent a second time by the app after the session's next turn.
- **Run setup again says why it could not start**, where the button seemed to do nothing: a
  configuration that cannot be read, or a setup already under way.
- **`swarmed task new --prompt` and `swarmed task setup` end when the prompt could not be sent**
  once setup finished, and say that it still waits, instead of waiting for a turn that never
  began.
- **A setup's output no longer loses lines in the panel** when a step changed just as it printed.

## [0.4.2] - 2026-11-24

### Added

- **Chats, with no repository.** New task now starts a chat unless you pick a repository, for a
  question, a repository you have not added, or a folder that is no repository at all. A
  repository's plus still starts a task in it. With no repository there is no branch or
  environment to pick, and the extra agents stay: each gets the same prompt in a chat of its
  own, to compare their answers. Each chat has an empty folder of its own under
  `~/swarmed/.chats` and is listed under General, above the repositories; a repository called
  `general` is a repository like any other. A chat's agent can read and message the sessions in
  every repository, and they can answer it, without reading the chat themselves. When a chat
  turns into work, Carry on in a repository starts a task there with the whole conversation,
  and the chat stays as it was. On the command line a chat is a task of `.chats`, and
  `swarmed session fork --into` carries one on.

- **A task being set up says so, and its prompt is never lost.** A new task's first session is
  there at once, with your prompt waiting until `setup` succeeds, instead of a task with
  nothing spawned yet. The sidebar shows how long setup has run and what it printed last, and
  the session shows each step, what `setup` prints and how long it has taken, also after you
  open something else and come back; a stop button ends it. A setup that fails says why in
  words, signal 9 for what it usually means, and offers Run setup again, Start anyway, Show log
  and Remove task. What a setup printed is kept in a log readable by you alone. `max_setups`
  in a repository's config or environment limits how many setups run at once; the others wait
  and say so. A task whose Swarmed quit mid-setup shows as interrupted. On the command line:
  `swarmed task new --prompt`, `task start-anyway` and `task setup-log`.

### Fixed

- **Removing a task while its `setup` runs no longer reports a failed setup.** Swarmed used to
  find the hook among what runs in the worktree and kill it three seconds later, and then
  said ``the `setup` hook failed with signal: 9 (SIGKILL)``. Removing the task now stops its
  setup on purpose before anything else, with everything the hook started, also what works
  outside the worktree, and gives it time to wind down first, as devenv and the like do; the
  task then goes without a word about its setup. Quitting the app stops a setup under way
  too, and so does Ctrl-C during `swarmed task new` or `swarmed task setup`; the task is then
  left as not set up, to run setup again. What a stack or a removal leaves running is given
  ten seconds to stop, not three, before it is killed.

## [0.4.1] - 2026-11-24

### Added

- **Each session keeps its place, and a button takes you back to the latest message.** Scroll
  up in a session, open another and come back: it is where you left it, on the same message,
  and it stays there as new ones arrive. One you left at the bottom comes back at the bottom,
  with what arrived meanwhile, and keeps following; so does a sub-agent's conversation. While a
  conversation is scrolled up, a round button with a downward arrow shows over its bottom edge,
  above the message box and any waiting messages, when the pointer is over it or it has the
  keyboard: press it to go to the latest message and follow again. Places are not kept after
  Swarmed quits.
- **`swarmed events` prints what happens in every session as it happens**, whichever Swarmed
  does it: the app, another command or this one. Ctrl-C ends it.
- **`swarmed limits` prints your account's usage limits and extra usage** as Claude Code last
  reported them in any session, with how old each figure is. Nothing is asked for it.
- **Codex and OpenCode sub-agents show as Claude Code's do.** While one works it is listed
  under its session; press it to read what it says and does, apart from the conversation, and
  the Background list shows it until it is done, with what it handed back. Its permission
  requests are answered in the session, which names the sub-agent asking. A Codex sub-agent
  can be stopped there; OpenCode has no way to stop one. Shells OpenCode leaves running are in
  the Background list too, without a Stop button, since OpenCode cannot stop one shell, and
  shown running until OpenCode next takes something up by itself, since it does not say when
  a shell ends. `docs/coding-agents.md` lists what each agent shows; Antigravity reports
  neither.
- **Clean up what removed tasks leave behind.** Settings, under Storage and activity, lists
  worktrees of removed tasks not deleted yet, branches kept when their tasks were removed,
  stale worktrees no task owns, and snapshots, each with how many and their size. Each button
  lists exactly what it deletes and asks first; a branch with commits found nowhere else, or a
  folder with changes never committed, is listed apart and goes only if you tick it on its own.
  Nothing of a current task, no branch on a remote and no repository's own checkout is ever
  touched, and the figures above are measured again afterwards. `swarmed cleanup` does the same
  from the command line.
- **A branch prefix of your own.** **Branch prefix** in Settings, under Sessions, is what every
  new task's branch starts with, before a `/` and the task's name: `jd` gives `jd/fix-login`,
  and `jd/feat` gives `jd/feat/fix-login`. Settings shows the branch it gives as you type, drops
  slashes at its ends, and refuses a prefix git would not take in a branch's name, with git's
  reason. Left empty, branches start with your login as before. It applies to every repository
  that keeps the default `branch_pattern`, including the ones added before; a repository with a
  pattern of its own keeps it, and can use `{{prefix}}` in it. `swarmed branch-prefix` shows or
  sets it from the command line.
- **Send a running command or sub-agent to the background, as Ctrl+B does in Claude Code.** A
  `Bash` or `Agent` call that a Claude Code session waits on has a **Send to background** button
  on its line. The call returns at once, the turn goes on, and the work runs on in the
  Background list until it ends; the call's line says it moved. If it had ended already, or
  Claude Code would not, the line says so quietly. `bg` typed while `swarmed session send` runs
  a turn does the same.

- **Remote Control: carry on with a Claude Code session from your phone.** Press the phone at
  the top right of a Claude Code session, or type `/rc`, and the session can be reached from
  claude.ai and the Claude app. What you type there is answered in the same worktree and shows
  in the conversation, marked "Typed on claude.ai". It stays on, at the same place on
  claude.ai, when Claude Code or Swarmed starts again, until you turn it off or close the
  session. It needs Claude Code signed in with a claude.ai subscription, and the conversation is
  kept on Anthropic's servers while it is on. `swarmed session remote-control <id>` does the
  same from the command line.
- **Fold a task in the sidebar.** Press a task's name, or Enter or Space on it, to put its
  sessions and their sub-agents away and keep the other tasks in view, as a repository folds
  its tasks. A folded task still shows how many sessions it has, what the most pressing of them
  needs and whether one has an answer you have not read, and keeps its buttons. It unfolds by
  itself when you open one of its sessions from anywhere else, or start a new one in it.
  Swarmed remembers which tasks are folded until you unfold or remove them.
- **Set the sidebar's levels apart in a custom layout.** A `sidebar` section in `layout.json`
  gives repositories, tasks, sessions and sub-agents each their own text size, weight, and
  colour and background in dark and in light, without changing the rest of the window. A level
  you leave out looks as it does now, and the repository's name now grows with the text sizes
  like everything else. Colours that would be hard to read are refused with the reason. Ask an
  agent to change the layout, or edit it in Settings.
- **One usage notice at the top of the window, in place of lines in the conversation.**
  Claude Code reports each usage window in turn, several times a turn, and the conversation
  repeated two lines with every turn once a limit was near. Now a notice at the top of the
  window, while a Claude Code session is on screen, shows the highest level the account has
  reached: 50%, 75% or 90% of a window used, a limit reached with extra usage paying, or a
  limit that stops requests, with the window and when it resets. It is the same in every
  session. Dismiss it and it stays away in all of them, and after a restart, until a higher
  level is reached, its window resets and climbs back, or a limit first reported since, such as
  one model's weekly limit, reaches a level. The conversation keeps one line only
  where a limit stopped a turn. **Usage warnings** in Settings, under Storage and activity,
  picks the levels: every one (Frequent), from 90% (Rare), or only requests stopped (None).
  An agent can change it for you too.

### Changed

- **`swarmed-core` makes no promise about its API.** It is published so that `swarmed` can be
  installed from crates.io, and each `swarmed` now requires the `swarmed-core` of its own
  version exactly. A release changes its version by what it does to the `swarmed` command and
  the data directory alone, so a patch can change the core's API, as this one does: code of
  your own on `swarmed-core` should require one version exactly.
- **A conversation says what its agent loaded once, and ends only turns that showed something.**
  Claude Code says which model, sign-in, MCP servers and skills it has at the start of every
  turn, and each one drew the same line again; now only the first is drawn, at the top, and
  `swarmed session show` prints it once too. A turn the agent takes by itself that shows
  nothing and spends nothing more, such as one reading a sub-agent's report that came to
  nothing, no longer draws an end line either. **Turn end lines** in Settings, beside Tool
  calls, turns the end lines off; a turn that failed or was stopped keeps its line. An agent
  can change it for you too.
- **Tasks, sessions and cloud tasks are dragged by a grip.** Point at one in the sidebar and
  six dots show before it: drag those to move it among its own kind. Pressing anywhere else on
  the row opens it as before, a click that slips no longer moves it, and dragging across it no
  longer selects its text. The grip's tooltip names the shortcuts that still move the focused
  row from the keyboard. A repository is still dragged by its name.
- **Every dialog has the same head, body and buttons.** Its title and a × are at the top, its
  buttons at the bottom, and only what lies between them scrolls, so a long diff, form or list
  never takes the buttons out of view. Esc, the × and Close or Cancel close any of them, and so
  does a click beside one where nothing would be lost: never with something typed or ticked in
  it, nor while it is at work. The keyboard starts on the first field or the main button; a
  question whose answer cannot be undone starts on keeping things as they are. The inbox,
  search, About and the keyboard shortcuts now have a Close button too.

### Fixed

- **Scrolling up while an answer is being written stays where you scrolled.** A scroll made as
  a piece of the answer arrived was taken back to the bottom, and so was any scroll up that had
  not yet gone 80 pixels, so a slow scroll or a short turn of the wheel could not get away from
  the bottom until the answer was done. Now the first pixels of a scroll up stop following.
- **The window shows what the `swarmed` command or a second Swarmed changes.** A session
  renamed, marked, closed, reopened, deleted, moved or set from the command line, a task or
  session made or removed there, and an action or setting written there or by hand, used to
  show only after a restart, and a session the command ran never moved on screen. Now each
  shows within about a second, and a session run elsewhere follows live, with its status,
  unread state, conversation and notices. A session's agent runs in one place at a time:
  sending to one that another Swarmed runs says so instead of starting a second agent on the
  same conversation, and so does closing or deleting it, or removing its task, while it runs
  there. A message queued for it goes once that run is over.
- **Every Claude Code session shows the same usage, and the newest.** The coins' warning, the
  usage limits and the extra usage were what each session heard after its own last turn, so
  one session warned while another did not, a new session showed nothing, a window that had
  reset still showed as used, and a model's own weekly limit, such as Fable's, was dropped by
  the next turn's report. They are now your account's, as any Claude Code session last heard
  them: a new session shows them before its first turn, a model's limit stays until it resets
  or is asked again, a window past its reset time shows as reset and its warning goes then,
  and each figure says how old it is. Nothing more is asked of Claude Code for it.
- **A Codex command's output shows under its call.** Codex sends what a command prints beside
  the call, and its calls ended with nothing to show.
- **An OpenCode sub-agent's words no longer join the agent's reply.** What a sub-agent said
  during the turn that started it was taken for the agent's own, and its tool calls were shown
  in the conversation.
- **What a Claude Code turn waits on is no longer listed as left running.** Claude Code reports
  a command or sub-agent its call waits on as it starts, and Swarmed took each such report for
  work left in the background: it showed in the Background list, and a sub-agent could keep
  the session's answer back. It is now listed only once it moves to the background.
- **A custom layout with a key Swarmed does not know is still drawn.** One key a newer Swarmed
  wrote into `layout.json` made an older one beside it refuse the whole layout. The key is now
  left out and named with the other configuration problems, and the rest of the layout is drawn.
  Saving a layout with a key Swarmed does not know is still refused, so a misspelt one is caught.
- **The sidebar's + and × line up with the icons beside them.** They were letters, which sat
  where the font put them: off the centre line of the cloud, environments and note, and larger
  and heavier. They are now drawn like those icons, at the same size and weight, in every
  layout and font. Every icon on a row is also centred in the square that lights up under the
  pointer, and the cloud on a repository or task is no longer drawn larger than its neighbours
  in the senior layout or a custom one that enlarges icons.
- **The calls inside an opened run of folded tool calls show whether each is open.** With tool
  calls folded, every call listed in an opened run had its arrow pointing down, open or not,
  and it did not change when the call was pressed. Each call's arrow now points right while it
  is closed and down while it is open. While the run is still at work, a call in it that failed
  no longer pulses as if running, and the run's count of failed calls is red as it is once the
  run is done.
- **A merged pull request no longer looks like a draft.** Its number in the sidebar was drawn
  faint, as a draft with no checks is, and on a badge that small the two looked the same. A
  merged pull request is now lilac, as GitHub draws it in purple, in the sidebar and in the
  task panel, in every palette, light and dark. A draft stays grey until its checks say
  otherwise, and a closed one stays faint with a dashed border.

## [0.4.0] - 2026-11-23

### Added

- **A repository can have a default environment.** Choose it in the Environments dialog, and
  every new task in that repository is set up in it: the new-task view's menu opens on it, and
  `swarmed task new` uses it when no `--environment` is given. You can still pick another
  environment, or the repository's own setup, for a single task. `swarmed environment
  <project> --default <name>` sets it from the command line. The menu's entry for no
  environment is now called "Repository's own setup", since "Default setup" no longer meant
  the default.
- **An environment can say how many stacks run at once.** "Stacks at once" in its form in the
  Environments dialog is how many of the repository's stacks may be running for one of that
  environment's tasks to start its own, in place of the repository's `max_stacks`. Left empty,
  the repository's limit applies.

### Changed

- **A new repository runs up to five stacks at once, up from two.** A repository added before
  keeps the `max_stacks` its config file says.
- **The Environments dialog keeps its buttons in view.** Only what lies between its heading and
  its buttons scrolls, so Save and Done no longer scroll away under a long form.
- **Swarmed takes an environment's snapshot itself.** Until now new tasks set up from nothing
  until a snapshot was taken by hand, which was easy to miss. Now the first task whose setup
  succeeds in an environment without a snapshot is kept as its snapshot, before its stack
  starts, and the next tasks start from it. Its setup output says so, and that task waits
  once for the copy. **Take from…** and `swarmed snapshot save` still replace it, such as
  after a dependency update. Two snapshots of one environment are no longer built at once,
  whether by tasks set up side by side or by the app and the `swarmed` command.
- **Starting from a snapshot, or taking one, takes seconds, and a new task says what it is
  doing.** Each folder is now cloned whole at once instead of file by file: a `node_modules` of
  275,000 files takes about 6 seconds instead of 48. Until now the new-task view said only
  "Setting up…" while a task started from a snapshot or kept its environment's first one; now
  it says which part is being put in place ("3 of 87, node_modules"), and the setup output
  says how long the copy took. Where a folder cannot be cloned whole, such as on another file
  system, it is copied as before.
- **`swarmed-core`: what code built against 0.3 has to change**, hence 0.4.0.
  `NewTaskOptions::environment` is an `EnvironmentChoice` rather than an `Option<&str>`
  (`Named` for one environment, `Own` for the repository's own setup, and `Default`, the
  default, for the repository's default environment), so `NewTaskOptions` is no longer `Copy`. `Environment` has
  a `max_stacks` field, and `Error` a `NoRoomForAStack` variant, so a struct literal of the
  one or an exhaustive `match` on the other needs them.

### Fixed

- **A setting Swarmed cannot understand no longer stops it.** One key in `settings.toml` that
  the app did not know, such as one a newer Swarmed wrote beside an older one, kept the whole
  app from working. It now uses every setting it understands and names the rest in the window,
  and the command line notes them. A value it cannot take leaves only that setting at its
  default, and a key it does not know is kept in the file when the settings are saved. A file
  that is not TOML at all gives the defaults and is kept as `settings.toml.unreadable` before
  anything is saved over it.
- **The same holds for agents, MCP servers, skills and a repository's configuration.** One key
  Swarmed did not know in `agents.toml` kept the app from opening, and one in `mcp.toml` kept
  every agent from starting. In a repository's configuration or environments, it kept that
  repository's agents from starting. Each now costs only itself: a key it does not know is left
  out, an agent, server or environment that cannot be read is left out, and a setting that
  cannot be read is at its default. Each is named with its file. A `skills.toml` that could not
  be read used to offer every hidden skill again without a word, and the next change wiped what
  it held. Now that is said, and the file is kept as `skills.toml.unreadable`.
- **A snapshot can be taken where `.gitignore` ignores what is in a folder.** For a rule like
  `/vendor/*`, git names the folder and then each thing in it, and the snapshot copied both: each
  package a second time, into the copy already made. That nested the packages inside themselves,
  and failed with "Not a directory" at one holding a file of its own name, as
  `phpstan/phpstan` does. Each file is now copied once. A snapshot taken before this holds
  those extra copies until it is taken again.
- **What one task is doing no longer shows on another's panel.** Stopping or starting a stack
  and then opening a session in another task showed that task's button as "Stopping…" or
  "Starting…" too, with the first task's log, while its own stack was untouched. A commit
  message typed for one task appeared in the next one's box as well. Each task's panel now
  keeps its own: the stack's button says what is being done to that task's stack alone, also
  when the task is opened again meanwhile, and each task keeps its own unsent commit message.

## [0.3.0] - 2026-11-22

### Added

- **↑ in the message box brings back what you sent.** As in a terminal, ↑ goes back through
  the messages sent to the session, newest first, and ↓ comes forward again to what you had
  typed. They do so only with the caret at the very start or the very end of the box, so a
  message of several lines, or one long enough to wrap, stays editable: one more press gets
  there from the first or the last row. A message comes back as you typed it, `/code-review 123` rather than
  what the skill expanded to, with its attached files. Editing it makes a new message to send.
- **Put the sidebar in your own order.** Drag a repository, a task, a session or a cloud task
  by its row to another place among its own kind, or move the focused row, or the open session,
  with ⌥⌘↑ and ⌥⌘↓. Each stays with what it belongs to: a session in its task, one another
  session started among those that session started. The order is kept by Swarmed, so every
  window and `swarmed project move`, `task move`, `session move` and `cloud move` share it.
  Sub-agents come and go as they work and are not moved. A newly added repository now goes at
  the end instead of in alphabetical order.
- **Tool calls are folded, and can be shown or hidden.** A new setting under Sessions, right
  after "New sessions start in", Tool calls: Folded, now the default, where calls in a row
  become one line that counts them and names the last one, and opens to list them all; All,
  each on a line of its own as before; or Hidden, where they are left out and a larger
  animation shows while the agent works, so a long run of them does not look like a stuck
  session. Permission
  requests, questions, plans and views always show. An agent can change it with the rest of
  the appearance, except that it can only propose hiding them: that is done when you accept
  it in the conversation.
- **`swarmed-core`: `Core::project_move`, `task_move`, `session_move` and `cloud_task_move`**
  move a row among its siblings; `AgentEvent` has `Reordered`, `Error` has `CloudTaskNotFound`,
  and `Settings` has `tool_calls`, a `ToolCalls`: `all`, `folded` or `hidden`.
- **Tell Claude Code a waiting message without stopping it.** While Claude Code works, a
  waiting message has **Tell now** beside it: Claude Code takes it in at its next step, after
  the tool it is running, and goes on with it in the same turn, so a hint no longer costs the
  turn. The message shows in the conversation where Claude Code heard it; one it had not
  taken in when it stopped waits in the queue again. Other agents cannot take a message
  mid-turn, so they keep sending it now, which stops the turn.
- **⌘⇧Enter sends what is typed now.** While the agent works, ⌘⇧Enter in the message box stops
  its turn and sends the message, with its files, ahead of anything waiting; while it is idle
  it sends as Enter does. It is listed with the other shortcuts in Settings.
- **See what a background command printed.** A command an agent left running in the
  background can be opened from the task's Background list, read-only, in the terminal's
  colours, and followed while it runs. What Claude Code has cleared since it last started is
  said to be gone.
- **A waiting message can be sent now.** Each message in the queue has an arrow beside it.
  While the agent works, pressing it stops the turn, as Stop does, and sends that message as
  soon as the turn has ended, ahead of the others. While the agent is not working, it sends
  that message at once. The rest of the queue follows as before, each when a turn ends well.
- **A task's branches, to choose between.** Once a task's worktree has been on more than one
  branch, the task panel says which one it is on, that the changes, commits and pull request
  shown are that branch's, and lets you put the worktree on any of the others; what is not
  committed comes along unless it conflicts. A rebase under way is named, and nothing is
  pushed or switched until it is over. `swarmed task switch` does the same from the command
  line.
- **Agents know the task they work in.** Every agent is now started with the task's
  `SWARMED_*` variables, as hooks are: `SWARMED_TASK`, `SWARMED_BRANCH`, `SWARMED_WORKTREE` and
  the rest. A skill of your own can skip its worktree step when `SWARMED_TASK` is set, and
  Coding agents in the docs says which skills to leave out and what to do instead.
- **A task's worktree moving is noticed while the agent works.** When an agent, or something
  it ran, switches the task's worktree to another branch, the conversation says so right
  away, with a button to switch back, and you get a notification. A move the agent did not
  see, such as your own switch from the task panel, is told to it with your next message.
- **Agents keep to their task's branch and worktree.** Every agent is now told that it
  already works in a worktree of its own, not to switch it to another branch or make another
  branch, worktree or clone, even when a skill says to, and to ask you for a new task when
  something needs a branch of its own. Asked to anyway, it says so first.
- **`swarmed-core`: `Unpublished` has `branch`, `branches` and `rebasing`** and is no longer
  `Copy`, and `Core::task_switch` puts a task's worktree on another of its branches.

### Changed

- **Text size is right under Icons and words** in Appearance, before the layouts.
- **Skip one question, not all of them.** When an agent asks several questions at once, each
  can be skipped on its own, with its button or the S key, and the rest answered; Skip all is
  still there. The agent is told plainly that a skipped question was skipped and not to choose
  for you, and so is it when you skip them all. A skipped setting of a command like `/config`
  is left as it is.
- **Stopping a turn sends the next waiting message.** Stop, or Esc, used to leave the queue
  standing until "Send the next one now" was pressed. Stopping again stops that message's
  turn and sends the one after it. A turn that fails still leaves the queue for you to send.

### Fixed

- **An unsent message is no longer lost when another session is opened.** Each session keeps
  what was typed in its message box, attached files included, until it is sent. So does the
  new-task box, for each repository. Drafts are kept only while the window is open, and nothing
  unsent is written to disk. Closing or deleting a session, removing its task or removing a
  repository drops its draft.
- **Closing, deleting or removing the session on screen opens a new task in its repository.**
  Removing its task left it showing "Waking the spawn…" and an error in the task panel while
  the worktree went, and closing or deleting it could open the new-task view on another
  repository. The new-task view of the session's own repository now opens at once, as soon as
  a removal starts. For a removed repository, the next repository's opens instead. The same
  happens when another window or an agent closes or deletes it.
- **A session started with a skill gets a real title.** A first message such as
  `/code-review 123` used to title the session `<invoke_skill_or_bash_placeholder>`, and a new
  task started with it got that as its name, folder and branch. It is now named after what the
  skill is for, "Review PR 123", and an answer that is no title falls back to the prompt.
- **Tasks started at the same moment no longer clash by name.** Starting several tasks at once
  with the same prompt, such as five `/code-review 123`, named them all alike, and all but one
  failed because git refused the second branch of that name. Each now gets a name of its own:
  `code-review-pr-123`, `code-review-pr-123-2` and so on.
- **A session waiting on background sub-agents is neither "finished" nor "working".** When an
  agent ended its turn to wait for sub-agents it left working in the background, the session
  was marked unread with a "Finished" notice, and then showed as working whenever they wrote,
  so what you typed waited in the queue. It now goes idle and takes your messages, and is
  marked unread and notified once the agent hands their results back.
- **A sub-agent working in the background stays in the sidebar.** Claude Code now starts
  sub-agents in the background, and they dropped out of the sidebar at once, though they went
  on working past the turn. They stay listed under their session, even while it is idle,
  until they report their end, and the Background list opens one to show what it says and
  does.
- **A waiting message is no longer sent while you edit it.** If the agent's turn ended while a
  waiting message was open for editing, its old text was sent and what you were typing was
  lost. It now waits until you finish: saved, it goes with the new text; given up with
  Escape, as it was. The queue's heading says so meanwhile, and an edit left open in a window
  that went away holds nothing up for more than a few seconds.
- **A check a newer run replaced no longer shows as failed.** When a workflow run was cancelled
  because a newer run of the same workflow took its place, or a failed job was run again, the
  task's pull request listed the check twice, the old run as failed. Only each check's latest
  run is shown now, as on GitHub's own page. Two runs of a job under way at the same time,
  for a push and for the pull request, are both shown.
- **"This session runs on it now: its turns are billed" goes once the limits say so.** After a
  usage window reset, refreshing with the coins showed the window back within its limit, but
  the extra usage section kept saying the turns were billed until the next message. Limits
  Claude Code is asked for after a turn's report now decide it.
- **A long branch name no longer squeezes the cost off the status line.** Every piece of the
  line shrank alike, so beside a long branch the cost and the time worked were cut to `$…` and
  `1…`. The figures (changes, context, cost, time worked) now keep their width, the branch,
  model, agent and worktree share what is left, and hovering a piece shows all of it.
- **A task follows its worktree to another branch.** When an agent, or you, switched a
  task's worktree to another branch, the task panel showed the first branch's pull request
  beside the other branch's work, and Push pushed the first branch, so the new commits never
  left the machine. Push, the pull request, its checks and a cloud agent's starting point are
  now those of the branch the worktree is on.

## [0.2.2] - 2026-11-22

### Added

- **Swarmed updates itself.** About shows whether a newer version is out, and **Update and
  restart** installs it. With **Update automatically** on, as it is unless turned off under
  Settings → About, Swarmed looks at launch and every few hours, downloads a new version, and
  installs it when you quit; a dot on the version in the corner says one is ready. Off, nothing
  is fetched until About opens, and nothing is installed unless you ask. An update is installed
  only if it is signed with the release key, for the version it claims to be; one that could not
  be put in says why at the next launch. An app built from the sources is never updated. This version still has to be installed by hand: the
  ones after it update from here.
- **`swarmed-core`: `Settings` has `updates`,** an `UpdateMode`: `automatic` or `when_asked`.
- **A swarm dictionary,** in Settings just before About, in the swarm's styles. It lists every
  swarm word with the plain word it stands for and what that is, and you can search it. It is
  made from the words the app uses, so it always matches them.

### Changed

- **The swarm's styles reach further.** Settings is the Evolution Chamber and the keyboard
  shortcuts are Reflexes. The version is an evolution: `e0.2.1` in the corner, "Evolution 0.2.1"
  in About. Untitled sessions, empty and loading sessions, forks, changes, files, sub-agents,
  actions, the inbox, search and the activity charts now take the swarm's words where they still
  had the plain ones. True swarm goes all the way. Repositories and tasks are colonies and
  broods, a worktree is a cell, a branch a strain and the base branch the mother strain.
  Committing is sealing, pushing is releasing, and a pull request is an offering. Agents are
  species, models minds, MCP servers symbionts, skills genes, prompts pheromones, and the rules
  are the hive law. Questions, errors and setting hints stay plain, and so does everything an
  agent is given. The plain style reads as before.

### Fixed

- **`url` 2.5.9, for RUSTSEC-2026-0592:** in 2.5.8, `Url::origin()` on a URL nested in many
  `blob:` prefixes overflowed the stack and ended the process. Swarmed calls it itself only in
  a build run from the sources, but Tauri and its web view's crates use `url` as well.

- **An OpenCode session left on "Default model" runs on the first model listed for OpenCode
  in Settings,** and the model menu names it. It used to run on OpenCode's own default,
  whichever model OpenRouter added last, which changes without notice and may be one the
  account's allowed providers don't serve: a first message could fail with "No allowed
  providers are available for the selected model". The start of the session also named a
  model other than the one the message ran on. A `model` set in your own `opencode.json`
  stays OpenCode's default.
- **`swarmed-core`: `AgentInfo` and `AcpBackend` have `default_model`,** what a session that
  leaves the model open runs on where Swarmed chooses it; `None` leaves it to the agent.

## [0.2.1] - 2026-11-21

### Changed

- **Removing a task in the app deletes its local branch too,** unless the task started from
  that branch, or commits on it are on neither the base nor a remote, which a forced removal
  can leave: then the branch is kept, and the removal says so. A branch on a remote is never
  touched. `swarmed task rm` keeps the branch as before, unless given `--delete-branch`.
- **`swarmed-core`: `NewTaskOptions` has `free_name`,** which steps past a taken name to
  `name-2` and so on, and `RemoveOptions::delete_branch` keeps a branch whose commits exist
  nowhere else. `Error` has the variants `BranchExists`, `TaskFolderExists`,
  `NoFreeTaskName` and `Migration`.

### Fixed

- **A new session no longer shows the conversation of one culled before it.** A deleted
  session's number could be given to the next new one, which then showed what the window still
  kept of the old conversation. Numbers are now never given twice, and what is kept of a culled
  session, or of a removed task's sessions, is forgotten.
- **A new task's name no longer collides with a branch.** A name made up from the prompt now
  steps past the names of removed tasks and branches here or on a remote, to `name-2` and so
  on, where creating the task used to fail with "a branch named … already exists".
- **Removing a task also deletes what its sessions left:** messages still waiting to be sent,
  views nobody read, and the files handed to their agents, which can hold MCP servers' secrets.

## [0.2.0] - 2026-11-21

### Added

- **A Claude Code command whose screen exists only in its own terminal opens there in one
  click.** The line that says so, under `/vim` or `/privacy-settings`, has "Open in Claude
  Code". It starts Claude Code on that command in the session's terminal, in place of the shell
  until you quit it or go back to the shell. It runs with your own sign-in, in a conversation of
  its own, and nothing it shows is sent to the agent. The usage screen has the same button for
  `/usage-credits`, where Claude Code buys usage credits and sets their monthly cap. An
  action's command still goes to the shell, which is shown again for it.
- **The coins warn before a limit is reached.** Once a usage window is 75% used, as Claude Code
  starts to warn, they carry a small yellow triangle, red once a limit is used up, and the bars
  in the card and the overview turn yellow and red likewise. Extra usage's bar is grey now, so
  that yellow always means a warning.
- **The coins at the top right of a Claude Code session show your usage as it is now.** They
  open an overview of the plan's limits, extra usage and what the session spent, with a bar for
  each that carries its share, and ask Claude Code for the figures as they open, with nothing
  sent to the model and nothing added to the conversation. The context card keeps the figures
  last heard, from a turn, the coins or `/usage`, now with a thin bar under each limit.
- **Claude Code's own commands do in Swarmed what they do in a terminal.** `/usage`, `/status`,
  `/context`, `/cost`, `/memory`, `/skills`, `/hooks` and `/mcp` show their screen in the
  conversation, with your plan's limits as bars, instead of a block of text or "isn't available
  in this environment". `/model`, `/effort` and `/config` ask where the conversation stands and
  are set by your answer; `/model opus` sets it at once. None of them is sent to the model or
  interrupts a turn. The list after `/` says which commands are shown here, which ask here,
  and which are not sent, with what to do instead; those cannot wait in the queue either.
  Any other command that only opens a screen in Claude Code's terminal, such as `/vim`, is
  said to, instead of "isn't available in this environment" as if the agent had answered.
  `/usage-credits` shows your usage and extra usage, and says that credits are bought in the
  terminal. `/clear`, `/new` and `/reset` are not sent: Claude Code would forget the
  conversation while the session went on showing it, so they point to a new session. `/cd`
  and `/add-dir` are refused, since a session works in its task's worktree, and so are
  `/remote-control`, `/teleport` and `/desktop`, which would hand the session elsewhere.
- **The context window's card shows your extra usage:** what is spent beyond your plan this
  month, billed at API prices, against the monthly cap you set, and when this session's turns
  run on it. When a plan's limit is reached and Claude Code goes on with extra usage, the
  conversation says so, once, instead of "Usage limit reached".
- **The context window's card shows your usage limits and what the session has spent.** For
  Claude Code, each usage window (5-hour, weekly and the like) with how much is used and when it
  resets; for any agent that reports a cost, what the session has spent in all, and whether that
  is billed or covered by a subscription. Agents over the Agent Client Protocol report no limits.

### Changed

- **`swarmed-core`: `Core::task_remove` and `Core::project_remove` return what was passed
  over** (`Vec<String>`) instead of nothing; `Core::session_send` and `Core::session_message`
  do Claude Code's own commands themselves instead of sending them; and `AgentEvent`,
  `AgentCommand` and `Error` have new variants, which a `match` over them has to cover.
- **`swarmed-core`: `Core::slash_commands` returns each command with what is done with it**
  (`SlashCommand`: its name, its kind and a note) instead of only its name.
- **Removing a task no longer waits for its worktree to be deleted, and only unsaved work stops
  it.** The worktree is moved aside and deleted in the background; what is not deleted yet, or
  could not be, is counted in Settings under what Swarmed takes up. A `stop` or `teardown` that
  fails or takes over a minute is passed over, and what was passed over is shown afterwards.
  The dialog's "Keep it" button is now "Close", and closing it does not stop a removal under
  way.
- **An environment cannot be removed while a task still uses it.**
- **The button that ends a session is the last in the session's header,** at the far right, apart
  from the ones that carry the session on.
- **The task panel opens a task in your terminal or editor from two icons** beside the one that
  hides the panel. Which terminal and editor they open is chosen in Settings, so the panel no
  longer has a menu of editors of its own.
- **The swarm's icons and words are called True swarm and Weak swarm** in Settings →
  Appearance: True swarm, which a new installation starts in, renames the tree too, and Weak
  swarm keeps the plain names there. Nothing else about them changed, and a setting saved
  before keeps its choice.
- **The plain icons and words are called Boring** in Settings → Appearance. Nothing else about
  them changed, and a setting saved before keeps them.

### Fixed

- **What a program prints as it ends in a session's terminal is no longer lost.** On a Mac, the
  last lines of one that printed and ended at once could go missing.
- **What sessions cost is no longer counted many times over.** Claude Code reports the
  conversation's running total after every turn and keeps it when a session is resumed, but
  the costs in Settings, the turn statistics and the context card's "spent here" started it
  over at every turn. So they added each turn's whole running total again, and a session that
  had spent $1.09 could show $6.47. A total that goes down, as after `/clear`, still counts whole.
- **A task whose removal failed halfway can be removed.** "Remove anyway" now deletes what is
  left of its worktree, where it used to fail every time once git had lost track of it.
- **Removing a task ends what still runs in its worktree,** such as a stack started by hand in
  its terminal, before deleting it. Such a stack used to keep running, recreating files as they
  were deleted, which made the removal fail.
- **The button that takes a cloud task off the list shows on hover and asks first.** It used to
  be invisible, and one click took the task off at once.
- **A usage warning from Claude Code no longer reads as a limit reached.** A window filling up
  is said as a warning, with how much of it is used, once rather than after every turn. When a
  window resets on another day, the day is given as well as the time.
- **A stack that would not end when Swarmed quits is found again by the next one,** as it
  already was after stopping a single stack.

## [0.1.0] - 2026-11-21

The first release: a macOS app and a `swarmed` command over one Rust core. Swarmed is not signed
with an Apple Developer ID yet, so macOS asks before opening it the first time when it comes
through Homebrew or a browser.

### Added

- **A task is a branch in a worktree of its own.** Add a git repository, say what you want done,
  and Swarmed creates the branch and a worktree under `~/swarmed/<project>/<task>`, runs the
  repository's setup hook, and starts an agent there. Nothing is written into the repository
  itself.
- **Any agent.** Claude Code runs with its own login and configuration; Codex, OpenCode,
  Antigravity and any agent that speaks the Agent Client Protocol are set up from Settings →
  Agents or in `agents.toml`. Swarmed never signs you in to an agent and keeps no GitHub token: it
  uses each agent's own login and your `gh`. A new session's agent can be picked until its first
  message, and a conversation can be cloned onto another agent.
- **The conversation.** Replies stream as they are written, with syntax highlighting, and HTML an
  agent hands over is shown in a sandbox on an origin of its own. The transcript says what the
  agent is doing and how long each turn took. Messages queue while the agent works; files can be
  picked or dropped on the window; commands, skills and saved prompts are offered after a slash.
- **Supervision.** Permission requests are answered in the conversation, and an agent's questions
  by arrow keys, number or click. Auto mode, plan mode, the model and its effort are set per
  session and can change mid-session.
- **Sessions.** Rename them by hand or by a model, fork one from any message into a new session
  that holds that message and what followed, close, archive, reopen or delete them, and search
  what was said in any of them. Unread answers are marked, and notifications and a count on the
  Dock icon say when a session needs you, finishes or fails; ⌘I lists everything that waits.
- **Sessions working together.** Agents get tools to see, read, message, start and close other
  sessions, and spawned sessions are listed under the one that started them. Claude Code's
  sub-agents appear under their session while they work. One prompt can go to several agents at
  once, and work can be handed to a Codex cloud agent or a Claude Code cloud session: from a
  session too, as a brief its agent writes or with the whole conversation.
- **The task panel.** Changed files with their diffs, comments on lines sent to a session, a Files
  tab, commit with a message the session's agent writes, push, and a pull request whose title and
  description are written for you, with its checks summed up in a line that unfolds into the list,
  failures first. Two tasks' changes can be compared, and a worktree opened in the editor, the
  browser or the terminal application.
- **A terminal in each session**, whose output the agent sees, configured in JSON; processes a
  task's agents left running are listed and can be stopped.
- **Environments.** Named environments per repository with their ports and variables, a start
  command that keeps running beside the setup hook, and snapshots of the files git ignores, so a
  new task starts set up like an earlier one.
- **One pool of MCP servers and skills.** The servers configured for Claude Code (its plugins'
  too), Codex and OpenCode, and Swarmed's own, go to every agent that lacks one by that name, read
  when a session starts (a repository's own `.mcp.json` only once approved in Claude Code); skills from every agent and from the task's repository likewise.
- **Your own setup.** Rules every agent is given, notes on a repository and on a task, actions of
  your own, a status line from built-in pieces or a script, keyboard shortcuts, and API keys kept
  in the macOS Keychain for agents that need them. Agents can propose configuration changes;
  rules, environments and commands change only after your yes.
- **Looks.** Six colour palettes, Swarm among them with its own words and marks, the classic,
  senior and custom layouts, and the text size.
- **What it costs.** What the agents report their work cost, by day and by task; turns by day and
  model in charts; and what Swarmed takes up on disk and is using right now.
- **About, and a menu bar of its own.** Swarmed's menu has About, Settings and Keyboard
  Shortcuts. The About view, also in Settings and behind the version in the sidebar's top corner,
  says what Swarmed is and which version is installed, and links to its source.
- **The `swarmed` command** for repositories, tasks, sessions, agents, keys and snapshots from a
  terminal. `SWARMED_FAKE_AGENT=1` swaps in a scripted agent that spends no tokens.
- **Installing:** an install script, a Homebrew cask that also puts `swarmed` on the PATH, and
  `cargo install swarmed` for the command alone.

[Unreleased]: https://github.com/ryckakas/swarmed/compare/v0.4.42...HEAD
[0.4.42]: https://github.com/ryckakas/swarmed/compare/v0.4.41...v0.4.42
[0.4.41]: https://github.com/ryckakas/swarmed/compare/v0.4.40...v0.4.41
[0.4.40]: https://github.com/ryckakas/swarmed/compare/v0.4.39...v0.4.40
[0.4.39]: https://github.com/ryckakas/swarmed/compare/v0.4.38...v0.4.39
[0.4.38]: https://github.com/ryckakas/swarmed/compare/v0.4.37...v0.4.38
[0.4.37]: https://github.com/ryckakas/swarmed/compare/v0.4.36...v0.4.37
[0.4.36]: https://github.com/ryckakas/swarmed/compare/v0.4.35...v0.4.36
[0.4.35]: https://github.com/ryckakas/swarmed/compare/v0.4.34...v0.4.35
[0.4.34]: https://github.com/ryckakas/swarmed/compare/v0.4.33...v0.4.34
[0.4.33]: https://github.com/ryckakas/swarmed/compare/v0.4.32...v0.4.33
[0.4.32]: https://github.com/ryckakas/swarmed/compare/v0.4.31...v0.4.32
[0.4.31]: https://github.com/ryckakas/swarmed/compare/v0.4.30...v0.4.31
[0.4.30]: https://github.com/ryckakas/swarmed/compare/v0.4.29...v0.4.30
[0.4.29]: https://github.com/ryckakas/swarmed/compare/v0.4.28...v0.4.29
[0.4.28]: https://github.com/ryckakas/swarmed/compare/v0.4.27...v0.4.28
[0.4.27]: https://github.com/ryckakas/swarmed/compare/v0.4.26...v0.4.27
[0.4.26]: https://github.com/ryckakas/swarmed/compare/v0.4.25...v0.4.26
[0.4.25]: https://github.com/ryckakas/swarmed/compare/v0.4.24...v0.4.25
[0.4.24]: https://github.com/ryckakas/swarmed/compare/v0.4.23...v0.4.24
[0.4.23]: https://github.com/ryckakas/swarmed/compare/v0.4.22...v0.4.23
[0.4.22]: https://github.com/ryckakas/swarmed/compare/v0.4.21...v0.4.22
[0.4.21]: https://github.com/ryckakas/swarmed/compare/v0.4.20...v0.4.21
[0.4.20]: https://github.com/ryckakas/swarmed/compare/v0.4.19...v0.4.20
[0.4.19]: https://github.com/ryckakas/swarmed/compare/v0.4.18...v0.4.19
[0.4.18]: https://github.com/ryckakas/swarmed/compare/v0.4.17...v0.4.18
[0.4.17]: https://github.com/ryckakas/swarmed/compare/v0.4.16...v0.4.17
[0.4.16]: https://github.com/ryckakas/swarmed/compare/v0.4.15...v0.4.16
[0.4.15]: https://github.com/ryckakas/swarmed/compare/v0.4.14...v0.4.15
[0.4.14]: https://github.com/ryckakas/swarmed/compare/v0.4.13...v0.4.14
[0.4.13]: https://github.com/ryckakas/swarmed/compare/v0.4.12...v0.4.13
[0.4.12]: https://github.com/ryckakas/swarmed/compare/v0.4.11...v0.4.12
[0.4.11]: https://github.com/ryckakas/swarmed/compare/v0.4.10...v0.4.11
[0.4.10]: https://github.com/ryckakas/swarmed/compare/v0.4.9...v0.4.10
[0.4.9]: https://github.com/ryckakas/swarmed/compare/v0.4.8...v0.4.9
[0.4.8]: https://github.com/ryckakas/swarmed/compare/v0.4.7...v0.4.8
[0.4.7]: https://github.com/ryckakas/swarmed/compare/v0.4.6...v0.4.7
[0.4.6]: https://github.com/ryckakas/swarmed/compare/v0.4.5...v0.4.6
[0.4.5]: https://github.com/ryckakas/swarmed/compare/v0.4.4...v0.4.5
[0.4.4]: https://github.com/ryckakas/swarmed/compare/v0.4.3...v0.4.4
[0.4.3]: https://github.com/ryckakas/swarmed/compare/v0.4.2...v0.4.3
[0.4.2]: https://github.com/ryckakas/swarmed/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/ryckakas/swarmed/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/ryckakas/swarmed/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/ryckakas/swarmed/compare/v0.2.2...v0.3.0
[0.2.2]: https://github.com/ryckakas/swarmed/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/ryckakas/swarmed/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/ryckakas/swarmed/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/ryckakas/swarmed/releases/tag/v0.1.0
