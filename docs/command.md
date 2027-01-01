# The `swarmed` command

[← Back to README](../README.md)

The command drives the same core as the app, on the same data, from a terminal or a script.
`swarmed help <command>` has every argument; this page is the map.

What it changes shows in a running app within about a second: a session renamed, marked,
closed or started, a task made or removed, an action added, and the conversation of a session
it runs, as it goes. A session's agent runs in one place at a time: one the app runs is refused
here, and the other way round, until it is stopped there or that Swarmed quits. So is closing or
deleting it, and removing its task or repository. A message queued in the app for a
session the command runs goes once the command is done. `swarmed events` prints what happens in
every session, whichever Swarmed does it.

Most commands do their work and end, stopping only what they started. `swarmed serve` is the
one that stays: it runs until Ctrl-C, keeps house when it is the first Swarmed on the data
directory, and then does the house's work as the app would, with no window
([Serving with no window](configuration.md#serving-with-no-window)).

## A first task

```sh
swarmed project add ~/code/shop                       # register a git repository
swarmed issue list shop --mine                        # its issues assigned to you, on GitHub until you choose
swarmed issue show shop 12                            # one whole, with its comments
swarmed task new shop fix-login --issue 12            # branch, worktree, setup hook; for issue #12
swarmed session run shop fix-login "Fix the login form's error message"
swarmed session send 12 "Add a test for it"           # the id `session run` printed
swarmed session send 12 "Do as it did" --session 9    # points the agent at session 9 to read
swarmed session send 12 "Review it" --pull 142        # and at pull request #142 (or --issue 12)
swarmed session send 12 "Make it blue" --element 3    # and at element 3 picked in the task's browser
swarmed session parent 12 7                           # session 12 works for 7 now (`none` for nobody)
swarmed session role 12 reviewer                      # what session 12 is for now (`none` for no role)
swarmed session close 7 --with-workers                # and every session that works for it, however far down
swarmed session snooze 12 --until 09:00               # out of sight until then (or --for 2h); `wake` brings it back
swarmed session set 12 --model sonnet --compact-window 1m   # model, effort and fast mode as given; compacts near 1M from its next start
swarmed session compact 12 --keep "the plan"          # compact its conversation now; waits while it is at work
swarmed schedule add "Run the flaky tests" --session 12 --weekdays mon,thu --time 09:00   # the app or swarmed serve sends it then
swarmed schedule add "Fix the login" --new-task shop --at 22:00 --issue 12 --role planner --file notes.md   # a task tonight, set up as `task new` sets one up
swarmed watch add shop "Fix {{run.name}}: {{run.url}}" --failed-runs --branch main --new-task   # the app starts it per failed run
swarmed pr list shop login                            # the pull requests and issues # offers
swarmed pr list shop --requested                      # open pull requests awaiting your review (or --mine, --open)
swarmed pr show shop 142                              # one whole: conversation, files, threads
swarmed pr review shop 142 --approve -m "Looks good"  # or --request-changes, --comment
swarmed pr guide shop 142                             # an agent's reading of it, stop by stop (--again to rewrite)
swarmed task new shop review-142 --pr 142             # a task on its branch, to work on it
swarmed session turns 12                              # each turn with the files it changed
swarmed session turn-diff 12 1                        # what the second message's turn changed
swarmed session turn-diff 12 1 logo.png --old > a.png # as that turn found it (--new: left it)
swarmed task changes shop fix-login logo.png --old > b.png # as it was where its branch started
swarmed task changes shop fix-login src/login.ts --who # each added line beside the turn that wrote it
swarmed task file shop fix-login src/login.ts         # one file of its worktree, as the Files tab shows it
swarmed session export 12 --format html > login.html  # the conversation as a file (--tools, --results…)
swarmed task commit shop fix-login -m "Fix the login form's error message"
swarmed task push shop fix-login
swarmed task switch shop fix-login                    # back to its own branch, or to one named
swarmed task pr shop fix-login                        # through your own gh
swarmed task pull shop fix-login --follow             # its checks, reviews and merge as they come
swarmed task pull shop fix-login --summaries          # what each failed check reported
swarmed task pull shop fix-login --message            # what to send the agent: failed checks, a conflict
swarmed task pull shop fix-login --resume             # its news to the agent by itself again, paused at the cap
swarmed task merge shop fix-login --squash            # or --auto, to merge once checks pass
swarmed task review shop fix-login octocat            # ask for a review; without a login, who can be asked
swarmed task browser shop fix-login                   # the task's own Chrome: where its DevTools endpoint answers
swarmed task device shop fix-login --ios              # its own iOS Simulator, made on first use: prints its UDID
swarmed task device shop fix-login --android --stop   # its Android emulator stopped; what was installed stays
swarmed sites                                         # the sites agents may open in a task's browser, and those refused
swarmed sites allow '*.stripe.com' --repository shop  # without asking, in shop's tasks (and --task: in one)
swarmed sites refuse example.com                      # everywhere; `sites remove 3` takes one off by its id
swarmed find shop 142                                 # the task with pull request #142, put away or not
swarmed inbox                                         # what waits for you and what runs, everywhere
swarmed notify finished quiet                         # finished turns into the notification centre, silently
swarmed project mute side-project                     # none of its notices interrupts you
swarmed task done shop fix-login                      # put away: agents and stack stopped, nothing deleted
swarmed task done shop api --close-workers            # and close the sessions of other tasks that work for it
swarmed task undone shop fix-login                    # back with the others
swarmed task rm shop fix-login                        # teardown hook, worktree removed
```

`issue list` lists a repository's open issues, the latest changed first, from where they come
from: GitHub through your own `gh`, unless `issue source` chose a Linear team or a Jira project
or filter. `--mine` lists those assigned to you, `--created` those you opened (on Jira, those you
reported), `--mentioned` those that mention you, `--closed` closed ones, `--search` words (in
GitHub's search syntax for GitHub, `label:bug login`; plain words for Linear and Jira) and
`--limit` how many. Jira takes each word of letters and digits as the start of a word
(`text ~ "ephe*"`), and an issue's key or its address on the site is read with `getJiraIssue`
and picks that issue by `issuekey = "TEAM-123"`. Linear picks by none but `--mine`, and Jira by
none but `--mine` and `--created`: a filter its source cannot pick by lists nothing and says
why. Each row starts with `#12` or a key such as `ENG-123`, and ends with whether the issue is
yours, "assigned to you" or "opened by you", then how many comments it has, left empty when that
could not be counted, as always for Linear and Jira. A list that holds fewer issues than the
filter picks says so under it, "50 of 230 listed". Without `gh`, for a repository that is not on
GitHub, or signed out of its tracker, it lists nothing and says why. `issue show` prints one
whole, with its comments, leaving out those GitHub hides: `12` or `#12` is GitHub's issue,
whatever the source, and a key one of the repository's tracker. `task new --issue 12` records
that the task is for issue #12: the pull request text `task pr` and `task pr-message` write ends
with `Closes #12`, so merging it closes the issue.

```sh
swarmed issue sign-in linear                          # once, in your browser; kept in the macOS Keychain
swarmed issue source shop linear ENG                  # shop's issues from the Linear team ENG
swarmed issue source shop jira acme.atlassian.net --project TEAM   # or a Jira project (--jql for a filter)
swarmed issue source shop                             # where they come from now (github sets GitHub again)
swarmed issue list shop --mine                        # those assigned to you, now from Linear
swarmed task new shop fix-login --issue ENG-123       # its pull request says `Fixes ENG-123`
swarmed issue sign-ins                                # whom Swarmed is signed in to Linear and Jira as
swarmed issue sign-out linear                         # the sign-in leaves the Keychain
```

`issue source` says where a repository's issues come from, or sets it: `github`, `linear TEAM`
(the team's key, name or id), or `jira SITE` (its hostname, `acme.atlassian.net`) with
`--project KEY` or `--jql Q`, a filter on one line without `ORDER BY`. Tasks already made keep
the issue they record. `issue sign-in linear` (or `jira`) prints the address of the tracker's
consent page, opens it in your browser and waits for it, at most five minutes; Swarmed reads
the tracker through its official MCP server, read only, and keeps the sign-in in the macOS
Keychain, never handed to an agent. Off macOS it says there is nowhere to keep it. With a
tracker's key, `task new --issue ENG-123` and `schedule add --issue ENG-123` record the issue of
the repository's tracker, refused while its issues are on GitHub: the pull request text ends
with `Fixes ENG-123` for Linear, whose GitHub integration closes the issue on merge, or with a
`Jira: TEAM-123` line, the key at the title's end too, for Jira, whose GitHub integration links
it. See [Issues](configuration.md#issues).

`pr list` with `--requested`, `--mine` or `--open` lists open pull requests to review instead
of what `#` offers: those whose review is asked of you, those you opened, or all of them, the
50 that changed last, the latest first, each with how many of its checks passed as the window
counts them.
`pr show` prints one whole, with nothing checked out: its description,
conversation and commits, its files with your Viewed marks, and the threads on its lines by file
and line, each comment with the id `pr reply` takes; a resolved thread is one line. `pr review`
sends a review, `--approve`, `--request-changes` or `--comment`, with `-m` as its summary, which
asking for changes and commenting need: on the pull request's head as it is now, or on the commit
`--head` names, and not at all if the branch moved since. Comments on lines are sent from the
app. `pr reply <repo> <number> <comment-id> -m "…"` replies to a thread, and
`pr viewed <repo> <number> <path>` marks a file as viewed on GitHub, `--not` takes the mark off.
`pr guide <repo> <number>` prints the guide kept for a pull request: who wrote it on which
commit, its stops in order with the lines each points at, the mechanical changes, and the files
nothing covers, then whether the pull request has moved on since. When none is kept, or with
`--again`, the agent chosen for guides writes one first, from the diff and the pull request's own
text, with no tools; that can take a few minutes.
`task new --pr 142` makes the task on pull request #142's branch, fetched from the remote whose
address is its repository (`origin` when none is), with the branch it goes into as its base. A
local branch of that name only behind its head is moved up to it, and one with commits of its own
is kept, which is said. One from a fork is fetched into a branch of the task's own, `pr-142`,
which cannot be pushed back to it, since no remote is added; untouched, its task is removed
without `--force`. `pr review` and `pr reply` go to the repository the pull request's address
names. See [Reviewing pull requests](configuration.md#reviewing-pull-requests).

`task merge` merges the pull request at the commit it just read: one pushed since is refused.
Without a method it takes the one last used for the repository. It refuses while a check failed;
`--force` merges anyway where no rule of the repository requires that check, `--admin` merges
past the repository's requirements, as only its admins can, and `--auto` has GitHub merge it
once they are met (`--cancel-auto` takes that back). No branch is deleted: the task's goes with
`task rm --delete-branch`.

`task review shop fix-login octocat` asks octocat to review the task's pull request, through your
own `gh` (`gh pr edit --add-reviewer`), then reads it again; a team is named as `org/team`. If
GitHub refuses, its own words are printed. Without a login it lists who can be asked, a line
each: login, name, and whether GitHub suggests them or they are asked already. GitHub's
suggestions come first, then the people the repository can assign (the first hundred), without
you and the pull request's author.

`task browser` starts the task's own Chrome, or finds the one that runs, and prints where its
DevTools endpoint answers (`http://127.0.0.1:<port>` and the browser's WebSocket), its tabs and
where its downloads go. It runs on after the command ends, until `--stop`, the task is put away
or removed, or the app or `swarmed serve` stops it unused; see
[The task's browser](configuration.md#the-tasks-browser).

`task device` starts the task's own iOS Simulator (`--ios`) or Android emulator (`--android`), made
on first use from what Settings picks: the simulator in a window of its own, the emulator without
one, shown in the app's [Device pane](configuration.md#the-device-pane), or in a window of its own
with `android_display = "window"`. It waits for it to boot and prints its id, the simulator's UDID
or the emulator's serial (`emulator-5554`). It runs on after the command ends, until `--stop`,
the task is put away or removed, or the app or `swarmed serve` stops it unused. It is refused,
with why, for a chat, for a platform with no device picked, and while as many devices run as
Settings allows; see [The task's devices](configuration.md#the-tasks-devices).

`sites` lists the sites agents may open in a task's browser and those they may not, one line
each: its id, `allowed` or `refused`, the host, and where it counts, `everywhere`,
`repository NAME` or `task REPOSITORY/TASK`. `sites allow HOST` and `sites refuse HOST` keep
one everywhere, in a repository with `--repository`, or in one of its tasks with `--task` too;
a host kept there already is allowed or refused from then on. `sites remove ID` takes one off.
A host is `example.com` alone, or `*.example.com` with every name under it, without scheme,
path or port; a name in another script is written in punycode (`xn--…`). The lists count only
while Settings asks before agents open a new site, which it says when it keeps one meanwhile.
Only you change them: in an agent's shell, where `SWARMED_SESSION` or `SWARMED_BROWSER` is
set, a chat's too, `allow`, `refuse` and `remove` are refused, and listing still works. See
[Sites agents may open](configuration.md#sites-agents-may-open).

`task done` puts a finished task away: its agents and its stack are stopped and `task list`
says `done`; its sessions are closed too if `put_away_closes_sessions` is set. Starting one of
its agents, reopening one of its sessions or starting its stack brings it back, as `task undone`
does. Only the app or `swarmed serve` puts tasks away by themselves and removes them once they
have been put away long enough (`put_away_remove_days`). Sessions of other tasks that work for
its sessions stay open, which it says on stderr, unless `--close-workers` closes them too; their
tasks stay as they are.

`session close` closes one session and leaves those that work for it open, which it says on
stderr; `--with-workers` closes them too, however far down and in whichever task, the deepest
first. If another Swarmed runs any of them, nothing is closed. See
[Who works for whom](coding-agents.md#who-works-for-whom).

`task commit` and `task push` run the repository's `commit` or `push` hook first, if it has one, and
print what it prints. One that does not pass ends the command with a failure, and nothing is
committed or pushed. Ctrl-C ends the hook with everything it started, and so do ending the command
with `kill` and closing its terminal. No option goes past the hook: that is yours to do, in the
task's panel in the window. See
[Commit and push hooks](configuration.md#commit-and-push-hooks).

`task rm` refuses while the worktree has uncommitted changes or unpushed commits, or is one git
no longer knows; `--force` removes it anyway. A failing `teardown` does not stop it: what it had
to pass over is printed.

A pin keeps what it is on, whatever the command line asks. `task rm`, with `--force` too, and
`task done` refuse a pinned task or one with a pinned session; `project rm` refuses a repository
with such a task; `session close` and `session delete` refuse a pinned session, and
`--with-workers` and `--close-workers` refuse to take one along. Nothing is stopped: unpin it
first (`task unpin`, `session unpin`). See [Finished tasks](configuration.md#finished-tasks).

`task new --branch <branch>` checks out an existing branch, here or on a remote, instead of
making one. `task new --from <branch>` makes the new branch from that branch instead of the
base, which it then is for the task: its changes and its pull request are against it, for work
stacked on another pull request. Agents do the same with Swarmed's `start_task` tool, in the app: a session run from the
command line is refused it, since the command ends with its turn and the task's setup with it.

`task new --prompt "…"` starts the task's first session with it, as the app does: the session
is made at once, the prompt waits while `setup` runs, and goes once it succeeds, after which the
turn is shown as `session run` shows it (`--agent`, `--model` and `--role` choose the session's). A setup
that fails leaves the prompt waiting: `task setup` runs setup again and then sends it,
`task start-anyway` sends it now, and `task setup-log` prints what the last setup printed.

A chat, a session with no repository, is a task of the project `.chats`, which no repository can
be called. It has an empty folder of its own and no branch; the chats appear in `project list`
once the first is made. `task rm` refuses while its folder holds anything, unless `--force`.
`session fork --into` carries a chat on in a task of a repository:

```sh
swarmed task new .chats monads                        # a folder of its own, no repository
swarmed session run .chats monads "What is a monad, in plain words?"
swarmed task new shop monads                          # when it turns into work
swarmed session fork 14 --into shop monads            # the whole conversation, in that task
```

A group names two or more repositories already added, each once, in an order, and has no
repository of its own. `group add <name> <repository>...` adds one; `group list` prints each, a
line each, its name and then its repositories, tab-separated; `project list` lists it among the
projects as `a group of api, web`. `task new <group> <task>` makes a task in each repository at
once, on one branch, their worktrees side by side in the group task's folder, and prints the
folder, then a line per repository with its branch, slot and worktree. `--from <branch>` starts
each repository's new branch from its own branch of that name, and is refused, naming the
repository, before anything is made when one has none. `--branch`, `--pr`, `--issue` (a GitHub
issue's number or a Linear or Jira key alike), `--environment` and `--account` with a name other
than `main` are refused for a group task, for now, and so is a commit to start at, which
`task new` takes no flag for. `task setup <group> <task>` sets up
again each member not set up; `task setup <repository> <task>` on a member sets up that member,
and once every member is set up, the group task is too, and its waiting prompt goes. `task rm`, `task done` and
`task undone` on the group task do the same to every member, `task rm` with each member's
checks: uncommitted or unpushed work in any refuses the whole unless `--force`. On a member task
alone they are refused, naming its group task. `group rm`, or `project rm` on a group, removes its tasks; the
repositories and their own tasks stay, and a repository a group names is refused by `project rm`
until the group is removed. `task pull <group> <task>` prints each member's pull request and its
checks under its repository's name; its other flags are a member's, asked in its repository.
`task pr <repository> <task>` on a member drafts a description that links its siblings' pull
requests, then, once it is open, adds its link to each sibling's open pull request and prints how
each went (`linked from web#7`, `web#7 links it already`, or why not); `--no-link-siblings`
leaves the siblings' descriptions as they are. `task pull --message` on a member asks for the fix
in its repository's worktree by name. News of a member's pull request in a group task's session
names its repository in `session show`, `swarmed events` and a followed turn, as its notification
does: `pull request api#12: merged`. A group task's session's `session turns` and `turn-diff`
name each file after its repository's folder (`api/src/login.rs`), and `turn-diff` takes such a
path; `session rewind --files` takes every repository's worktree back together, or none, naming
the one that refuses. See
[Groups of repositories](configuration.md#groups-of-repositories).

```sh
swarmed group add store api web                       # api and web, added already
swarmed task new store login                          # a task in each, on one branch
# created task `login` of group `store` in /Users/you/swarmed/store/login
#   api: branch `jd/login` (slot 2) at /Users/you/swarmed/store/login/api
#   web: branch `jd/login` (slot 1) at /Users/you/swarmed/store/login/web
swarmed task new store login-2 --from jd/login        # each stacked on its own jd/login
swarmed session run store login "Show the API's new error in the login form"
swarmed task pr api login                             # links web's pull request, and web's links it
swarmed task pull store login                         # each member's pull request, under its name
swarmed task rm store login                           # every member's task with it
swarmed group rm store                                # its tasks go; api and web stay
```

Work begun in a terminal carries on as a session. `session outside [<project>]` lists the
conversations started outside Swarmed that no session holds, 25 of Claude Code's to a page, the
one changed last first: a repository's, or without one every Claude Code conversation on this
machine. A line each: the agent, its id for the conversation, where it goes if taken in, when it
last changed, how many messages it shows, whether it is open in a terminal now (`open`, `closed`,
or `?` where the agent cannot tell), the folder it ran in and its title or first message, with `-`
for what the agent does not tell. Where it goes is the task whose worktree it ran in, which it is
moved into; `<task> (copy)` for a folder inside a task's worktree; `new task in <project>` for any
other folder of a repository; `new task in <path>, added` for a repository Swarmed does not have
yet, which is added first; or `new chat` for a folder in no repository. An agent that could not
list its conversations is said on stderr, as are conversations whose folders git could not read,
and the command that lists the next page, with `--before`, while there is one.

`session take-in [<project>] <agent> <id>` takes one in, and prints its id and title as `session
fork` does. The repository may be left out for Claude Code; `--task` names the task it goes into.
For an agent other than Claude Code it says on stderr to close the conversation in the terminal
first, since Swarmed cannot tell. A copy is said on stderr too: where it came from and went, that
the conversation in the terminal stays as it was, and a repository added for it. A new task made
for a copy takes the folder's uncommitted changes along, and `--without-changes` leaves them out.
See [Taking in a conversation](coding-agents.md#taking-in-a-conversation-started-outside-swarmed).

```sh
swarmed session outside shop                          # conversations from a terminal, for shop
swarmed session outside                               # every Claude Code conversation here
swarmed session outside --before 1797328800:5c1e0a9d-2b3f-4c8e-9d7a-6f5e4d3c2b1a   # the next page
swarmed session take-in shop claude 8b4d62f1-1e2c-4d9f-8a3b-2c3d4e5f6071   # one as a session
swarmed session take-in claude 5c1e0a9d-2b3f-4c8e-9d7a-6f5e4d3c2b1a --without-changes   # a copy, no changes
swarmed session take-in shop codex 019a2b7c --task fix-login   # naming the task it ran in
```

`swarmed cleanup` lists tasks put away, what removed tasks left behind, and the snapshots, one
to a line: its kind, size, key, task and why it is there. The size is `-` for what is not on
disk, such as a branch, and `?` for a folder that could not be measured in time. `swarmed
cleanup branches --delete` deletes every branch of a removed task that loses no work; one marked
`at risk` goes only when its key is given, as in `swarmed cleanup branches --delete
shop:jd/spike`. `swarmed cleanup put-away --delete` removes every task put away whose removal
loses no work, as `task rm --force --delete-branch` does, and prints what a removal kept, such
as a branch with commits found nowhere else. The kinds are `put-away`, `removed`, `branches`,
`stale`, `snapshots`, `checkpoints`, `browsers`, `devices` and `schedule-images`. `swarmed usage`
prints what each kind takes up, a line each (`devices` for the tasks' simulators and emulators),
and marks the worktrees of tasks put away.

`session run` and `session send` print the conversation as it happens and ask on the terminal
when the agent wants permission (`[y/N]`). Ctrl-C stops the turn, not the session. Typing `bg`
and Enter sends a command or sub-agent that Claude Code waits on to the background, as Ctrl+B
does in its own terminal: the turn goes on, and `task background` lists it while it runs. They
exit non-zero when the turn is stopped or fails, or the agent [stops with an
error](coding-agents.md#when-an-agent-stops-with-an-error), so a script can tell.

A session runs on Claude Code unless `--agent` names another (`swarmed agents` lists them).
`--ask`, `--auto` and `--plan` choose how it is supervised; without one, the settings' default
applies. `--role` gives it a role: `architect`, `planner`, `implementer` or `reviewer` (see
[Roles](coding-agents.md#roles)). An architect or a planner starts in plan mode, and a reviewer
in Auto, whatever `--ask`, `--auto` or `--plan` says, unless
[Role defaults](configuration.md#role-defaults) choose otherwise, and goes back to the one chosen
with them when the role is taken off. Auto counts only on Claude Code: on another agent a
reviewer starts in plan mode too. Without `--model` or `--effort`, a session with a role starts
on the role's defaults from the settings, if it has any
([A role's model, effort and mode](coding-agents.md#a-roles-model-effort-and-mode)). `SWARMED_FAKE_AGENT=1` swaps in a scripted agent that spends no tokens.

## Commands

| Command | What it does |
| --- | --- |
| `project` | add, list, remove, move and pin repositories, groups listed and removed among them; mute one (`mute`), so none of its notices interrupts you while the Dock and the inbox still count its sessions, and `unmute` it, each printing the repository's name with `muted` or `notifies`; `project config` prints the path of a project's config file |
| `group` | add a group of repositories already added (`add NAME REPOSITORY...`), list the groups with their repositories (`list`) and remove one with its tasks (`rm`, `--force` for tasks with uncommitted or unpushed work); `task new GROUP TASK` makes a task in each of its repositories: [Groups of repositories](configuration.md#groups-of-repositories) |
| `task` | create, remove, move, pin and highlight tasks, rerun `setup`, run the `start` command, see changes and write a changed file out as it was or as it is (`task changes` with a path and `--old` or `--new`), or print its diff with who wrote each added line beside it (`--who`: a session's turn, `outside` any turn, or nothing for a line from before the oldest checkpoint kept), print one file of its worktree as the Files tab shows it (`task file`), commit, push, open a pull request, follow it (`task pull --follow`), print what to send the agent about its failures and conflicts (`task pull --message`), resume sending its news to the agent by itself (`task pull --resume`), ask for a review (`task review`) and merge it (`task merge`) |
| `issue` | list a repository's issues with filters, or print one with its comments, from GitHub through your own `gh`, or from a Linear team or Jira project; say or set where they come from (`source`); sign Swarmed in to Linear or Jira and out again (`sign-in`, `sign-out`), and list those sign-ins (`sign-ins`): [Issues](configuration.md#issues) |
| `pr` | list a repository's pull requests and issues as `#` offers them, or the open pull requests to review; print one whole, send a review, reply to a thread and mark a file viewed, through your own `gh` |
| `session` | run, continue, list, show, fork, rename, mark, move, pin, highlight, close, reopen and delete sessions; snooze one until a time (`snooze`, with `--until` a time, `HH:MM` for the next such time, `YYYY-MM-DD HH:MM` or RFC 3339, or `--for` a duration such as `90m`, `2h`, `1d` or `1h30m`), which the app leaves out of its task's list and the inbox until then while its agent goes on, and wake it early (`wake`; writing to it yourself, here or on claude.ai, going on after an error, a permission request or question and an error wake it too, while a message another session leaves and the one sent when a usage limit resets do not; `show` and `list` say until when); choose whom one works for (`parent`, or `--parent` on `run`, which without it takes the session whose agent runs the command, from `SWARMED_SESSION`); choose what one is for (`role`, or `--role` on `run`); list a session's turns with the files each changed (`turns`) and print one turn's diff (`turn-diff`), or write one file out as the turn found it or left it (`turn-diff` with a path and `--old` or `--new`); take a session back to before one of its messages, its files too with `--files` (`rewind`), and put those files back (`put-back`); ask a side question about a session and print the answer, which adds nothing to its conversation, keeping the question and answer as a fork with `--keep` (`btw`); print a session's conversation as a Markdown or HTML file (`export`, `--format md` or `html`), without what a rewind took back, with what the model thought, tool calls, tool results, terminal output sent to the agent and pasted images only with `--thinking`, `--tools`, `--results`, `--terminal` and `--images`; change a session's model, effort, fast mode, supervision or compact window (`set`, which takes the model, effort and fast mode as given, so one left out goes back to the agent's default, while the supervision stays as it is unless `--auto`, `--ask` or `--plan` is given; `--compact-window auto`, `200k`, `400k` or `1m`, for when Claude Code compacts by itself, goes to it as `--autocompact` and changes none of its settings, and without it the window stays as it is; it says whether the app passes the change on to the agent it runs, within a second, or the agent takes it when it next starts); compact a session's conversation now (`compact`, with `--keep` for what the summary is to keep), which goes as a typed `/compact` and shows the turn, or waits in the session's queue while it is at work or its task is set up ([The context window and compacting](coding-agents.md#the-context-window-and-compacting)); let a Claude Code session be reached from claude.ai (`remote-control`); let one a usage limit stopped go on by itself when the limit resets (`continue-at-reset`, which the app or `swarmed serve` sends); go on with one whose agent stopped with an error (`go-on`, which starts its agent again, tells it to continue where it stopped, marked as sent because you chose to, and shows the turn) |
| `environment` | list a project's environments; choose the default one new tasks are set up in |
| `account` | Claude Code's other sign-ins, such as a work subscription: `list` them, one line each with name, agent and directory; `add NAME --dir PATH`, which prints the command that signs it in (`CLAUDE_CONFIG_DIR=PATH claude`, then `/login`); `remove NAME`; `default PROJECT [NAME\|main]`, the account a repository's new tasks run on, printed without a name. `--account NAME\|main` on `task new`, `task name` and `session run` chooses one: [Accounts](coding-agents.md#accounts) |
| `snapshot` | keep the files git ignores in a set-up task, for new tasks to start from; list them, saying which are behind the base branch |
| `agents`, `agent` | list the agents sessions can run on; install and configure the others; turn updating them by themselves on or off, or say how each stands (`agent updates`, which only turns it on or off outside an agent's shell: [Kept up to date](coding-agents.md#kept-up-to-date)) |
| `key` | store, remove or list API keys for agents other than Claude Code; with `--project REPO`, that repository's secrets, which every agent of its tasks gets: `list` prints their names, one a line, `set NAME` stores one and `rm NAME` removes it ([Repository secrets](configuration.md#repository-secrets)) |
| `mcp`, `skills` | list the MCP servers and skills agents are given; set up the built-in repolore (`mcp builtin`: [repolore, built in](coding-agents.md#repolore-built-in)) |
| `rules` | print or replace the rules every agent is given |
| `note` | print or replace the note on a project or a task |
| `memories` | list what Claude Code remembers of a repository, `MEMORY.md` first, after the folder it is in (said to be a guess until a `/memory` screen of the repository named it); with a memory's file name, print that memory: [Memories](coding-agents.md#memories) |
| `action` | manage the buttons of your own that send a prompt or run a command (`save --background` keeps one whose command runs out of sight); `run SESSION NAME` runs one that runs in the background in that session's task, prints what it prints and ends with its exit code; Ctrl-C stops it, and so does closing its session or removing its task, here or in the app |
| `prompt` | saved prompts: `list` them in their order, one line each with name, label and first line; `save` one (`--label` for the few words New task's chip shows it by, empty to take it away); `move` one (`--by`, negative for earlier); `remove` one. New task offers the first few as chips |
| `schedule` | prompts sent at a time, or again and again: `add` one into a session (`--session`), into a new session in a task each time (`--task PROJECT TASK`) or once into a new task (`--new-task PROJECT`), once (`--at`, read as a snooze's `--until`), every N hours (`--every`, from `--from` or the next whole minute), daily (`--daily HH:MM`) or on weekdays (`--weekdays mon,thu --time HH:MM`), a new session running as `--agent`, `--model`, `--effort`, `--supervision` and `--role` say, a new task set up with `--issue N` (or a tracker's key, `--issue ENG-123`), `--pr N` (or `--pull`), `--environment NAME` or `--no-environment`, and `--file PATH` (more than once), as `task new` takes them; `list` them, one line each with when, where, next time, last run, missed runs and why one is paused; `pause`, `resume`, `run` one now and `remove` one. Only the app or `swarmed serve` sends them, while it runs: [Schedules](configuration.md#schedules) |
| `watch` | prompts started when something happens on GitHub: `add` one on a repository for failed runs (`--failed-runs`, with `--branch` or `--workflow`), new issues (`--issues`, with `--label`) or new pull requests (`--pulls`, with `--not-mine`), into a session (`--session`), a new session in one of its tasks (`--task TASK`) or a new task each time (`--new-task`), at most `--per-hour` runs an hour (3 unless set, 1 to 20), a new session running as `--agent`, `--model`, `--effort` and `--supervision` say; `list` them, one line each with what it looks for, where, its limit, its last look, what it last started and why one is paused; `pause`, `resume` and `remove` one. Only the app or `swarmed serve` looks, with your own `gh`: [Watches](configuration.md#watches) |
| `cloud` | hand a prompt to a Codex cloud agent or a Claude Code cloud session and list what was handed over; move one among the others; print or apply a Codex task's changes |
| `search` | find the sessions where something was said |
| `find` | find a repository, task or session by its name or title, a branch its worktree was on, a pull request's number or title, or an issue's number: one line each, put-away tasks and closed sessions marked after the open ones |
| `link` | read a `swarmed://` link and say what it opens here now, or write one to a repository, a task or a session, or one that fills New task or a new chat with text: [Links](#links) |
| `events` | print what happens in every session as it happens, whichever Swarmed does it, until Ctrl-C |
| `notify` | list how each kind of notice tells you, one line each: `notifications` on or off, each kind (`needs_you`, `finished`, `failed`, …) with `sound`, `quiet` or `off`, the `sound`, and the `muted` repositories if any; set one kind (`notify finished quiet`, `needs-you` or `needs_you` alike), the sound (`--sound Glass`, `default` or `none`), or list the sounds there are (`--sounds`). See [Notifications](configuration.md#notifications) |
| `inbox` | print what waits for you (Needs you, Failed, Unread) and what runs, across every repository and the chats, as the menu bar's icon lists them: one line each, the session's id first, then its title, repository and task, and how long it has waited, or what runs in the background; snoozed sessions are left out until they wake, unless they work |
| `costs`, `analytics`, `usage` | what agents report their work cost, turns by day and model, what Swarmed takes up |
| `limits [--agent ID] [--account NAME\|main] [--refresh SESSION_ID]` | the last account usage figures for an agent (Claude Code by default, or `codex`), with their age: of `main`, your own sign-in, or of the account named, or the refreshed session's; asks nothing unless `--refresh` explicitly requests new figures through that agent's session, which runs on that account |
| `cleanup` | list or delete tasks put away, what removed tasks left behind, and snapshots: tasks put away (removed with their branch), removed worktrees, branches of removed tasks, stale worktrees, checkpoints and browsers of tasks that are gone, with their caches, devices of tasks that are gone, with their simulators' data, and the images pasted for schedules that are gone |
| `device` | the browsers on other devices paired for [remote access](configuration.md#remote-access): `pair` prints a one-time code, valid for five minutes, with the address to open on a phone on your tailnet and its QR code, then what stands in the way (remote access off, no Tailscale, neither the app nor `swarmed serve` running to serve it); `list` prints one line each, id, name, when it was paired and when it was last seen; `revoke ID` revokes one. Pairing and revoking are refused in an agent's shell. Not `task device`, a task's iOS Simulator or Android emulator |
| `serve` | serves [remote access](configuration.md#remote-access) with no app open, in the foreground until Ctrl-C, `SIGTERM` or `SIGHUP` (closing its terminal ends it), on `remote_port`: it turns `remote_access` on if it was off and says so (it stays on after `serve` ends; turned off anywhere, nothing serves), takes the `PATH` of your shell when started with no terminal, and prints a line each time what it does changes, looking every two seconds: the addresses it serves on while it listens, with whether terminals, Claude Code's screens, the tasks' browsers and their emulators are served too (`remote_shell`, which it has no flag for and never turns on), that it could not listen and tries again, that another Swarmed keeps house and serves in its place, or that remote access is off, then what stands in the way. A second Ctrl-C while it stops what it ran ends it at once. Keeping house, it does the house's work as the app does, with no notices (schedules, watches, pull requests, putting tasks away, keeping the agents up to date, stopping unused browsers and devices), and ending it stops every stack, browser and device; beside an app that keeps house, it waits, and takes over once the app quits. Refused in an agent's shell. A `swarmed` from `cargo install` carries none of the window's files: its `serve` says so and ends at once. See [Serving with no window](configuration.md#serving-with-no-window) |
| `sites` | list the sites agents may open in a task's browser and those they may not; allow, refuse or remove one, everywhere, in a repository or in a task, except from an agent's shell: [Sites agents may open](configuration.md#sites-agents-may-open) |
| `editor`, `auto-title`, `branch-prefix`, `layout`, `terminal` | settings: the editor, naming sessions by a model, what new tasks' branches start with, the custom layout and your own stylesheet (`layout stylesheet off`, for when it hides the switch in Settings), the terminal |

Commands that take a secret or a long text, `key set`, `note --set` and `rules --set`, read it
from standard input, so it stays out of the shell's history. `key set` reads one line, as in
`pbpaste | swarmed key set STRIPE_TEST_KEY --project shop`; neither a key nor a secret is ever
printed. Off macOS, where there is no keychain, `key set` keeps nothing past the command, an API
key and a repository's secret alike.

## Links

A `swarmed://` link opens the app on a repository, a task or a session, or fills New task with
text for whoever opens it to read and send. A link never sends, starts or changes anything by
itself, and picks no supervision. What the window does with one, and Copy link, are in
[Links into Swarmed](features.md#links-into-swarmed).

| Link | Opens |
| --- | --- |
| `swarmed://open/REPOSITORY` | the repository's New task |
| `swarmed://open/REPOSITORY/TASK` | the task |
| `swarmed://session/ID` | the session, by its id in this data directory |
| `swarmed://new/REPOSITORY?q=TEXT` | New task in the repository, TEXT filled in |
| `swarmed://new?q=TEXT` | a new chat, TEXT filled in |

A `new` link may add `agent=ID` and `model=MODEL` to preselect them. Any other parameter, `mode`
among them, is named and ignored, and so is an agent that is not one here, or an agent or model
that is not a plain name, such as one that starts with `-`. The text is plain: control and
invisible characters other than line ends and tabs are dropped, such as zero-width characters
and tags, and text over 20,000 characters is refused. A task put away or a session closed opens
as such, for you to bring it back or reopen it.

`swarmed link URL` says what the link opens here now, then the parameters it ignores, and fails
with the reason if it opens nothing. The link's text is printed after `  | `, without what would
make the terminal do something. `link session ID`, `link open REPOSITORY [TASK]`, `link new
REPOSITORY TEXT` and `link chat TEXT`, with `--agent` and `--model` on the last two, print the
link, encoded, as the app reads it back; an `--agent` or `--model` it would ignore is refused. A
link that would open nothing here now is still printed, with the reason on stderr, since it may
be meant for another machine.

```sh
swarmed link session 12                               # swarmed://session/12
swarmed link new shop "Fix the login form" --agent codex
# swarmed://new/shop?q=Fix+the+login+form&agent=codex
swarmed link "swarmed://new/shop?q=hi&mode=bypass"    # fills New task in shop; ignored: mode
```
