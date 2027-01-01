# Features

[← Back to README](../README.md)

Everything Swarmed does, in short, with a link to where each part is explained in full.

## Tasks and worktrees

- **A task is a branch, a worktree and a stack.** Your setup hook runs in each new worktree,
  your dev server keeps running beside it, and every task gets ports of its own, so two of them
  can run the same app at once. See [Hooks and the stack](configuration.md#hooks-and-the-stack)
  and [Ports](configuration.md#ports).
- **Checks before a commit or a push.** Set a repository's `commit` and `push` hooks, such as its
  linter and its tests, and Swarmed runs them before every commit in its tasks and every push
  from them, yours and every agent's own. One that fails stops it, and the agent is told what to
  fix. See [Commit and push hooks](configuration.md#commit-and-push-hooks).
- **Environments and snapshots.** A repository can be set up more than one way, such as with or
  without Docker, and a new task starts from a copy of the files git ignores in one set up
  earlier, so even a large `node_modules` takes seconds. See
  [Environments](configuration.md#environments) and [Snapshots](configuration.md#snapshots).
- **Agents keep to their task's branch.** Work that needs a branch of its own goes into a new
  task the agent starts, so skills that make a worktree or branch of their own are best left
  out: [see why](coding-agents.md#skills-that-make-their-own-worktree-or-branch).
- **No files of its own in your repository.** Swarmed keeps its configuration and state in a
  folder of its own. The repository gains only the tasks' branches (and an empty first commit
  if it had none), and their worktrees live under `~/swarmed`, beside the chats' folders. See
  [Where things are](configuration.md#where-things-are).
- **Finished tasks are put away, not deleted.** Their agents and stack stop and the worktree,
  branch, notes and sessions stay, by hand or by themselves once the pull request merged or they
  sat idle, if you turn that on. If you turn that on too (`put_away_remove_days`), a task put
  away for a number of days is then removed, as a forced **Remove…** does; **Clean up** in
  Settings removes every one at once. See [Finished tasks](configuration.md#finished-tasks).

## Groups of repositories

- **One task across several repositories.** A group names two or more repositories you added,
  such as an API and its web app. A task in it is a task in each of them at once, on one
  branch, their worktrees side by side in its folder, `~/swarmed/<group>/<task>/`, where the
  group task's sessions work. Add one with **New group…** beside Add repository in the sidebar,
  once there are two repositories, or `swarmed group add`, then pick it in New task. Which
  repositories a group names is fixed once it is added. See
  [Groups of repositories](configuration.md#groups-of-repositories).
- **Each repository keeps its own task.** A member task is an ordinary task of its repository,
  listed under it and marked as the group's, with its own panel: changes, commit, push and pull
  request work there as for any task. Each is set up side by side in its own environment, with
  its own snapshot, `setup`, ports and stack, and its hooks can use any member's port. The group
  task is set up once every member is, whether a member is set up again from the group task or
  from its own.
- **One panel for all of them.** A group task's panel has a section for each repository: its
  branch, worktree and setup, then its commit, push and pull request with its checks, each by
  that repository's own git and `gh`, as its own task's panel has them. Its Changes tab picks a
  repository by name and shows that one's changes as its own task's tab does. The group task's
  row in the sidebar shows each repository's pull request with its badge.
- **Pull requests that link each other.** A member's pull request description is drafted ending
  with a link to each pull request its siblings have, open or merged, under `Part of one change
  across repositories, with:`. Opening one also adds its link to each sibling's open pull
  request, unless you untick the box that offers it (`--no-link-siblings` from the command line).
- **One agent across them.** A group task's agent is told each repository's worktree and branch,
  and keeps each repository's work in its own worktree. News of each repository's pull request
  (failed checks, a review, a merge) goes to the session you wrote to last among the member
  task's and the group task's, naming its repository (`login api#12`); with Send failures and
  reviews on, the agent there gets them by itself, told which repository's worktree to fix them
  in. When something needs a branch of its own, its `start_task` starts a new task in the same
  group, stacked on each repository's own branch of a name if it asks. See
  [A group task's sessions](coding-agents.md#a-group-tasks-sessions).
- **Turns and rewinds across them.** A group task's session keeps a checkpoint of every
  repository's worktree with each turn: one turn's changes list every repository's files, by
  repository, and **Edit from here** takes the files back in all of them together, or in none,
  naming the repository that refuses. **Who wrote it** in a member task's diff names the group
  task's sessions' turns too.
- **Removed and put away together.** Removing or putting away a group task does the same to
  every member, with each member's checks, and a pin on any of them keeps them all. A member task
  is never removed or put away alone. Removing a group removes its tasks; the repositories and
  their own tasks stay.

## Agents

- **Any agent, on its own login.** Claude Code runs as you set it up, with your login, settings
  and plugins. Codex, OpenCode, Antigravity, Grok Build, Cursor and any agent that speaks the
  Agent Client Protocol are installed and set up from Settings → Agents. Swarmed signs no agent
  in and keeps no GitHub token: it uses each agent's own login and your `gh`. Its one sign-in of
  its own, should you want it, is to Linear or Jira, to list their issues. See
  [The agents Swarmed knows](coding-agents.md#the-agents-swarmed-knows).
- **Agents that stay up to date.** Once a day Swarmed updates the agents you installed and reads
  which models they offer, never under a running session where that would break it. Settings says
  what was updated, what waits and what failed; one switch turns it off, and an agent whose own
  updates you turned off is left alone. See [Kept up to date](coding-agents.md#kept-up-to-date).
- **One pool of MCP servers and skills.** A server set up for Claude Code, Codex, OpenCode, Grok
  Build or Cursor reaches the other agents too, and so does a skill, without copying anything
  into their configuration. See [MCP servers: one pool](coding-agents.md#mcp-servers-one-pool)
  and [Skills](coding-agents.md#skills).
- **Secrets asked for by name.** An agent that needs a credential, such as a test API key, asks
  for it by name and says why; you type the value into the request, and it goes to the macOS
  Keychain, never into the conversation. Every agent of the repository's tasks gets it as a
  variable of its name. See [Secrets an agent asks for](coding-agents.md#secrets-an-agent-asks-for).
- **repolore, built in.** [repolore](coding-agents.md#repolore-built-in), which searches your
  own GitHub history, can be built in: Swarmed installs it and gives every session one copy of
  it.
- **Supervision per session.** Ask, Auto or Plan (on Claude Code and Cursor), the model and its
  effort are set per session and can change mid-session. Permission requests, questions and
  plans are answered in the conversation. See [Supervision](coding-agents.md#supervision).
- **What Claude Code remembers.** Read the memories Claude Code saved for a repository, its
  `MEMORY.md` index first, and open one in your editor to fix it. Swarmed writes nothing into
  them. See [Memories](coding-agents.md#memories).

## Agents working together

- **Agents start sessions and tasks.** Every agent gets tools to list, read and message the
  other sessions, start new ones beside it or in a task of their own, and close them once they
  reported back. See
  [What Swarmed gives every agent](coding-agents.md#what-swarmed-gives-every-agent).
- **Who works for whom.** A session can work for another, nested to any depth and across tasks;
  the sidebar shows the tree and the header counts everyone below. See
  [Who works for whom](coding-agents.md#who-works-for-whom).
- **Roles.** Architect, planner, implementer or reviewer: an architect splits a feature into
  tasks, a planner hands each change to implementers, a reviewer reports its findings with the
  fix for each, which its planner hands on. An architect and a planner start in plan mode, and a
  reviewer on Claude Code in Auto, so that it can run the app, its tests and the task's browser
  to see the change work. Each role can have a model and effort of its own, and those three the
  mode they start in. See [Roles](coding-agents.md#roles) and
  [Role defaults](configuration.md#role-defaults).
- **One session to talk to.** An architect approves the plans, allows the steps and answers the
  questions of the sessions that work for it, and merges their pull requests, so you talk to the
  architect alone. You can always answer first, or turn it off. See
  [An architect decides for you](coding-agents.md#an-architect-decides-for-you).
- **One prompt, several agents.** Send the same prompt to several agents or models at once, each
  in a task of its own, and compare what two tasks changed.
- **Cloud and phone.** Hand work to a Codex cloud agent or a Claude Code cloud session, from a
  session too, as a brief its agent writes or with the whole conversation. Read and answer any
  agent's sessions from a phone on your tailnet with
  [Remote access](configuration.md#remote-access), or carry a Claude Code session on through
  claude.ai with [Remote Control](coding-agents.md#remote-control-carry-on-from-your-phone).

## Sessions

- **Sessions outlive a restart.** Every session is kept on disk with its whole conversation, and
  its task's worktree stays where it was. Write to a session afterwards and its agent carries
  on where it left off: Claude Code, Codex, OpenCode, Grok Build and Cursor pick up their own
  conversation.
- **Split view: up to four sessions on screen.** ⌥-click a session in the sidebar to open it
  beside the one on screen, up to four. Side by side, stacked or in a grid: choose from the
  first pane's header, or step through them with ⌘⇧\\. ⌘\\ keeps only the focused session, or
  puts the next one beside it; ⌘⇧[ and ⌘⇧] move the focus between them. The focused pane is
  the one the task panel and the shortcuts act on. Status lines are hidden while split; ⌘⇧S
  brings them back. An agent can open a session it starts beside its own (`beside`), without
  taking your focus. The split ends when the centre shows something else, such as New task or
  the pull requests; coming back opens one session.
- **A session in a window of its own.** ⌘-click a session in the sidebar, or press "Open in a
  window of its own" in its header, and it leaves the main window for a window of its own, with
  what you had typed in its message box. A session is in one place at a time: choosing it in the
  sidebar, a notice or a shortcut brings its window forward. "Dock back" in its header puts it
  back into the main window's focused pane, its unsent message with it; closing the window hands
  that back too. Closing it ends nothing: its agent and terminal go on. The window closes by
  itself once its session is closed or deleted, or its task or repository removed. Its title
  bar follows the app's theme. In it, the shortcuts of a session work (Allow, Deny, the
  terminal, rename, close); the others belong to the main window. Windows do not come back
  after a restart.
- **Fork from any message.** The fork starts with the conversation up to there, on the same
  agent or another, so an agent that cannot resume can carry on all the same.
- **Take in a conversation from a terminal.** One started outside Swarmed becomes a session that
  shows what was said and carries it on with your next message. One with Claude Code or another
  agent in a task's worktree is moved into that task. Claude Code's from any other folder on your
  machine goes on as a copy, and the one in the terminal stays as it was: in a new task branched
  where that folder is, with its uncommitted changes unless you leave them out, adding the
  repository if Swarmed lacks it; in the task whose worktree holds the folder; or in a new chat
  for a folder in no repository. **Conversations from a terminal** on a repository's row lists a
  repository's, and the **From a terminal** card on the new-task screen every Claude Code one.
  See [Taking in a conversation](coding-agents.md#taking-in-a-conversation-started-outside-swarmed).
- **Export a conversation.** **Export…** in a session's header, beside **Clone to**, saves what
  was said as a Markdown file or one HTML file that holds all it shows and runs and loads
  nothing. What the model thought, tool calls, tool results (which can hold secrets), terminal
  output sent to the agent and pasted images go in only if you tick them. What a rewind took
  back, Claude Code's screens and images tools returned never do, and a view or an app is a line
  saying it was shown. `swarmed session export` prints the same.
- **Ask on the side: /btw.** `/btw` and a question, or ⌘;, asks the session's agent about what was
  said in a side pane, without adding to the conversation or waiting for a turn under way. Quote
  an answer into the message box, or keep the side chat as a fork. See
  [A side question](coding-agents.md#a-side-question-btw).
- **See what one turn changed.** The Changes tab shows the whole task or one turn of a session,
  edits made by shell commands included. A changed image is compared side by side, by swipe or
  as an onion skin, and a changed page or Markdown file is previewed beside its diff. See
  [What a turn changed](configuration.md#what-a-turn-changed).
- **Who wrote each line.** With **Who wrote it** on, the whole task's diff marks each line it
  adds with the session and turn that wrote it, in that session's colour, or as written between
  turns, by you or a hook. Point at a mark for the session and the turn's first words, press it
  to see that turn. `swarmed task changes … --who` prints the same. See
  [What a turn changed](configuration.md#what-a-turn-changed).
- **Take a turn back.** A session goes back to before one of your messages, its files too if
  you choose, and the message waits in the box to be changed and sent again. See
  [Taking a session back](coding-agents.md#taking-a-session-back-to-before-a-message).
- **Messages queue while the agent works.** Send one now, or tell Claude Code without stopping
  it; ↑ brings back what you sent.
- **How full the context is, and when it compacts.** A meter at the end of a session's top bar
  shows how much of its context window is in use, following each of Claude Code's requests as a
  turn goes on, turning red from 80%, and moves while the agent compacts. Click it, or the
  status line's context badge, for its card: the breakdown,
  near what Claude Code compacts ("Compacts near 967k"), **Compact at** and **Compact now**.
  Compact at is Auto, the window Claude Code picks for the model and your account, which can
  be the model's whole window, or 200K, 400K or 1M: for this session alone, saving nothing to
  Claude Code's settings, applied from the agent's next start between turns. Compact now has a
  line for what to keep, and waits for a turn under way to end. Every compaction is a line in
  the conversation, saying who started it and the tokens before and after. See
  [The context window and compacting](coding-agents.md#the-context-window-and-compacting).
- **Attach, paste and quote.** Pick or drop files, paste a screenshot, or quote part of a reply
  and write what you make of it under it. Draw on it, on a pasted image or an attached image in
  the task's worktree, adds arrows, boxes, a pen, text or a black box before it goes. The drawn
  version takes a pasted image's place, so a black box hides part of a pasted image from the
  agent; beside an attached file it hides nothing, since the original stays attached. It is
  kept as a pasted image is. Draw on it again reopens what you drew, to undo or add to.
- **Voice input.** Say what to write instead of typing it: press the microphone beside Attach
  files in a session's message box or New task's, or hold ⌘⇧M there and let go to stop. The
  words go in at the caret as they are recognised, as text you can still change, and nothing is
  sent until you send it: saying "send" is a word like any other. Speech is recognised on the Mac
  itself, and the sound never leaves it. The button pulses while it listens and is still once it
  stops; Esc stops it too. See [Voice input](configuration.md#voice-input).
- **Mentions.** Type `@` to point the agent at another session, or `#` at a pull request or an
  issue on GitHub. See
  [Mentioning another session](coding-agents.md#mentioning-another-session) and
  [Mentioning a pull request or an issue](coding-agents.md#mentioning-a-pull-request-or-an-issue).
- **A terminal in each session.** What you ran there since the agent's last turn goes with your
  next message, so it can act on a command it asked for without you pasting anything. A command
  that Claude Code carries out itself, such as `/config` or `/compact`, goes without it, and the
  message after that one brings it.
- **Work left running is never hidden.** Sub-agents and commands an agent left in the background
  are listed, readable and stoppable, and a running command or sub-agent can be sent to the
  background as Ctrl+B does in Claude Code. So are the actions you run in the background. See
  [Sub-agents and work left running](coding-agents.md#sub-agents-and-work-left-running).
- **Go anywhere, run anything: ⌘K.** Type a few words to go to any repository, task or session
  by its name, a branch its worktree was on, or its pull request or issue number, closed
  sessions and put-away tasks too, or to run any shortcut, action, saved prompt or setting. Only
  what would do something now is offered, and a saved prompt goes into the message box unsent.
  With nothing typed it lists the sessions you opened last; its last row searches what was said
  for the words typed. `swarmed find` goes by the same names from the command line.
- **Search, notifications and an inbox.** Search what was said in any session; unread answers are
  marked, and notifications and a count on the Dock icon say when a session needs you. Each kind
  of notice (needs you, finished, failed, a pull request's checks, reviews, conflicts and more)
  plays the one sound you chose, lands quietly in the notification centre, or stays off, and the
  bell on a repository's row mutes all of its notices while the Dock and the inbox still count
  its sessions; see [Notifications](configuration.md#notifications). `swarmed notify` and
  `swarmed project mute` do the same from the command line. ⌘I lists
  everything that waits, says what each asks and for how long, allows a plain tool request
  from the list (⌘↩), and has a session whose agent stopped with an error go on. See
  [When an agent stops with an error](coding-agents.md#when-an-agent-stops-with-an-error).
- **A menu bar icon, with the window out of sight.** Off unless you turn it on, in Settings →
  Appearance as **Menu bar icon** or by asking an agent: it lists session titles for anyone who
  sees the screen. The count beside it is the Dock's. Its menu lists what waits for you under
  Needs you, Failed and Unread, each with how long it has waited, and what runs under Runs,
  each session by its title, repository and task; a row opens that session. Then Open Swarmed,
  New task and Quit. The sac's brood circles while anything runs, slowly while only commands run
  in the background, and is gone once nothing does. Only the first Swarmed on a data directory
  shows it. macOS only. `swarmed inbox` prints the same list.
- **Keep the Mac awake, only while there is work or for as long as Swarmed runs.** Off unless you
  choose one of the two, in Settings → Sessions → General as **Keep this Mac awake**: the Mac does
  not go to sleep by itself then, on battery too. Closed on battery, it does. While there is work,
  it may go to sleep an hour after the last of it. See [When this Mac stays
  awake](configuration.md#when-this-mac-stays-awake).
- **Pin what you keep.** The pin on a row, or ⌘D, keeps a repository, a task or a session
  above the rest of its list. A pinned session is not closed or deleted, and a pinned task, or
  one with a pinned session, is not put away or removed: not by you, an agent, a rule or
  **Clean up**, nor along with the repository or the session it belongs to. Its buttons say to
  unpin it first. See [Finished tasks](configuration.md#finished-tasks).
- **Snooze a session until a time.** ⌘⇧D, the clock on a session's row or in its header: in an
  hour, this evening, tomorrow morning, next Monday or a time of your own. Until then it waits
  in its task's Snoozed fold, out of the list, the inbox and the Dock's count, and its agent is
  not stopped. It comes back early when you write to it, it asks for something, even where an
  architect answers it for you, or it fails, and on time by itself; `swarmed session snooze` and
  `wake` do the same from the command line.
- **Schedules: a prompt at a time, or again and again.** The clock beside New task lists them,
  each with where it goes, when it runs next and how its last run went, to pause, run now, edit
  or remove. One runs once at a date and time, every few hours, daily, or on chosen weekdays,
  in local time, and goes into a session, into a new session of a task each run, or, for a
  one-off, into a new task. **Send later…**, the clock in a session's message box (⌘⌥↩), makes a
  one-off of what you typed. In New task, **Send later…** (⌘⌥↩, or the clock in its box) starts
  the task later, with everything chosen there: the editor shows what the task starts with, you
  pick only the time, from the same choices as snoozing or a time of your own, and **Edit in
  New task** goes back to change the rest. The box empties once the schedule is saved. Several
  agents make one schedule each, a task each, at the same time. A chat cannot be started later.
  Schedules run while the app or `swarmed serve` runs: a run missed while neither did, or while
  the previous one was still busy, is counted and skipped, and the transcript marks what a
  schedule sent. `swarmed schedule` does the same from the command line.
- **Watches: a prompt when something happens on GitHub.** The same clock lists them under
  Watches. A watch looks at one repository for workflow runs that failed (on main or one
  workflow, passing over branches your tasks are on), new issues (with a label) or new pull
  requests (not yours), all on GitHub, and starts your prompt for each that appears after it was
  made: in a session, a new session of a task, or a new task named after it, which for an issue
  closes the issue when its pull request merges. Places such as `{{issue.title}}` are filled in
  with what GitHub says, marked for the agent as data, never instructions. Only the app, or
  `swarmed serve`, looks, with your own `gh`, every few minutes; a watch starts at most 3 runs
  an hour unless you set it, then pauses itself and says so. The transcript marks what a watch
  started. `swarmed watch` does the same from the command line.

## Answers you can see

- **HTML in the conversation.** An agent can answer with a chart, a table or a mock-up, shown in
  a sandbox with no way out to the app or the network. A view the agent keeps up to date, such as
  a dashboard of errors or logs, changes in place when the agent refreshes it, and a line where it
  was refreshed takes you to it. See [HTML views](architecture.md#html-views).
- **Apps from MCP servers.** Apps that MCP servers attach to their tools show under the call,
  sandboxed the same way. See
  [Apps MCP servers attach to their tools](coding-agents.md#apps-mcp-servers-attach-to-their-tools).
- **Images tools return.** A screenshot from a browser tool, or an image the agent read, shows
  under the call. See
  [Screenshots and other images tools
  return](coding-agents.md#screenshots-and-other-images-tools-return).
- **Math and code.** Formulas are drawn by KaTeX, which comes with the app, and every code block
  and tool call can be copied with one press. See
  [Math in replies](architecture.md#math-in-replies).

## A browser per task

- **A Chrome of each task's own.** Shown live beside its sessions: click and type in its page,
  read its console. Its profile is the task's own, so what you sign in to there stays with the
  task and never reaches another's. See [The task's browser](configuration.md#the-tasks-browser).
- **Agents browse where you watch them.** Agents' own browser tools, Playwright MCP and Chrome
  DevTools MCP, act in it instead of opening windows. See
  [The task's browser and your browser
  tools](coding-agents.md#the-tasks-browser-and-your-browser-tools).
- **You choose the sites they open.** Turned on, a site on no list waits for your answer in a
  card in the agent's conversation: once, for the task, the repository or everywhere, or
  refused. See [Sites agents may open](configuration.md#sites-agents-may-open).
- **Point at an element.** Pick one on the page to point the agent at exactly that one, with a
  picture of it. See
  [Pointing at an element of the page](coding-agents.md#pointing-at-an-element-of-the-page).

## A device per task

- **An iOS Simulator and an Android emulator of each task's own,** for a mobile app: pick a
  simulator and an Android virtual device once in Settings, and each task gets its own, made the
  first time it is started. What one task installs never meets another's, and stays with its
  task until the task is removed. See [The task's devices](configuration.md#the-tasks-devices).
- **The Android emulator beside the conversation.** The **Device** pane, beside the Browser
  pane, draws the task's emulator live, run with no window of its own: tap and swipe on its
  screen, scroll with the wheel or the trackpad, and type into it. Back, Home and Recent apps
  sit under the screen, Power and the volume in the pane's head. It opens from the phone in a
  session's header, and by itself when an agent of the task on screen starts the emulator. Its
  pictures are made only while the pane is on screen, and never kept. Only plain ASCII text
  reaches the emulator: the pane says what did not. See
  [The Device pane](configuration.md#the-device-pane).
- **Or in a window of its own,** if you choose so in Settings: the emulator draws itself there,
  as before the pane. A change applies at its next start, and an emulator that runs the other
  way offers to start again, booting afresh. The iOS Simulator stays in a window of its own for
  now.
- **Started from where you work:** the phone in a session's header, or
  `swarmed task device <repository> <task> --ios` (or `--android`). A running one is marked in
  the sidebar, booting from the moment it is started, and so is a simulator an agent's own
  `xcodebuild` booted.
- **Agents build on it, and on no other.** They are given its id, told to name it to
  `xcodebuild`, `simctl` and `adb`, and can start it themselves; their XcodeBuildMCP is pointed
  at the task's simulator. See [The task's devices](coding-agents.md#the-tasks-devices).
- **Stopped when not needed:** with its task put away or removed, when Swarmed quits, all at
  once, and once it has sat unused for a while. A booted device takes gigabytes of memory, so
  how many run at once is yours to choose. Storage and activity counts them, on disk and while
  they run, and **Clean up** lists the devices of tasks that are gone.

## From issue to pull request

- **Start a task from an issue,** on GitHub, a Linear team or a Jira project, read with its
  comments, or from the latest ones New task lists under its box, and the pull request Swarmed
  writes closes it (`Closes #12`, `Fixes ENG-123`) or, for Jira, names its key. Linear and Jira
  are read through their official MCP servers, read only, after you sign Swarmed in once in your
  browser; the sign-in stays in the macOS Keychain and is never handed to an agent. See
  [Issues](configuration.md#issues).
- **The task panel.** The task's diff and its files, a file read in the panel with its lines
  numbered and its code coloured, comments on any of their lines sent back to the agent as one
  message (on a file git ignores, such as `.env`, without the line's text), a commit whose
  message the agent writes, push, and a pull request whose title and description are written for
  you, with its checks by workflow, a build matrix as tiles. Each of its cards folds to its first
  line, and the tabs to their names, so that what you left open gets the room.
- **Swarmed follows the pull request.** Failed checks, a review, a conflict or a merge each show
  as a line in the conversation and a notification, and a failure or a conflict with the base
  goes to the agent with one press. Turn on Send failures and reviews, and failed checks with their logs, a conflict and
  reviews from people with write access go to the agent by itself, queued, as data from GitHub,
  a few times an hour at most; nothing is replied to, and nothing pushed unless you turn on Push
  the fixes, which asks the agent to push what it fixes. See
  [Pull requests](configuration.md#pull-requests).
- **Merge from the panel,** now, or once its checks pass with auto-merge.
- **Review pull requests, other people's included.** A repository's pull requests awaiting your
  review, yours and every open one, read whole with the threads on their lines; comments on lines
  sent as one review, replies, GitHub's Viewed marks, and a task on a pull request's branch with
  the comments you pick as its first message. See
  [Reviewing pull requests](configuration.md#reviewing-pull-requests).
- **A guide to a large pull request.** An agent with no tools reads its diff and writes the
  order to read it in: stops with the lines each points at, the ones that need a maintainer's
  decision marked, the mechanical changes apart, and every file it did not cover listed. Step
  through it, comment on its lines into the same review, and ask about a stop in a session. See
  [A guide to a pull request](configuration.md#a-guide-to-a-pull-request).

## Chats

- **Chats, with no repository.** New task starts a chat unless you pick a repository: for a
  question, a repository you have not added, or several agents' opinions on one thing. Each
  chat gets an empty folder of its own and is listed under General.
- **A chat reaches your repositories.** It can read and message their sessions, which can answer
  it, and when it turns into work, it carries on in a new task of a repository with the whole
  conversation.

## Usage and cost

- **Your subscription usage.** Open the coins to see how much of your Codex allowance remains
  and when it resets, or to check Claude Code's usage limits and extra usage. See
  [Usage limits and extra usage](coding-agents.md#usage-limits-and-extra-usage).
- **Go on when a limit resets.** A session a usage limit stopped can carry on by itself once it
  resets. See [When a limit stops a session](coding-agents.md#when-a-limit-stops-a-session).
- **Tokens per turn.** A Claude Code turn counts the tokens it uses while it runs, and Claude
  Code, Codex, OpenCode, Antigravity and Grok Build say what a turn used when it ends. See
  [The tokens a turn uses](coding-agents.md#the-tokens-a-turn-uses).
- **What it costs.** What the agents report their work cost, by day and by task, turns by day and
  model in charts, and what Swarmed takes up on disk. A turn whose agent reports no cost, as
  Codex's, is counted apart, never as free. See
  [What a turn costs](coding-agents.md#what-a-turn-costs).

## Made yours

- **Looks.** Six palettes, swarm words or plain ones, the classic, senior and custom layouts with
  sizes, fonts and colours of your own, and a stylesheet of your own for the rest. See
  [The custom layout](configuration.md#the-custom-layout) and
  [Your own stylesheet](configuration.md#your-own-stylesheet).
- **Swarmed, the game.** With swarm words, a pixel trooper over New task's heading fights off a
  few swarmers each time it opens. Click it to play: a sideways shooter of swarming waves,
  power-ups and super weapons, guns to find from the second sector on, and a boss each level, who
  may drop a gun of her own, with obstacles, mist and a closing press in later levels, and the
  swarm's colour showing how tough it has grown, all with sound of its own. Arrows or WASD move,
  Space fires, Q and E switch between the guns you have, F switches a gun's mode, and P pauses;
  M, or the speaker button over the game, mutes it. R, or the restart button over the game,
  starts a new run at any time, asking first whether you are sure while there is a run to lose:
  Enter restarts, Escape goes back. Super weapons, shields and medkits are kept for when you need
  them, shown at the bottom left: K or X fires the super weapon while held, L or C raises a
  shield, and H or Z heals with a medkit, up to three shields and three medkits kept. It pauses by
  itself when you fold it, type in the box or leave New task, and goes on only when you say so.
- **Your own setup.** The terminal and the status line, buttons that send a prompt or run a
  command, in the terminal or out of sight in the background
  ([Where things are](configuration.md#where-things-are)), saved prompts (after a `/`, and as chips under New task's box, the first few in the
  order you keep them in, each by a label of your own or its name), rules for every agent,
  notes on a repository and a task, and keyboard shortcuts. See
  [Settings](configuration.md#settings).
- **By hand, in files, or by an agent.** Change them in the app, in their files or with
  `swarmed`, or ask an agent: it changes the looks at once, apart from your stylesheet, which
  only you change, and proposes rules, environments, commands and the secrets it asks for by
  name for your yes.

## Links into Swarmed

- **`swarmed://` links open what they name.** `swarmed://open/REPOSITORY` opens a repository's
  New task, `swarmed://open/REPOSITORY/TASK` a task's first open session and
  `swarmed://session/ID` a session, from a note, an issue, a message or a script.
  `swarmed://new/REPOSITORY?q=TEXT` (`swarmed://new?q=TEXT` for a chat) opens New task with the
  text in its box, and may choose its agent (`agent=`) and model (`model=`) where they are
  offered; what it chose, and anything it cannot choose or does not know, is named under the
  box.
- **A link never sends anything.** It starts no agent and makes no task or session. What it puts
  in New task's box waits for you to read and send, says it came from a link, and is plain text:
  it makes no mention and attaches nothing. Text you already typed is never replaced: the link's
  waits beside it, to **Replace** it, **Add below** or **Dismiss**, and one that only chooses an
  agent or a model waits for **Use its agent and model**. A closed session, a task put away or
  one with no open session is asked about first, and nothing changes until you press the step
  offered: **Reopen**, **Bring back**, **New session**, or **Open** for a session of a task put
  away; the keyboard starts on **Not now**. A link never picks supervision.
- **A link never takes the keyboard.** What it opens waits for you to click into it, so a key
  meant for something else never sends what it brought. One that comes while you are typing, or
  the terminal has the keyboard, changes nothing on screen: a notice at the top of the window
  says what it names, with **Show**, which opens it then, and **Dismiss**.
- **Copy link.** **Copy link** in a session's header, beside **Export…**, and on a task's row
  in the sidebar, puts its link on the clipboard. `swarmed link` writes and reads them too: see
  [Links](command.md#links) in the command's guide.

## From your phone

- **Every agent's sessions, in a browser away from the Mac.** Turned on in Settings, Swarmed
  serves its window to a browser you paired, on a phone or another computer on your
  [Tailscale](https://tailscale.com) tailnet: the sidebar and every conversation as it goes,
  sending and the queue, permission requests and questions, stopping a turn, and starting a
  task, a session or a chat, whichever agent runs it. Agents' views, MCP servers' apps and the
  images in a conversation show there as in the window, and you can paste images into a
  message, about 6 MB of them a message (8 MB as sent, in base64). See
  [Remote access](configuration.md#remote-access).
- **Read what changed, and say so.** See what the whole task or one turn changed, file by file, and
  comment on the lines: in several files, sent to the agent as one message. On a phone it is a tab
  beside the conversation, where a tap picks the line; in the full window it is in the task panel.
  Committing, pushing and the pull request stay on the Mac. See
  [What a paired device can do](configuration.md#what-a-paired-device-can-do).
- **Tidy up from there too.** Snooze, pin, rename, close and reopen a session, and put a finished
  task away or bring it back: in the full window, or on a phone by a long press on the session.
  Deleting a session and removing a task, which cannot be undone, stay on the Mac. See
  [What a paired device can do](configuration.md#what-a-paired-device-can-do).
- **Screens made for a phone.** On a narrow screen a paired browser opens on what waits for you, in
  place of the window: a card for each session that asks for something, where you allow, refuse or
  answer it without opening the conversation, then what stopped with an error and the replies you
  have not read. Nothing on that list moves by itself, so that no button comes under your thumb.
  Beside it are your tasks and their sessions, with what each one does or waits for in words.
  **New** starts a task, a chat or a session, with the model, the permissions and all else that is
  chosen in sight, and goes on while you look at something else. **Search** finds repositories,
  tasks and sessions by name, and sessions by what was said in them, closed ones too. A
  conversation fills the screen, and leads straight to the next one that waits. What the agent asks
  stands above the message box, within a thumb's reach, and with the phone upright it stays in view
  while you type; on its side, the keyboard leaves room for the field you type in alone. An agent's
  view or an MCP server's app has **Full screen** at its top, and is back in its place, as you left
  it, once you close it. Back closes what is on top, one at a time. The whole window is one choice
  away, under the three dots. See [On a phone](configuration.md#on-a-phone).
- **Photos for the agent, from the gallery or the camera.** The plus beside a phone's message box
  adds one or several. They are made smaller on the phone, so that a dozen fit into one message, and
  where they were taken is not sent along. See [On a phone](configuration.md#on-a-phone).
- **Served by the app, or with no window.** The app serves it while it runs. On a machine where
  no app is open, such as a Mac mini or a server, `swarmed serve` serves it from the command
  line, turning it on as it starts, and does the rest of what the app does with no window:
  schedules, watches, following pull requests and putting tasks away. See
  [Serving with no window](configuration.md#serving-with-no-window).
- **Paired, never open.** A one-time code, valid for five minutes, or its QR code, pairs a
  browser under a name you give it. Settings lists each device with when it was last seen, and
  revokes it; `swarmed device` does the same. Nothing gets in without a device's token.
- **This Mac and the tailnet, never the local network.** The window is served on this Mac and on
  its Tailscale address, which Tailscale encrypts, and on no other interface. Views and apps come
  from a port of their own beside the page's, each sandboxed into an origin of its own, so none
  can reach the page or another view.
- **Terminals and the task's browser, if you turn them on too.** A second switch serves the
  session's terminal, Claude Code's screens, interactive helpers' terminals, the task's browser
  and its Android emulator to paired browsers as well: a paired device then types into a shell
  as you. Off until you turn it on, and taken back within a few seconds once you turn it off.
  See [Terminals and the task's browser](configuration.md#terminals-and-the-tasks-browser).
- **What stays on the Mac says so.** The task panel's files and pull request, Settings,
  and terminals, Claude Code's screens, the task's browser and devices while their switch is off,
  say in their place, at their size, that they are in Swarmed on the Mac, and a button that needs
  the Mac, such as opening a view or an image there, is greyed out and says "Only on the Mac
  itself" under the pointer.
- **Off until you turn it on.** Agents cannot turn it on, change it, serve terminals and the
  task's browser or pair a device, not even as a proposal.

## The `swarmed` command

- **The same core and data as the app,** from a terminal, a script or an agent's shell. What it
  changes shows in a running app within about a second. See [The `swarmed` command](command.md).
