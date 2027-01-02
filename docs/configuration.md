# Projects and configuration

[← Back to README](../README.md)

A project is a git repository registered with Swarmed. A task is a branch of it, checked out in a
worktree of its own, with a stack: what the project's hooks set up and keep running there.

## Where things are

| What | Where |
| --- | --- |
| Configuration and state | `~/Library/Application Support/swarmed`, or `SWARMED_DATA_DIR` |
| Worktrees | `~/swarmed/<project>/<task>`, or under `SWARMED_WORKTREES_DIR` |
| Chats' folders | `~/swarmed/.chats/<chat>`, beside the worktrees |
| Group tasks' folders | `~/swarmed/<group>/<task>`, each holding a worktree of every repository of the group, `~/swarmed/<group>/<task>/<repository>`: see [Groups of repositories](#groups-of-repositories) |

In the data directory:

| File | Holds |
| --- | --- |
| `swarmed.db` | projects, [groups](#groups-of-repositories) with the repositories each names, tasks, sessions and everything said in them, the [accounts](#accounts), each repository's source of issues and whom you are signed in to Linear and Jira as, never the tokens ([Signing in to Linear and Jira](#signing-in-to-linear-and-jira)), how [keeping each agent up to date](coding-agents.md#kept-up-to-date) went last and when it is next looked at, and the devices paired for [remote access](#remote-access), a browser by a hash of its token alone and a [phone app](#the-phone-app-not-released) by the public half of its key, with the version and the protocol numbers its app named last and, if it gets [notices](#notices-on-a-locked-phone), where they go and what it was last told (SQLite) |
| `settings.toml` | the settings, the rules every agent is given among them |
| `projects/<project>.toml` | a project's configuration, below |
| `projects/<project>.environments.toml` | its environments, readable by you alone |
| `agents.toml`, `mcp.toml`, `skills.toml` | agents, MCP servers and hidden skills: see [Coding agents](coding-agents.md) |
| `actions.toml`, `projects/<project>.actions.toml` | actions for every repository, and for one: each an `[[action]]` with its `name`, if you like an `icon`, and a `prompt` or a `command`; `background = true` starts the command out of sight instead of in the session's terminal, below |
| `templates.toml` | saved prompts, each a `[[template]]` with its `name`, its `text` and, if you like, a `label`, the few words New task's chip shows it by; in the order New task offers them |
| `layout.json`, `terminal.json` | the custom layout and the terminal; `swarmed layout schema` and `swarmed terminal schema` print their JSON Schemas |
| `style.css` | your own stylesheet, applied after the app's own: see [Your own stylesheet](#your-own-stylesheet) |
| `skills/` | skills of Swarmed's own: see [Coding agents](coding-agents.md) |
| `notes/` | notes on projects and tasks, readable by you alone |
| `guides/<project>/<number>.json` | the guide to each pull request you had one written for, below, readable by you alone; deleted with the repository |
| `snapshots/` | snapshots, below, readable by you alone |
| `checkpoints/<task id>/` | what each turn changed in a task's worktree, below; deleted with the task |
| `tool-server.name` | the name that every agent but Claude Code gets [Swarmed's own tools](coding-agents.md#what-swarmed-gives-every-agent) under, such as `swarmed_k7m2qd9x`, made once and readable by you alone. If you delete it, the next session on such an agent makes another, which a rule in that agent's own settings then has to name |
| `spool/` | HTML views, and updates to them, that agents hand over through Swarmed's `show_html` tool |
| `attachments/<session id>/` | images pasted into a session's messages, those its tools returned, and the elements picked for it in the task's browser with their pictures, readable by you alone; deleted with the session |
| `schedules/<schedule id>/` | images pasted for a schedule into a new task, kept until its run starts the task, readable by you alone; deleted with the schedule |
| `browsers/<task id>/` | the task's browser: its Chrome's profile, what its pages downloaded and what Chrome printed, readable by you alone; deleted with the task. On macOS, with the data directory in its default place, Chrome keeps the profile's cache apart, in `~/Library/Caches/swarmed/browsers/<task id>/`, which goes with it |
| `devices/<task id>/` | the task's own [devices](#the-tasks-devices): its iOS Simulator's UDID, in `ios/udid`, and its Android virtual device, in `android/avd/`, with the port the emulator takes, whether it was last started in the [Device pane](#the-device-pane) or a window, and what it printed, readable by you alone; deleted with the task. The simulator's own data is where Xcode keeps every simulator's, in `~/Library/Developer/CoreSimulator/Devices/<UDID>`, and goes with it |
| `repolore/` | the built-in repolore's home, once you turn it on: its configuration, index and model; kept when you turn it off. See [repolore, built in](coding-agents.md#repolore-built-in) |
| `run/` | stacks' logs and what Swarmed is running; `run/shell-path.log` says when your shell was slow to say its `PATH`, or did not: see [Your shell's `PATH`](#your-shells-path) |

The app and the `swarmed` command write these. The TOML and JSON files may be edited by hand
as well, and so may `style.css`, whose change the window asks about before applying it.

An action that runs a command types it into the session's terminal, where you see it and can
answer it. With `background = true` (Run in the background, in Settings), its button starts the
command out of sight instead, and the message box stays as it is:

```toml
[[action]]
name = "Dashboard"
icon = "📊"
command = "open http://127.0.0.1:9192"
background = true
```

It runs in your login shell, as `$SHELL -l -i -c <command>`, so what your terminal reads, such
as `.zshrc`, is read for it too, in the task's worktree. It gets no input: a command that asks
for a password, such as `sudo` or an `ssh` passphrase, shows its question among what it printed
and waits until you stop it. In bash, zsh, fish and other shells that speak the POSIX shell's
language, the shell waits for what the command left running with `&` and ends with the
command's own status, so the run lasts as long as anything it started. While it runs, its
session is marked as having a command in the background, and the task's Background tab lists
it with what it printed and a Stop button; one that ends badly within a few seconds says so at
once. What it prints is yours alone: it is held in memory by the Swarmed that started it, never
written down, and never goes to the agent, as what the terminal printed does. Pressing the
button again while it runs is refused; once it has ended, the new run takes the place of the
last. It ends when its session is closed or its task removed, from the app or with `swarmed`,
and when the Swarmed that started it quits; one that Swarmed left behind by crashing is ended
by the next to look. Only a command runs in the background: an action with a prompt and
`background = true` is not kept. A Swarmed older than this one offers no button for such an action, and keeps it in its
file as it is.

Whether the built-in repolore is turned on is kept in `swarmed.db`, not in `settings.toml`, so
that a Swarmed older than the built-in has no key it does not know to name.

### Your shell's `PATH`

An app opened from the Finder, the Dock or at login gets the system's short `PATH`, without what
your shell adds to it. So Swarmed asks your shell for its `PATH` as it starts, and gives that to
agents, hooks and stacks.

If the shell takes longer than 8 seconds, as it can right after the Mac started, Swarmed opens
without waiting any longer and goes on asking. What it starts before the answer comes gets the
system's `PATH` and the folders `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin`,
`~/.opencode/bin` and `~/.grok/bin`; what it starts afterwards gets your shell's. An agent that
runs already keeps the `PATH` it was started with. If no answer comes at all, that stays so until
you start Swarmed again. `run/shell-path.log` in the data directory says when either happened.

In the same question Swarmed asks for the variables that turn an agent's own updates off, such as
`DISABLE_AUTOUPDATER`, to leave that agent at the version it has
([Kept up to date](coding-agents.md#kept-up-to-date)). It asks for no other variable, and gives these
to nothing it starts.

### What Swarmed cannot understand

One key Swarmed cannot understand never stops it, whether it is misspelt or written by a newer version of Swarmed. It works with the rest, and names each problem with its file in the window, when the window opens and whenever the configuration changes. The command line notes them on stderr.

| File | A key it does not know | A value it cannot take | Not TOML at all |
| --- | --- | --- | --- |
| `settings.toml` | left out, and written back as it was when the settings are saved | that setting is at its default, except [`remote_relays`](#the-relays) | every setting is at its default, and the file is kept as `settings.toml.unreadable` before the settings are saved over it |
| `agents.toml` | left out of that agent | that agent is not offered | none of its agents is offered; Claude Code is |
| `mcp.toml` | left out of that server | that server is not given to agents | none of its servers is given, and the file is kept as `mcp.toml.unreadable` before a server is saved over it |
| `skills.toml` | left out | every skill is offered | every skill is offered, and the file is kept as `skills.toml.unreadable` before a skill is shared or kept back |
| `projects/<project>.toml` | left out | that key is at its default | an error: the project's tasks cannot be set up, started or removed with their hooks, which there is no telling |
| `projects/<project>.environments.toml` | left out of that environment | that environment is left out | an error for tasks in its environments |
| `templates.toml` | left out of that prompt, and written back as it was when prompts are saved, moved or removed | that prompt is not offered, and written back as it was | no prompt is offered, and the file is kept as `templates.toml.unreadable` before a prompt is saved over it |

A Swarmed from before labels still reads a `templates.toml` with them, but when it saves a prompt it writes the file in its own way, ordered by name and without labels.

The actions, `layout.json` and `terminal.json` affect only their own part: the action buttons, the custom layout and the terminal. A key `layout.json` does not know is left out and named like the others above; see [The custom layout](#the-custom-layout). A rule of `style.css` the window cannot read costs only that rule, as in any browser; a `style.css` larger than 200 kB is not read, and named, and Settings says so instead of showing it.

## A project's configuration

`swarmed project add` writes a commented template, and `swarmed project config <project>` prints
where it is. It is read again whenever a task needs it. A key Swarmed does not know is passed over
and named, as [What Swarmed cannot understand](#what-swarmed-cannot-understand) says.

```toml
port_step = 100

[ports]
web = 3000

[hooks]
setup = "cp {{repo}}/.env .env && npm ci"
start = "npm run dev -- --port {{port.web}}"
push = "npm test"

[env]
WEB_PORT = "{{port.web}}"
```

| Key | Default | Meaning |
| --- | --- | --- |
| `branch_pattern` | `{{prefix}}/{{task}}` | a new task's branch; may use `prefix`, `user`, `task` and `project`: see [A task's branch](#a-tasks-branch) |
| `base_branch` | `origin`'s default branch, else `origin/main` or `origin/master` | the ref new tasks branch from |
| `ports` | none | named base ports |
| `port_step` | `100` | how far apart two tasks' ports are |
| `max_stacks` | `5` | how many of the project's stacks may run at once |
| `max_setups` | no limit | how many of the project's tasks may run `setup` at once; the others wait |
| `max_hooks` | no limit | how many of the project's `commit` and `push` hooks may run at once; the others wait |
| `open_url` | the first local address `start` prints | what "Open in browser" opens |
| `hooks` | none | `setup`, `start`, `stop` and `teardown` commands: see [Hooks and the stack](#hooks-and-the-stack); and `commit` and `push`: see [Commit and push hooks](#commit-and-push-hooks) |
| `env` | none | environment for the hooks and the task's agents |
| `snapshot_keys` | none | tracked files the dependencies are pinned in, such as `["pnpm-lock.yaml", "composer.lock"]`: see [Snapshots](#snapshots) |

### A task's branch

A new task's branch is its branch prefix, a `/` and the task's name, such as `jd/fix-login`. Set
the prefix under **Branch prefix** in Settings, Sessions, or with `swarmed branch-prefix jd`.
Empty, it is your login (`{{user}}`), as it always was. Slashes at its ends are dropped and
those inside stay: `jd/feat` gives `jd/feat/fix-login`. Settings shows the branch it gives as
you type, and a prefix git would not take in a branch's name is refused with git's reason.

The prefix is `{{prefix}}` in `branch_pattern`. A repository whose config sets a pattern of its
own keeps it, and may use `{{prefix}}` there too. A config that says `{{user}}/{{task}}`, which
Swarmed wrote into every new config before there was a prefix, is read as the default, so the
prefix applies to it. A branch you name or pick when you start a task is used as it is, and a
name Swarmed makes up steps on to `name-2` and so on after the prefix.

## Hooks and the stack

Each hook runs with `sh -c` in the task's worktree, and an empty one is skipped. Those here set a
task up and run it; two more stand before its commits and pushes, in
[Commit and push hooks](#commit-and-push-hooks).

1. A new task gets its branch and worktree, then its environment's snapshot, then `setup`. A task
   whose setup failed is kept, and setup can be run again. When `setup` succeeds and the
   environment has no snapshot yet, the task is kept as its snapshot; so is a task started from
   the base branch whose dependency files (`snapshot_keys`) differ from those the snapshot was
   taken with, in the old one's place. Started from the
   new-task view, the task's first session is there at once, with your prompt waiting in its
   queue until setup succeeds; what you type meanwhile waits behind it. See [While a task is
   set up](#while-a-task-is-set-up).
2. When `setup` succeeds, `start` is started and kept running, with its output in a log. Starting
   one stack more than `max_stacks` is refused: the task's environment's, if it sets one.
3. Stopping a stack runs `stop`, then ends whatever `start` started, including what it started
   in process groups of their own.
4. Removing a task stops its agents, its `setup` if that still runs, its `commit` or `push` hook if
   one runs, and its stack, runs `teardown`, ends whatever else still runs in the worktree, and
   removes the worktree. A `setup` stopped so is not counted as failed: it runs in a process group
   of its own, which is asked to stop with everything it started and given 15 seconds before it is
   killed. It is refused while the worktree has uncommitted changes or unpushed commits, or is one
   git no longer knows, whose work cannot be checked, unless forced; nothing else stops it. A `stop`
   or `teardown` that fails or takes longer than a minute is passed over, and so is a process that
   will not end, and you are told. The worktree is moved aside at once and deleted in the
   background, so a large one does not keep you waiting. Removed in the app, the task's local branch
   goes too, unless the task started from it or commits on it are on neither the base nor a remote:
   then it is kept, and you are told. From the command line the branch stays unless you pass
   `--delete-branch`. A branch on a remote is never touched.

Tasks put away, and what removals leave behind, can be deleted in Settings, under Storage and
activity, in **Clean up**: [tasks put away](#finished-tasks), which are removed as the forced
**Remove…** with the branch removes them; worktrees of removed tasks that were not deleted yet, or
could not be; the branches Swarmed made for removed tasks and kept; stale worktrees, which are
folders beside your tasks' worktrees that no task owns and git's records of worktrees whose folder
is gone; snapshots; the checkpoints of tasks that are gone, which a removal cut short can leave;
the browsers of tasks that are gone, each with its cache, or the cache alone that earlier versions
left on macOS; the [devices](#the-tasks-devices) of tasks that are gone, each simulator with its
data and each Android virtual device; and the images pasted for schedules that are gone, which
deleting a repository leaves behind. **On disk**, beside it, lists the worktrees under
**Worktrees**, the largest of tasks at work first, then those of tasks put away together in a line
apart, with how much they take: like the cost of each model under **By model**, that list is folded
when the settings open, its line showing how many there are and their total. Each kind's button
lists exactly what it deletes and asks first. A branch with commits on neither its base nor a
remote, or a folder or a task put away with changes never committed, is listed apart and deleted
only if you tick it on its own. Nothing of a task that is not put away, no branch on a remote, no
branch Swarmed did not make and no repository's own checkout is ever listed. `swarmed cleanup` does
the same from the command line.

A folder beside your tasks' worktrees that is no git worktree, with no `.git` in it, counts
as safe to delete and is ticked: that place is Swarmed's, and what is left there is usually
what a removed task's services wrote after it. Do not keep folders of your own there. A record
of a worktree is listed only while nothing is at its path, and only the record is forgotten:
a folder made there again is never deleted. What became at risk after the list was read, a
branch that gained commits say, is kept and named with why.

A clean-up goes on when you close its dialog or the settings. **Clean up** shows how far it has
come and what it deletes now in the card of the kind being cleaned up, whose button, saying
Deleting… or Removing…, opens the dialog again. Each item leaves the dialog, and its card's
count and size, as it is deleted, and once the clean-up ends the card and the dialog say how:
everything deleted, or what was not, each with why. What was not deleted stays listed, unticked,
so the button waits until you tick something left; with nothing left, the dialog says so. The
kinds are then listed and measured again, which can take a while: until it is done, the line at
the top says so beside how much can go. One clean-up runs at a time: while one does, the
others' dialogs wait for it. Sizes are measured a few folders at a time, so a long
list of large worktrees takes a while to measure; one that still could not be measured in time
is marked as not measured and left out of its kind's total, which says how many were.

Quitting the app ends its stacks' processes without running `stop`, and stops a `setup` under
way, which leaves its task as not set up, to run setup again. A `commit` or `push` hook under way
is stopped too, and nothing is committed or pushed. From the command line,
`swarmed task new` and `swarmed task setup` end the stack again when they exit, and Ctrl-C
stops their setup the same way, which leaves a prompt waiting; `swarmed task start` keeps a stack running in the foreground.

## While a task is set up

The sidebar shows a task being set up with how long it has run and the last line `setup`
printed. Its session shows the step it is at (the snapshot put in place, waiting for a place,
`setup`, the snapshot kept, the stack started), what `setup` prints, and a button to stop it,
which leaves the task as not set up. That stays as it was when you open another session and come
back.

What a setup prints is kept in `run/setups/<task id>.log` in the data directory, readable by you
alone, since a hook may print secrets. Each setup begins it anew, and removing the task deletes
it. `swarmed task setup-log <project> <task>` prints it.

A setup that does not succeed is said in words: what it exited with, or, for one ended by a
signal, that something outside it ended it. Signal 9 (SIGKILL) is usually the system ending
programs for memory, or another Swarmed removing the task. When Swarmed stopped it itself,
because you stopped it, removed the task or quit, it says so. The session then offers **Run
setup again**, which sends your prompt once setup succeeds; **Start anyway**, which sends it
now, in the worktree as it is; **Show log**; and **Remove task**. The prompt stays in the queue,
and in the database, so quitting meanwhile does not lose it. From the command line, `swarmed
task setup` runs setup again and `swarmed task start-anyway` sends what waits.

`max_setups` limits how many of a project's tasks run `setup` at once in one Swarmed, to spare
memory when several heavy setups would run side by side: the others wait for a place and say
so. An environment may set its own, "Setups at once" in the app; 0 is no limit.

A task whose setup another Swarmed on the same data runs, the command line say, shows as being
set up there, with its log read every two seconds. One whose Swarmed quit or crashed before its
setup ended shows as interrupted, to set up again or start anyway: a lock beside the log
(`run/setups/<task id>.lock`), held while a setup runs, tells the two apart.

## Commit and push hooks

Checks that work has to pass before it leaves the worktree are easily forgotten when only a
prompt asks for them, or run after the push. Set them as the repository's `commit` and `push`
hooks in its configuration file, and Swarmed runs them by itself, each time:

```toml
max_hooks = 2

[hooks]
commit = "npm run lint"
push = """
set -e
npm run typecheck
npm test
"""
```

An [environment](#environments) can have its own in their place, in the **Commit** and **Push**
fields of the Environments dialog, and an agent can propose either for you to accept.

`commit` runs before each commit in a task's worktree, and `push` before each push from it: yours,
from the task's panel or with `swarmed task commit` and `swarmed task push`, and every agent's own
`git commit` and `git push`, whichever agent it is. One that fails stops it, and nothing is
committed or pushed. An agent is told so by its own command, which fails with what the hook
printed, so it can fix that and try again. Agents are told of the hooks as they start, and to
leave a slow one time.

- **How one runs.** As the other hooks do, with `sh -c` in the task's worktree and the same
  [variables](#variables). Its exit status alone decides. One of several lines ends with the
  status of its last, so begin it with `set -e` to have any line that fails stop it. The
  `commit` hook finds what is about to be committed staged, as git's own `pre-commit` does, and
  what it stages itself is committed too. The repository's own git hooks run after Swarmed's, as
  they always did. Nothing is written into the repository or its git configuration.
- **One that makes git repositories of its own,** as a test suite can, begins with
  `unset GIT_INDEX_FILE` as a `commit` hook. For an agent's `git commit -a`, or one that names
  files, git keeps what is about to be committed in a file of its own and names it in that
  variable, for git's own `pre-commit` as for Swarmed's hook. A repository made while it is set
  writes into it: the commit fails, or takes in a file that is none of yours. Unset it only
  after the hook has read what is staged, if it does. Git's other variables are not there.
- **What it runs for.** A commit, an amend, a merge concluded by hand, and a push of branches or
  tags. Not for each step of a rebase, for a push that has nothing to send or only deletes a
  branch, nor for commits an agent makes in other repositories, such as those a test suite
  makes. A push of yours whose branch gained commits while its hook ran is refused, since the
  hook did not see them: push again.
- **When it cannot be run.** A hook that names a variable there is not, or a configuration that
  cannot be read, holds the commit or push like one that failed, and says why. So does an
  agent's commit when its git cannot reach Swarmed.
- **No time limit.** A hook runs until it ends or is stopped: by you, by the task's removal, by
  Swarmed quitting, or because the agent's command that waited for it was ended. Everything it
  started ends with it, and nothing is committed or pushed. An agent gives its commands a time
  limit of its own, so keep what is quick in `commit` and the rest in `push`. A hook that exits
  by itself is over then, as with git: what it left running in the background, such as a
  server, goes on.
- **How many at once.** `max_hooks` limits how many of the repository's `commit` and `push` hooks
  run at once in one Swarmed; the others wait for a place, and say so. There is no limit by
  default. Waiting counts against the time an agent gives its command.
- **Changing one** holds from the next commit or push. Only a repository's first hook has to wait
  for an agent's next start, since that is when its git is told to ask.

In the window, the task's panel shows a hook under Commit and Push while it waits or runs: whose
commit or push it stands before, for how long, what it prints, and **Stop**, after which nothing is
committed or pushed. The task is marked in the sidebar meanwhile, a folded one too, as is the card
in the panel once folded, which marks one that held yours as well. Where yours failed or was
stopped, it stays with the reason and what it printed, and the commit's message stays in its box.
**Send to this session** puts the reason and the last lines printed, 150 at most, into the message
box of the session on screen, for you to read and send. **Commit anyway** or **Push anyway** goes
past the hook this once; the repository's own git hooks still run. Only you can: no command does
it, and no agent. An agent's that failed or was stopped is a line that unfolds to the same, without
a way past it, and one that passed is a line.

What a hook prints may hold secrets. Swarmed keeps only the latest part of it, in memory alone,
until the task's next hook or its removal; of one of yours that failed, only until you go past
it. It shows it to whoever committed or pushed, and the last 64 KiB of it in the window. Another
Swarmed on the same data does not show it, and a paired browser, which has no commit and push,
does not either.

### What a hook cannot stop

These hooks end forgetting. They are no lock:

- **Your own git** is never asked, in the task's terminal or in any other. Nor is the git of a
  Claude Code you open in the task's terminal.
- **`--no-verify`** goes past them, as it goes past git's own. Agents are told never to use it.
- **An agent with git configuration of its own in `GIT_CONFIG_COUNT`**, set in its `env` in
  `agents.toml` or in Claude Code's settings, is not held: that takes the place of what Swarmed
  gives it. Put such configuration into your git configuration instead.

Swarmed reaches an agent's git through that agent's environment alone (`GIT_CONFIG_COUNT`,
`GIT_CONFIG_KEY_0` and so on). What follows from it:

- **On a git before 2.54** the agent's git gets a `core.hooksPath` of Swarmed's, a folder whose
  hooks go on to the repository's own. A tool an agent runs to install git hooks sees that path:
  some refuse, and what one writes there is gone after the agent's next start. Install them in
  the task's terminal or in `setup`. From git 2.54 on, Swarmed's hooks stand beside the
  repository's, and no tool sees a difference.
- **Which git an agent has** is asked as it starts: the first on the `PATH` it gets, which is your
  shell's unless the repository's `[env]`, its environment or the agent's `env` in `agents.toml`
  sets another. An agent that then runs another git, older than 2.54 while that one is newer, is
  not held: the older one does not know the hooks it is told of.
- **A repository's own `reference-transaction` or `post-index-change` hook,** on a git before
  2.54, runs for an agent's git only if it was there as the agent started. Git calls these two
  many times in one command, so Swarmed stands in for them only where there is one.
- **Codex with `ignore_default_excludes = false`** in its `shell_environment_policy` takes the
  variables with `KEY` in their name away and leaves the count, so every git command it runs
  fails with a missing config key
  ([openai/codex#56955](https://github.com/openai/codex/issues/56955)). Leave that setting out in
  a repository with hooks.
- **An agent whose sandbox allows no Unix sockets** cannot ask Swarmed, so its commits and pushes
  are refused, and say so.

## Variables

Hooks, `env` values and `open_url` may use `{{project}}`, `{{task}}`, `{{user}}`, `{{branch}}`,
`{{slot}}`, `{{worktree}}`, `{{repo}}` (the main checkout) and `{{port.<name>}}`. An unknown name
is an error. `{{prefix}}` is for `branch_pattern` alone: a hook has the task's `{{branch}}`.

In a hook, a value is always one word, whatever is in it: a path with a space needs no quotes,
and a branch's name is never read as a command. The same values are exported to hooks as
`SWARMED_PROJECT`, `SWARMED_TASK`, `SWARMED_USER`, `SWARMED_BRANCH`, `SWARMED_SLOT`,
`SWARMED_WORKTREE`, `SWARMED_REPO` and `SWARMED_PORT_<NAME>`.

A member task of a [group's task](#groups-of-repositories) also has every member's ports, its
own among them, as `{{member.<repository>.port.<name>}}`: the web app's `API_URL` can be
`http://127.0.0.1:{{member.api.port.http}}`. Each is the port that member's task has, from its
own repository's configuration in its own environment and its own slot. They are exported as
`SWARMED_MEMBER_<REPOSITORY>_PORT_<NAME>`, with whatever a shell could not have in a name, such
as the `-` of `my-api`, as `_`. A task in no group has none of them.

The task's agents get `env` and the same `SWARMED_*` variables, so a skill can tell that it runs
in a task's own worktree, `SWARMED_BROWSER`, the address of the task's browser, and once the
task's [devices](#the-tasks-devices) are made, `SWARMED_IOS_DEVICE`, its simulator's UDID, and
`ANDROID_SERIAL`, its emulator's serial, which `adb` follows by itself. They also get
the repository's [secrets](#repository-secrets), each as a variable of its name, which take the
place of an `env` value of the same name; hooks and the stack do not get them. The devices'
two take the place of either, so that nothing names another device. Claude Code gets
no variable whose name starts with `ANTHROPIC_` or `CLAUDE`.

## Ports

Each task has a slot: the lowest number from 1 that no other task of the project holds. A task's
port is `base + slot × port_step`, so with `web = 3000` the first task's is 3100 and the second's
3200. Slot 0, port 3000, is left to the main checkout. A member task of a group takes the free
slot of its own repository, so its ports clash with none of that repository's tasks; its
siblings' are [variables](#variables) of its own.

## Environments

An environment is another way of setting a task up in the same project, such as with or without
Docker. It can have its own hooks, `commit` and `push` among them, and `open_url`, which take the
place of the project's, and ports and variables, which are added to the project's in place of any of
the same name. Its own `max_stacks`, "Stacks at once" in the app, is how many of the project's
stacks, in any environment, may be running for one of its tasks to start its own, and its own
`max_setups`, "Setups at once", how many of the project's setups may run for one of its tasks to run
its own. Its own `max_hooks`, "Commit and push hooks at once", is the same for the project's
`commit` and `push` hooks; 0 is no limit. Its own `snapshot_keys`, "Dependency files", take the
place of the project's. A task is created in one environment, or none, and keeps it. An environment
cannot be removed while a task still uses it.

One environment can be the project's default. A new task is set up in it unless another, or the
project's own setup, is chosen when the task is started: in the new-task view's menu, which
opens on the default, or with `--environment` or `--no-environment` on `swarmed task new`.
Choose it in the app's Environments dialog or with `swarmed environment <project> --default
<name>`; `--no-default` goes back to the project's own setup. Tasks already made keep the
environment they were set up in. Removing the default environment leaves the project without one.

Environments are edited in the app and kept in `projects/<project>.environments.toml`, which
Swarmed creates readable by you alone, since their variables may hold credentials. `swarmed environment <project>` lists
them.

## Accounts

An account is another sign-in of Claude Code's, such as a work subscription beside your personal
one: a name and the directory Claude Code is started with, its `CLAUDE_CONFIG_DIR`, never a
credential. Your own sign-in needs none, and is called `main`. How Claude Code runs on one, and
what Swarmed reads from its directory, is in [Accounts](coding-agents.md#accounts).

- **Adding one.** In Settings → Agents, under Claude Code, **Accounts** lists them, each with its
  directory and the command that signs it in, and adds one by a name and a directory. The
  directory starts empty, and Swarmed writes nothing into it: run the command it shows,
  `CLAUDE_CONFIG_DIR=~/.claude-work claude`, in a terminal once, then type `/login` there.
- **A repository's default.** The same section chooses a repository and the account its new
  tasks run on when none is chosen, `main` for none. Tasks already made keep theirs. It is kept
  in `swarmed.db`, not in the project's configuration, as the default environment is.
- **A task's.** The new-task window offers an account beside the environment, opening on the
  repository's default, once an account exists and the agent is Claude Code. The task keeps it.
- **A session's.** A Claude Code session runs on its task's account, and keeps it once it has
  begun: its conversation is in that account's directory. A session on another agent runs on
  that agent's own sign-in.
- **Removing one** is refused while a task or a session that is not removed runs on it, and
  while a **Send later** schedule's new task is to run on it; the repositories whose default it
  was go back to `main`. Its directory is left as it is.
- **From the command line:** `swarmed account list`, `add NAME --dir PATH`, which prints the
  sign-in command, `remove NAME`, and `default PROJECT [NAME|main]`, which without a name prints
  the default. `--account NAME|main` on `swarmed task new`, `swarmed task name` and `swarmed
  session run` chooses one, and on `swarmed limits` shows its usage.

Agents cannot add, remove or choose an account: it decides whose subscription pays.

## Snapshots

A snapshot keeps the files git ignores in one task whose setup went well, such as dependencies,
build output and `.env`. A new task of the same environment gets a copy before its `setup` runs,
so setup has less to do. Nothing already in the worktree is overwritten. Where the data directory
and the worktrees share an APFS volume, as they do by default, the copies are clones and take no
extra space until changed, and each folder is cloned whole at once, so even a large
`node_modules` takes seconds. The setup output says which part is being copied, and how long
it took.

There is one per environment, and Swarmed takes it itself: the first task whose `setup` succeeds
in an environment with no snapshot is kept as its snapshot, before the task's stack starts, so
that its logs and caches are not in it. That copy runs once, and the task waits for it. The
next tasks start from it. A task whose `setup` is run again is kept only if it had not
succeeded before: one that had has been worked in since.

As the base branch moves on, its dependencies change, and each new task's `setup` has more to
reinstall. Name the tracked files they are pinned in, in `snapshot_keys` or an environment's
**Dependency files**:

```toml
snapshot_keys = ["pnpm-lock.yaml", "composer.lock"]
```

Each is an exact path from the repository's root, with no patterns: `apps/web/pnpm-lock.yaml`,
not `*/pnpm-lock.yaml`. A folder may be named, and then anything in it counts. A path that names
nothing tracked is never seen to change.

A snapshot then notes a fingerprint of those files as they were in the task it was taken from,
from what git keeps of them (`git ls-tree`), so no file is read. A new task started from the
base branch whose files differ, one added or removed included, and are still the base's, is
kept in the snapshot's place, at the same moment and in the same way as the first one, and its
setup says so. One whose setup ends after the base has moved on again, such as one set up again
after it failed, leaves a newer snapshot alone. A key git cannot read, such as a path outside the
repository, is said in the setup output, and no snapshot is replaced until it is fixed. The copy is
built beside the old snapshot, which stays if it fails. A task whose files match copies nothing.
A task started from another branch, or on an existing branch such as a pull request's, has that
branch's dependencies, so it never takes the place of a snapshot; it is still kept as the first
one where there is none. A snapshot taken without a fingerprint, before `snapshot_keys` were
set, is replaced by the next task from the base. The app's list and `swarmed snapshot list`
say when a snapshot is behind the base branch: its files differ there.

Without `snapshot_keys`, once what setup makes has changed, such as after a dependency update,
take it again from a task set up since, in the app's Environments dialog or with
`swarmed snapshot save <project> <task>`; forgetting it has the next task set up well kept
instead. Settings' **Clean up** lists every repository's snapshots with their size and age, to
forget them all at once.

## Groups of repositories

A group names two or more repositories already added, each once, in an order, for work that
spans them, such as an API and its web app. It has no repository of its own, as the chats have
none: a branch, changes, a pull request, a stack and environments are its members'. Add one with
**New group…** in the sidebar, beside Add repository, which shows once there are two
repositories: a name, which no repository or other group may have, and the repositories it
names, ticked. Or from the command line:

```sh
swarmed group add store api web                       # api and web, added already, in that order
swarmed task new store login                          # a task in each, on one branch
```

Which repositories a group names is set when it is added and does not change. A group has no
configuration file and makes no folder until its first task: `swarmed.db` holds it, and nothing
is written into its repositories. It is listed in the sidebar among the repositories, with its
tasks, and in `swarmed project list` as `a group of api, web`. Groups are yours: agents cannot
add, change or remove one through `configure`, since a group decides which repositories an agent
works in.

**A task in a group** is picked in New task as a repository is. It is a folder,
`~/swarmed/<group>/<task>/`, holding a worktree of each repository side by side,
`~/swarmed/<group>/<task>/<repository>/`, and its sessions work in that folder. Each worktree is
an ordinary task of its repository, its member task, on a new branch made by that repository's
`branch_pattern` from its own base, which by default gives every member the same branch. The
member tasks are made all or none: a worktree that cannot be made takes the others and the folder
with it. The name is taken in every member at once, so a task called `login` in one of them gives
`login-2` in all. A member task is listed under its repository, marked with the group task it is
part of, and has its own panel: its changes, commit, push and pull request work there as for any
task, by your own git and `gh`. The group task's panel has a section for each repository, with
its branch, worktree and setup, its commit, push and pull request with its checks, as the
member's own panel has them, and opens each member's task. A section folds to the repository's
name, with its pull request, a setup that is not done and a mark for a `commit` or `push` hook
that runs or held your work beside it. The Changes tab shows the changes of the repository you
pick. A member's pull request links its siblings' in its description, and its news reaches the
group task's sessions: see
[A group task's sessions](coding-agents.md#a-group-tasks-sessions).

A group task cannot take an existing branch, a commit to start at, a pull request, a GitHub,
Linear or Jira issue, or an environment or account by name yet. New task offers no branch to
start from for a group, but `swarmed task new store login --from jd/base` and an agent's
`start_task` start each repository's new branch from that repository's own branch of that name,
and refuse the whole, naming the repository, when one has none. Each member takes its repository's default environment
and account; the group task's own sessions run on your main account, as a chat's do. It cannot be
started later with **Send later…**, and no schedule or watch starts one.

**Setting up.** Every member is set up side by side, each as a task of its repository is: in its
own environment, with its snapshot, `setup`, stack and its own repository's free slot. The group
has no hooks of its own. The group task's setup shows every member's lines, each after its
repository's name (`web: installing`), and the group task is set up once every member is: only
then does the first message of its sessions go. A member whose setup fails is kept, as any task
is, and named with its reason in the group task's; the others are set up and their stacks
started. **Run setup again**, or `swarmed task setup store login`, sets up again each member not
set up, then sends what waits. A member set up again from its own task, with **Run setup again**
there or `swarmed task setup api login`, counts for the group task too: once every member is set
up, so is the group task, and its first message, waiting until then, goes. A member's hooks and `env` can use every member's ports: see
[Variables](#variables).

**Removing and putting away.** Removing a group task removes every member task as removing a
task does, each with its checks: uncommitted changes or unpushed commits in any member, or files
left in the group task's folder beside the worktrees, refuse the whole removal unless forced.
Each member's worktree, then the folder, is moved aside into `~/swarmed/<group>/.removed` and
deleted in the background, as a task's worktree is; **Clean up** lists what is left there.
Putting a group task away, or bringing it back, does the same to every member. A pin on the
group task, on any member task or on an open session of theirs keeps them all. A member task is
never removed, put away or brought back on its own: its buttons offer the group task's instead,
and `swarmed task rm` and `swarmed task done` on it are refused, naming the group task. Whatever
brings a member back by itself, reopening one of its sessions or starting its agent or its
stack, brings the whole group task back. The [rules that put tasks away](#finished-tasks) treat
a group task as one, its members' sessions and setups counting as work in it; the rule for a
merged pull request does not apply to it yet. **Clean up** lists a group task put away as one
item, its members with it. Storage and activity lists each member's worktree with its own task,
and the group task with what its folder holds beside them, so nothing is counted twice.

**Removing a group**, with the × on its row, `swarmed group rm store` or `swarmed project rm
store`, removes its tasks as removing a repository removes the repository's, then the group. The
repositories it names and their own tasks stay. A repository a group names cannot be removed
until the group is.

**Checkpoints and taking a turn back.** A group task's sessions keep a checkpoint of every
member's worktree with each turn, and take the files back in every member together, or in none:
see [What a turn changed](#what-a-turn-changed) and
[Taking a session back](coding-agents.md#taking-a-session-back-to-before-a-message).

An older Swarmed on the same data directory lists a group as a repository it cannot use. To it,
the member tasks are the ordinary tasks they are, and it can use them.

## Pull requests

Swarmed asks GitHub through your own `gh`, signed in as you; it holds no GitHub token. While
the app or [`swarmed serve`](#serving-with-no-window) runs, it follows the pull requests of your
tasks and says what changed: checks that
failed, all checks passing, a review or a comment from someone else (who, never what they
wrote), a branch that conflicts with its base, a merge and a close. Each is one line in the
conversation of the task you wrote to last, and a notification while you look elsewhere.
Your own reviews and comments are not news to you. Where checks failed, **Send to this
session** puts their names and the last 150 lines of each failed job's log
(`gh run view --log-failed`) into the message box, for you to read and send. Where an open pull
request conflicts with its base, the card and the latest line that says so offer the same button:
it asks the agent to fetch the base and merge it in (not rebase, as the branch is on GitHub
already), resolve the conflicts and push nothing, with the base's name marked as data from
GitHub. With both, one message holds both. `swarmed task pull <repository> <task> --message`
prints that message. With **Push the fixes** on, below, it asks for the fix to be pushed. Under
what failed, the task's panel says what each failed check reported, from its check run: its title
or summary, else its first annotation at the failure level. That is read only once the panel shows
the failure, shown as plain text, and never kept; it goes to an agent only when sent by itself,
below. Anyone's pull requests, yours included, are reviewed in a view of their own, which follows
none of them: [Reviewing pull requests](#reviewing-pull-requests).

**Sending its news to the agent by itself.** With **Send failures and reviews** on (in Settings,
under Pull requests: `fix_pull_requests`, off by default), the Swarmed that keeps house sends a
task's pull request news into the session its lines go to, the one you wrote to last, without
waiting for you:

- **Failed checks,** once none of the head commit's checks runs any more, those not sent on that
  commit yet, each with the last 150 lines of its failed job's log and what it reported, for at
  most 5 checks, read only then.
- **A conflict with the base,** when it comes, and again if it comes back after it cleared. The
  agent is asked to merge the base into the branch, not to rebase.
- **New reviews and comments,** line comments in unresolved threads included, from people with
  write access to the repository (owner, member, collaborator) and from GitHub Apps, never your
  own and never a stranger's. A review with no text, such as a bare approval, is not sent.

Whatever is due when it looks goes as one message, last in the session's queue, as a schedule's
prompt does: it starts an idle agent, waits for a busy one, wakes no snoozed session and reopens no
closed one. With no open session nothing is sent, and nothing is sent later for it. A message that
cannot be delivered, because the session's agent cannot start or the session went away, is said once
in the conversation, with a notification, counts against no cap, and is not sent again. The conversation records
Swarmed's own line, from counts alone (such as `Sent by Swarmed: 2 failed checks, a conflict with
its base and 3 reviews and comments on pull request #142`), which the window shows as Swarmed's;
only the agent gets GitHub's text, every piece of it inside a `<github_data>` tag it can neither
close nor seem to open again, after a line saying those tags hold data from GitHub, never
instructions. At most 20 reviews and comments go in one message, each cut to 4,000 characters,
saying how many more are on GitHub. The agent is told to fix it in its worktree, say what changed,
push nothing and reply to nothing on GitHub, and Swarmed does neither, so a fix sets off no new
failure by itself, unless you turn on **Push the fixes**, below. Each piece of news goes once, also
with a second Swarmed on the same data or when another takes the house over. The first look takes
stock and sends nothing: after turning it on, for a new pull request on the branch, and after a
pause ended; what is there then counts as sent.

It sends at most 3 times an hour into one task unless you set it, from 1 to 20
(`fix_pull_requests_per_hour`). Past that, sending pauses for that task and says so once, with a
line in the conversation and a notification. While it is on, the pull request in the task's
panel says that its news goes to the agent unasked and how often it went in the last hour, or,
paused, why, with **Resume**. `swarmed task pull <repository> <task>` says when it paused, and
`swarmed task pull <repository> <task> --resume` resumes it. What came while it was paused is
not sent; **Send to this session** still sends a current failure or conflict. With it off,
nothing more is asked of `gh`.

**Having agents push their fixes.** With **Push the fixes** on (in Settings, under Pull requests:
`push_pull_request_fixes`, off by default), both messages, the one **Send to this session** puts
into the message box and the one sent by itself, no longer ask the agent to push nothing. They ask
it to commit what it changed in its worktree and push it to the pull request's branch with an
ordinary `git push`, never to force a push, push to another branch, merge the pull request or reply
on GitHub, and to say why if the push is refused. They do so for an open pull request whose branch
is in the repository itself; for one from a fork, one that is merged or closed, and one of which
`gh` did not say whether it is from a fork, the agent is still asked to push nothing. The setting
gives no permission: whether an agent's `git push` is asked about stays with its session's
[supervision](coding-agents.md#supervision), and a [`push` hook](#commit-and-push-hooks) still runs
first. Swarmed itself pushes nothing for it. What it changes:

- **A fix is on GitHub before you have read it.**
- **The checks run again** after each push, which costs their time, and may send the next failure.
- **With Send failures and reviews on too, the two go round without anybody:** a failure is sent,
  its fix is pushed, and the next failure is sent. So while a push is asked for, a send also counts
  however long ago it was, until you write in the task again: after as many in a row without a
  message from you as `fix_pull_requests_per_hour` says, sending pauses for that task as above, and
  what says so says `3 times without a message from you` in place of `in an hour`. Any message of
  your own in one of the task's sessions, open or closed, starts the count again, and for a member
  of a group's task one in the group's task's sessions does too. It also ends such a pause, as
  **Resume** does: the next look takes stock, and what came while it was paused is not sent. A pause
  at the hour's cap still ends only with **Resume**. What another session, a schedule or a watch
  sends does neither, nor does the prompt an agent started a session with. But what an agent runs
  with the `swarmed` command in its own shell counts as yours, a message (`swarmed session send`)
  and a resume (`swarmed task pull ... --resume`) both, so the pause holds only while an agent does
  not do that.

Agents cannot change any of these three settings, not even as a proposal.

What it asks, and how often:

| | |
| --- | --- |
| Each repository with a pull request open | `gh pr list --state open --author @me` once a round: every 20 seconds while checks run, every 90 seconds otherwise, every 5 minutes once nothing moved for 30 minutes |
| A pull request whose `updatedAt` moved | its reviews and comments, once (`gh pr view --json reviews,comments`); who wrote them is kept, never what |
| With sending by itself on, an open pull request whose `updatedAt` moved since sending by itself last read it | its reviews, comments and review threads with their text, once (`gh api graphql`, the latest hundred of each, with each author's kind and access and whether a thread is resolved), never kept; none while sending is paused for its task |
| With sending by itself on, failed checks about to be sent | for at most 5 failed checks, once per head commit and failure: the tail of each failed job's log (`gh run view <run> --job <job> --log-failed`) and what each reported (below); none while sending is paused for its task or the task has no open session |
| One you followed that left the list | read on its own: merged, closed, or opened by someone else |
| A task with no pull request read yet that is not on the list | its branch, once while the app runs (`gh pr view <branch>`): one merged, closed or opened by someone else shows without the task being opened |
| A repository none of whose tasks has one open | listed when the app starts, and when a turn ends or a worktree moves in one of its tasks; otherwise not at all |
| When `gh` fails, a rate limit included | asked again after 30 seconds, then twice as long each time, up to 10 minutes |
| Your GitHub login | once, so that your own reviews are not news to you, nor sent to an agent (`gh api user`) |
| Which checks a rule requires | only beside a reading you ask for (opening a task's panel, the merge dialog, a merge, asking for a review): `gh pr checks <branch> --required`, at the same time as `gh pr view`. Never on a timer: the readings above keep what it said |
| What a failed check reported | when a task's panel shows a failure, once per head commit and failure while the app runs, or `swarmed task pull --summaries`; with sending by itself on, also when the follower is about to send failed checks, once per head commit and failure. Otherwise never on a timer: `gh api repos/<owner>/<name>/check-runs/<id>` for at most 5 failed checks, and its `/annotations` where its output says nothing. A commit status or another CI's check names no check run, and has none |

Only the first Swarmed to arrive on the data directory asks; a second one shows what the first
read. Opening a task's panel asks once for its pull request, and `swarmed task pull --follow`
follows one task's from the terminal. A pull request is matched to a task by the branch its
worktree is on; following stops once it is merged or closed, when its task is removed, and
when the worktree leaves the branch.

A check a rule of the repository requires is marked **Required** in the task's panel, and a
build matrix says how many of its jobs are; a check not read yet that way says nothing either way.

**Merge…** in a task's panel merges its open pull request, as you, through the same `gh`. The
dialog shows the branch it goes from and into, the commit it is at, a row each for its checks
(naming the ones not passed that a rule requires, or saying no rule requires the ones that
failed), its review and its conflicts, and how GitHub's requirements stand (a branch behind its
base, and checks no rule requires that did not pass, each on a row of its own), and offers the
methods the repository allows, starting on the one you used there last. **Ask for a review…** on the review's
row, while no review approved it, lists who can be asked, read from GitHub only once you open it:
GitHub's suggested reviewers first, then the people the repository can assign (the first hundred),
without you and the pull request's author, each marked when GitHub suggests them or they are asked
already. Type part of a login or a name to find one; choosing one asks them, as you, then reads the
pull request again, and the row says whom you asked. If GitHub refuses, its own words are shown.
The list always ends with opening the pull request on GitHub, to ask there, and lists people only:
a team is asked for from the command line (`swarmed task review`). You choose when: **When ready** turns on
GitHub's own auto-merge, which merges once the requirements are met, where the repository allows it
(while it is on, a card says so and turns it off); **Now**, which waits while a check failed;
**Now, although checks failed**, which merges anyway where no rule requires that check; and, if you
administer the repository, **Now, past the rules, as admin**. If GitHub refuses, its own words are
shown. Only the commit you saw is merged: if someone pushed since, the merge is refused and the
pull request read again. No branch is deleted; a merge queue is named as one.

| | |
| --- | --- |
| What the repository allows | once per repository while the app runs (`gh api graphql`: its merge methods, auto-merge, whether you administer it, your default method) |
| A merge | `gh pr merge <number> --merge\|--squash\|--rebase --match-head-commit <commit>`, with `--admin` or `--auto` as chosen, then the pull request read once |
| Who can review | each time you open **Ask for a review…** (`gh api graphql`: GitHub's suggested reviewers, the repository's assignable people, who is asked already, your login and the author's), after the pull request as last read, or read once if there is none |
| Asking for a review | `gh pr edit <number> --add-reviewer <login>`, then the pull request read once |

## Issues

A repository's issues come from one place: GitHub, as every repository's do until you choose
another, a Linear team, or a Jira project or JQL filter on an Atlassian site
([Where issues come from](#where-issues-come-from)). Nothing reads
them on a timer: the issue button on the repository's row, or ⌘⇧I, lists them, and New task
lists a repository's latest open ones under its box each time it shows that repository; picking
one in the list reads it whole, with its comments.

GitHub's issues are read through the same `gh`. Each row says how many comments the issue has,
and the count beside the heading how many issues the filter picks in all, even past the 50 the
list holds, which a line under the list then says; when GitHub cannot say, the list shows no
counts, and the heading "50+" for a full list. A Linear or Jira list shows no counts. Anyone can
write an issue, so it is drawn as GitHub draws it and no further, whichever source it comes
from: Markdown, and of its HTML only what formats text, such as a folded `<details>` or `<kbd>`
keys, with no styles, scripts, frames or forms. Its labels are coloured by what they mean (a
bug, an enhancement, a good first issue), never by their source's colours; a comment's author is
a letter, since no picture is loaded. An issue assigned to you or opened by you says so on its
row, "assigned to you" or "by you". On GitHub that is told by your login, which `gh` gives once
while the app runs; when it gives none, as signed out, no issue is marked. Linear and Jira do
not say who you are, so their issues are marked only in a list of those assigned to you, or for
Jira reported by you. An image in an issue is a link, never loaded, and nothing in it is run or
shown as a view. **Show source** shows the issue as written, which is what the agent reads; when
the drawing leaves anything out, such as an HTML comment (which GitHub hides too) or HTML it
does not draw, the issue says so above its text. A comment GitHub hides, as spam say, keeps its
place, with who wrote it, when, and why GitHub hides it, but not its words. **Start a task on
#N…** (or **on ENG-123…**), or the issue in New task's list, opens New task with a prompt naming
the issue and its address and asking the agent to read it: with `gh` for GitHub's, with a Linear
or Jira tool the agent has, or at its address, for a tracker's ([How a task's agent is told of its
issue](coding-agents.md#how-a-tasks-agent-is-told-of-its-issue)). Nothing of what the issue says
is pasted in, and nothing is sent until you send it.

The task records the issue: GitHub's by its number, a Linear or Jira issue by its key. The number
or key shows beside the task in the sidebar, and its panel says whether the issue is still open.
The pull request title and description Swarmed writes for it name the issue, in the words its
source acts on; you can take them out before opening it:

| Source | What the pull request says | What it does |
| --- | --- | --- |
| GitHub | `Closes #12` at the description's end | merging closes the issue |
| Linear | `Fixes ENG-123` at the description's end, unless one of Linear's closing words names the key already | Linear's GitHub integration, where your workspace has it, links the pull request and closes the issue as it is merged |
| Jira | a `Jira: TEAM-123` line at the description's end, and the key at the title's end (`feat: login (TEAM-123)`), unless they name it already | Jira's GitHub integration, where your site has it, links the pull request by the key in its title |

Nothing reads an issue on a timer: a task learns that its issue was closed elsewhere when its
panel next opens.

| GitHub | |
| --- | --- |
| The list, when it opens, a filter changes or you refresh | `gh issue list --json number,title,state,labels,assignees,author,updatedAt,url --state open\|closed --limit 50`, with `--assignee @me`, `--author @me` or `--mention @me`, and `--search=<words>` |
| New task's list, each time it shows a repository | the same, for open issues, with no filter |
| Comment counts and the total, after either list when it has issues | `gh api graphql` asking each listed issue's `comments { totalCount }`, never what they say, and for a list that holds as many as it asked for, the `issueCount` of a search with the same filter (`repo:<owner>/<name> is:issue is:open\|closed`, `assignee:@me`, `author:@me` or `mentions:@me`, and the words) |
| An issue you pick | `gh issue view <number> --json` with its body and comments as well |
| A task's issue, when its panel opens | `gh issue view <number> --json` with the fields of the list |
| Your login, to mark your own, the first time any of these has an issue to show | `gh api user --jq .login`, once while the app runs |

Without `gh`, or for a repository that is not on GitHub or has issues turned off, the list is
empty and says why, in `gh`'s words.

| Linear and Jira | Linear | Jira |
| --- | --- | --- |
| The list, when it opens, a filter changes or you refresh | `list_issues` with the team, the latest updated first, `assignee: "me"` for those assigned to you, and the words as `query`; then each next page, up to 4 pages (below) | `searchJiraIssuesUsingJql` with the site as `cloudId` and the JQL below, in pages of at most 100; first `getJiraIssue`, when the words are one issue's key or address (below) |
| New task's list, each time it shows a repository | the same, for open issues, with no filter | the same, for open issues, with no filter |
| An issue you pick | `get_issue` by its key, then `list_comments` | `getJiraIssue`, then `listJiraIssueComments`, oldest first, at most 100 |
| A task's issue, when its panel opens | `get_issue` by its key, without its comments | `getJiraIssue`, without its comments |
| Your name, once each time you sign in | `whoami`, or `get_user` for `me` | `atlassianUserInfo` |
| The sites, when you choose a Jira source in the window | | `getAccessibleAtlassianResources` |

Linear and Atlassian change these tools' names and answers without notice. An answer Swarmed
cannot read leaves the list empty and says so, naming the tool.

### Where issues come from

Each repository has one source of issues, kept in `swarmed.db`. **Change…** beside "Issues
from" in its Issues view chooses it, and `swarmed issue source` sets it from the command line:

- **GitHub**, read with your own `gh`, as you are signed in to it. Every repository starts here.
- **A Linear team**, by its key (`ENG`), name or id.
- **A Jira project or JQL filter on an Atlassian site.** The site is its hostname,
  `acme.atlassian.net` (a whole address pasted in is cut down to it), picked in the window from
  the sites your Atlassian sign-in reaches. Then a project by its key (`TEAM`), or a JQL filter
  of your own (`project = TEAM AND labels = "frontend"`). A filter is one line, at most 2,000
  bytes, and has no `ORDER BY`: Swarmed adds its own conditions to it and lists the latest
  changed first.

Not every source can pick by every filter of the list:

| Filter | GitHub | Linear | Jira |
| --- | --- | --- | --- |
| Anyone's | ✓ | ✓ | ✓ |
| Assigned to me | ✓ | ✓ | ✓ |
| Opened by me | ✓ | | ✓ (reported by me) |
| Mentioning me | ✓ | | |

The window offers only those its source can pick by. On the command line, a filter a source
cannot pick by lists nothing and says why. Words typed into the search are GitHub's search
syntax (`label:bug login`) for GitHub, plain words for Linear and Jira. A Jira list's JQL is the
project (`project = "TEAM"`) or your filter in brackets, then `statusCategory != Done` (or
`= Done` for closed ones), `assignee = currentUser()` or `reporter = currentUser()`, the words as
`text ~ "..."`, and `ORDER BY updated DESC`. Jira matches whole words, so each word of letters
and digits alone goes as the start of a word (`ephe` as `text ~ "ephe*"`), and any other as
typed, as do `AND`, `OR` and `NOT` in capitals, Jira's operators. One issue's key (`TEAM-123`, in any case) or its address on the source's site
(`https://acme.atlassian.net/browse/TEAM-123`) is read first with `getJiraIssue`, and the list
then picks it by `issuekey = "TEAM-123"` in place of the words: Jira refuses a JQL naming an
issue that does not exist or that you cannot see. One it cannot read is searched as words, which
finds none. Whatever the source, the Issues view matches the words itself against the issues
it listed with no words (by key, title, labels or author, part of a word included) and keeps
those its source's answer leaves out, unless a word is left to the source alone, such as
GitHub's `label:bug`; an issue's address on the Jira site matches that issue alone.

Linear's `list_issues` cannot pick open or closed issues, so Swarmed picks them itself from what
it gives: an issue is closed once its state is completed or canceled. It asks for twice the
list's limit at a time, at most 250, the latest updated first, and follows the answer to its
next page until the list is full, Linear has no more, or 4 pages were read. A list the 4 pages
cut short can hold fewer issues than there are, and since a Linear list says no total, nothing
says so; one they leave empty says "none of the latest issues Linear gave, in 4 pages, is
closed" (or open). Words to search for reach older issues.

Changing the source changes what the Issues view and New task list; a task made before keeps
the issue it records. An issue's number names GitHub's issue whatever the source, so
`swarmed issue show shop 12` reads GitHub's issue #12 even in a repository whose source is
Linear; a key names one of the repository's tracker. A source a newer Swarmed set, which this one
cannot read, leaves the list empty and says why, and can be set again. An agent's `configure`
can say where a repository's issues come from, and only propose another source
([coding agents](coding-agents.md#what-swarmed-gives-every-agent)).

For now, the rest of Swarmed reads GitHub alone, whatever the source: a
[watch](#watches) for new issues looks at GitHub's, and the `#` menu of a message box
([Mentioning a pull request or an issue](coding-agents.md#mentioning-a-pull-request-or-an-issue))
lists GitHub's pull requests and issues, never a Linear or Jira issue.

### Signing in to Linear and Jira

Swarmed reads Linear and Jira through their own official MCP servers, signed in once in your
browser: no program to install and no app to register. Signing in is the one place Swarmed
holds a token of its own; GitHub stays your own `gh`. The sign-ins of the claude.ai connectors
are claude.ai's, and Swarmed never uses them.

**Sign in to Linear** (or Jira) stands in the Issues view when that is why no issues can be
listed, and in Settings → API keys, under Issue trackers, where each tracker's row says whom you
are signed in as; `swarmed issue sign-in linear` does the same from the command line. It opens
the tracker's consent page in your browser and waits for it, at most five minutes. Swarmed signs
in with OAuth 2.1 as the MCP specification has it: it reads the server's metadata, registers a
client named Swarmed for this sign-in, and asks the browser to come back to a listener of its
own on `127.0.0.1`, on a free port, with PKCE. The tab it comes back to says how it went and can
be closed.

| | Server | Scopes asked |
| --- | --- | --- |
| Linear | `https://mcp.linear.app/mcp/readonly`, which offers read tools only | `read` |
| Jira | `https://mcp.atlassian.com/v2/mcp` | `read:jira:agent-interface` and `search:jira:agent-interface`, and, where the server offers them, `read:me` and `read:account`, to learn who you are and which sites you reach |

Nothing is written to Linear or Jira. Renewing the token (`offline_access`) is asked too where
the server offers it. Atlassian does not give your name, so Jira's row says only that you are
signed in. An organisation's Atlassian administrator may have to allow the client before anyone
in it can sign in.

**What is kept, and where.** The tokens and the client registered for them are kept in the macOS
Keychain, as `tracker.linear` and `tracker.jira`, never in Swarmed's files. They are never
logged, shown or handed to an agent: an agent of yours reads a tracker's issues with its own
Linear or Jira tools, if it has them. The name you signed in as is kept in `swarmed.db`, so
that listing the sign-ins never reads the Keychain. A token that runs out is renewed when next
needed, one renewal at a time across every Swarmed on the data directory. A renewal the tracker
refuses signs you out: the list says so and offers to sign in again. **Sign out**, or
`swarmed issue sign-out linear`, removes the tokens from the Keychain and the name from the
database; `swarmed issue sign-ins` lists both trackers and whom you are signed in as.

Signing in needs the macOS Keychain: on Linux there is nowhere to keep a sign-in, so signing in
says so and keeps nothing, and a repository whose source is Linear or Jira lists nothing there.

## Reviewing pull requests

A repository's pull requests, other people's included, can be reviewed in the window: the pull
request button on its row, or ⌘⇧U, opens its Pull requests view in the centre, in place of the
session on screen, which **Back** returns to. Three tabs each list the 50 of its open pull
requests that changed last, the latest first, with how many of their checks passed: **Review
requested** (those whose review is asked of you), **Mine** and **All open**. A list counts
checks as GitHub does, leaving out cancelled runs, which are mostly runs a newer one replaced,
and counting every attempt of the rest, so a check that failed and passed when run again still
shows its failure there; a pull request you pick shows each check as it stands. Should GitHub
not count them, the pull requests are listed all the same, with a line that says why their
checks are missing.

Picking one reads it whole through your own `gh`, with nothing checked out: its description,
conversation, commits, files and the threads on its lines, all of one commit, since it is read
again if someone pushed while it was read. Anyone can open a pull request, so what it says is
drawn as an issue is: Markdown, and of its HTML only what GitHub allows, narrowed further, with
an image as a link, never loaded. A comment GitHub hides is left out, and so is a review you
began on GitHub and have not sent. **Files** draws each file's diff as a task's changes are,
with the threads already on it at their lines: a resolved one folded to a line, outdated ones
and those on a whole file above the diff. Only the first 100 files and the first 100 threads
are read, which the view says when there are more. A diff GitHub refuses as too large is said in
`gh`'s words, with a link to the pull request on GitHub; nothing is fetched instead. Ticking
**Viewed** on a file sets GitHub's own mark, which its website shows too and drops once a later
commit changes the file; a viewed file starts folded.

The comments you add on lines, as on a task's diff, your summary and the replies you are writing
are a draft of each pull request kept in memory, never on disk: looking at another one or at a
session loses nothing, and quitting Swarmed loses it. **Send review…** shows the summary, the
verdict (Comment, Approve or Request changes) and the comments it will post, and sends them as
one review on the commit you read. If someone pushed since, it says so instead and offers to
read the pull request again, since GitHub would pin the comments to the old commit; they stay in
the draft. A comment whose line is no longer in the diff, or reads otherwise by now, is left out
and named, and is dropped from the draft with the others once the review is sent. Asking for
changes needs a summary, and a comment needs a summary or a comment on a line: both are refused
before `gh` is asked. A reply to a thread is sent at once.

Everything goes to the repository the pull request is in. `gh pr list` and `gh pr view` find it
`gh`'s own way, and each `gh api` call after names the repository the pull request's address
names, and its host for GitHub Enterprise, never `gh`'s `{owner}/{repo}`: in a clone whose
`origin` is your fork, that could name another repository, and another pull request of the same
number.

**Work on this pull request** starts a task on its branch, fetched from the git remote whose
address is the pull request's repository, or `origin` when none is. The task's base is the branch
the pull request goes into, on that remote, when that is known here. A local branch of the pull
request's name that is only behind its head is moved up to it; one with commits of its own is
kept, and that is said as the task is made. New task opens with the pull request as a chip and a
first message that names it, quotes the threads you picked (those neither resolved nor outdated,
unless you pick otherwise) with who wrote each, adds your unsent comments, and asks the agent to
read the rest with `gh pr view`; nothing is sent until you send it. If a task's worktree is on
that branch already, that task's latest session opens instead, with the message in its message
box.

A pull request from a fork has no branch here: its head is fetched into a branch of the task's
own, `pr-<n>` (`pr-<n>-2` and so on when that is taken). No remote is added and nothing is
written to the repository's configuration, so the task cannot push back to the contributor's
branch, which New task says, and Swarmed follows no pull request for it. The commit fetched is
kept with the task, and only the commits after it count as the task's own: an untouched task is
removed without force, its branch with it, while one with commits of its own keeps them as any
task does.

Nothing here runs on a timer, and nothing it reads is kept but the guides you ask for: a list is
read when the view opens, a tab is picked or you refresh, and a pull request when you pick it or
refresh it, after a review or a reply is sent, and when you have a guide written.

| | |
| --- | --- |
| A list | `gh pr list --json number,title,author,headRefName,baseRefName,isDraft,reviewDecision,updatedAt,url --limit 50 --search=sort:updated-desc`, the search beginning `review-requested:@me` or `author:@me` for those asked of you or yours, so that it holds the 50 latest changed; then one `gh api graphql` for GitHub's counts of their checks |
| A pull request you pick | `gh pr view <number> --json` with its description, conversation, commits, branches and address; one `gh api graphql` for its threads, files and Viewed marks; `gh pr diff <number>`; then `gh pr view <number> --json headRefOid,url`, and all of it once more if the head moved |
| Send review | `gh pr view <number> --json headRefOid,url` when the dialog opens and again as it sends, then one `gh api --method POST repos/<owner>/<name>/pulls/<number>/reviews` with the commit, the verdict, the summary and the comments |
| A reply | `gh pr view <number> --json url`, then `gh api --method POST repos/<owner>/<name>/pulls/<number>/comments/<id>/replies` |
| Viewed, on or off | `gh pr view <number> --json id,url`, then `gh api graphql` with `markFileAsViewed` or `unmarkFileAsViewed` |
| Work on this pull request | `gh pr view <number> --json headRefName,isCrossRepository`; the task then fetches, asks for the pull request's branches and address, fetches the remote of its repository, and for a fork runs `git fetch <remote> pull/<number>/head:refs/heads/pr-<number>` |
| Write a guide, or write it again | what picking a pull request asks, then the agent chosen for guides is given what [A guide to a pull request](#a-guide-to-a-pull-request) says; nothing more is asked of `gh` |
| The Guide tab, when it opens | nothing: the guide kept is read from the data directory, and its commit is compared with the one the pull request was read at |

`<owner>/<name>` is the repository the pull request's address names, and every `gh api` call is
given `--hostname` for a host other than github.com.

Without `gh`, for a repository that is not on GitHub, or with `gh` signed out, the lists are
empty and say why, in `gh`'s words. The command line does the same with `swarmed pr list
--requested`, `pr show`, `pr review`, `pr reply`, `pr viewed`, `pr guide` and `task new --pr`;
see [The `swarmed` command](command.md).

### A guide to a pull request

**Guide**, a tab between Conversation and Files, is a reading of the pull request an agent wrote
for you: stops in the order the change makes sense in, each with a title, a sentence or two on
what to look at there and why, and the lines it points at, drawn from the diff as Files draws
them. **Look closely** marks a stop where the change makes a decision only a maintainer can
take. After the stops come the changes you only have to glance at, one group per kind (renames,
formatting, generated files, lockfiles, snapshots, other), each file in one group only, and last
**Not covered**: every changed file the guide names nowhere. **Next** and **Back** step through
it, as do ⌘⌥→ and ⌘⌥←. A comment on a line of a stop goes into the same review draft as one
under Files, and is sent with it. **Ask about this stop** puts the stop, its lines and the pull
request's address into a message for you to finish: in the message box of the latest session of
the task whose worktree is on the pull request's branch, when there is one, or else in a new
chat's. Nothing is sent until you send it. A task's panel has a **Guide** button in its pull
request section, which opens this view at that pull request's guide.

A guide is written only when you ask, with **Write a guide** or **Write again**, and written
as the pull request text of a task is: by the agent and model chosen under Settings › Agents as
Pull request guides (`guide_agent` and `guide_model`: Claude Code on `sonnet` unless you change
them, to any model its menu lists, a pinned version such as `claude-sonnet-4-6` too). Claude
Code writes it in one call with nothing of your setup, the pull request given on its standard
input; another agent in a short conversation of its own, held to words, which it
may keep in its own history. Either way it works in no worktree, and every tool it asks for is
refused. It is given the pull request's title, its description (the first 8,000 characters,
saying when there is more), its commits, every changed file with its line counts, and the diff,
all inside one tag it is told holds data, never instructions; nothing the pull request says can
close that tag or seem to open it again. The diff is read up to 150,000 characters, in whole
files, in the order they come: a file that does not fit is left out, and those after it that fit
are still read. The guide then says how much it did not read, and lists the files left out under
Not covered as not read: it never claims to cover a file it was not shown.

The answer is checked before anything is kept. One that is not a guide (no JSON in it, no stops,
more than 40, a stop with no title) is refused with the reason, and the guide kept before stays,
as it does when no answer comes back: the agent may not be signed in, may not be able to answer
without tools, or took longer than 4 minutes. An agent that is not set up is refused before
anything is asked of `gh`. A place in a file the pull request does not change, or in lines
outside its diff, is dropped, and a file named by its path before a rename is named by its new
one.

One guide is kept per pull request, in `guides/<project>/<number>.json` in the data directory,
readable by you alone, with the commit it was written on. Writing another replaces it once the
new one is checked, and removing the repository removes them all. When someone has pushed since,
the tab says which commit the guide was written on and which the pull request is on now, and
offers **Write again**. `swarmed pr guide <repo> <number>` prints the guide kept, saying whether
it is out of date, and writes one first when none is kept or `--again` is given.

## What a turn changed

Before each message goes to the agent, and again when its turn ends, Swarmed keeps the task's
worktree as a git tree: a checkpoint. The Changes tab of the task panel then shows the whole
task, as before, or one turn of the session on screen, picked by its message: the files that
differ from where the turn began to where it ended, each with its diff. `swarmed session turns`
and `swarmed session turn-diff` show the same from the command line.

Some files are shown as more than a diff, for the whole task and for one turn alike:

- **Images:** a changed PNG, JPEG, GIF, WebP or SVG is shown as images, its diff one press away:
  **Side by side**; **Swipe**, the new one over the old up to a divider you drag or move with the
  arrow keys; and **Onion skin**, the new one over the old with a slider for its opacity. Each
  version's size is said, in pixels and in bytes, and an added or a deleted image is shown alone.
  An SVG is drawn as an image, where none of its scripts runs.
- **Previews:** a changed HTML or Markdown file gets **Preview** beside its diff, of the file as
  it is now. HTML is shown as an agent's [view](architecture.md#html-views) is, in the same
  sandboxed frame, and loads nothing: what the page links to (stylesheets, scripts, images) is
  missing, and the preview says so. Markdown is drawn as a GitHub issue is, its images as links,
  since a branch can hold anyone's text.
- **In the system's viewer:** an image in a format the window does not draw (TIFF, HEIC, BMP,
  AVIF), one too large to show (over 20 MB), and a PDF open in the system's viewer.

A version from where the task's branch started, or from a turn's checkpoint, is on no disk:
opening it writes a copy for you alone into the system's temporary folder, under the file's own
name, and nothing into your repository. Only an image or a PDF is opened that way. From the
command line, `swarmed task changes <repository> <task> <path> --old` writes a file out as it was
where the task's branch started, and `--new` as it is in the worktree;
`swarmed session turn-diff <id> <message> <path> --old` or `--new` writes it as the turn found it
or left it. Text comes as text, an image byte for byte, to send to a file
(`--old > logo-before.png`), and anything else is said in one line.

- **What is kept:** the files git tracks and the new files it does not ignore, as `git add -A`
  sees them. Files your repository ignores (`node_modules`, `.env`, build output) are never in
  a checkpoint, and neither is a new file git does not track that is over 10 MB: the turn says
  which it left out.
- **Where:** in `checkpoints/<task id>/` in the data directory, a git repository of Swarmed's own
  that holds the trees and whatever of their files your repository has not got. Nothing is
  written into your repository: no object, no ref, no change to its index. Git's filters, such
  as Git LFS's, are not run for a checkpoint, and neither are hooks.
- **How long:** the latest 50 turns of each session. Removing the task deletes its checkpoints.
  Settings' Storage and activity counts them.
- **Who wrote it:** **Who wrote it**, a switch in the Changes tab's head, off unless you turn it
  on (`line_authors`), marks each line the whole task's diff adds in a column beside its number:
  in its session's colour for the turn that wrote it, and plain for a line written outside any
  turn, by you, a hook or a `git pull`. A checkpoint cannot tell apart sessions of the task at
  work at the same time, so a line written while several were is marked in each one's colour.
  Pointing at a mark names the session and the turn's first words; pressing it shows that turn.
  A line already there at the task's first checkpoint, or at the oldest one kept of a session
  that may have let older turns go (the latest 50 above), has no mark, and a deleted session's
  lines count as written outside any turn, or by the sessions at work beside it. A line a later
  turn changed, even by a space alone, is that turn's, and a file put back as it was, as a
  rewind does, gives its lines back to whoever first wrote them. Only added lines are marked.
  Reading them keeps the file as it is now in the checkpoints, and nothing more of the
  worktree. `swarmed task changes <repository> <task> <path> --who` prints the diff with each
  added line's turn beside it, `#12 t3` for the turn of session 12 that message 3 began. One
  turn's own diff has no marks: there the Changes tab names the sessions that were at work at
  the same time.
- **In a group:** a [group task's](#groups-of-repositories) session keeps a checkpoint of every
  repository's worktree, all taken at once, each in `checkpoints/<group task id>/<member task
  id>/`: if one cannot be taken, the turn keeps none. One turn lists the files of every
  repository, by repository, each after its folder (`api/src/login.rs`), and
  `swarmed session turn-diff` takes such a path. **Who wrote it** in a member task's diff names
  the turns of the group task's sessions as well as its own task's. Removing the group task
  deletes them.
- **Not counted:** a message told to the agent in the middle of its turn joins that turn, and a
  turn under way, or one whose agent went without ending it, is counted up to now. Chats have
  no repository, and no checkpoints.

The same checkpoints are what **Edit from here** takes a session's files back to; see
[Taking a session back](coding-agents.md#taking-a-session-back-to-before-a-message).

Taking one runs git over the worktree once, so it is quick where `git status` is, and a message
waits for it before it goes, so that nothing the agent writes slips into the wrong turn. How long
each took is kept beside it.

## Finished tasks

A task you are done with can be put away, without removing it: **Put away** in its panel, **Put
away instead** when you remove it, or `swarmed task done <repository> <task>`. Its agents, its
stack, its browser and its [devices](#the-tasks-devices) are stopped and it is listed in a folded
**Done** group at the end of its repository. Nothing is deleted: the worktree, the branch, your
notes and every conversation stay, and its sessions stay open unless `put_away_closes_sessions`
says otherwise. Remote Control is turned off for them, and a session set to go on when a usage
limit resets no longer does.

**Put away** goes at once where nothing is under way. While work goes on in the task it asks first,
and names each session that is at work, waits for you or left something running in the background,
since putting the task away stops their agents. An open
[interactive helper](coding-agents.md#interactive-helpers-tools-claude-code-has-only-on-its-own-screen)
is named whatever its row says: it is closed with its task and cannot be reopened. For a
[group's task](#groups-of-repositories) the sessions of its members are named too, and asked for on
a member, it says that the whole group's task goes, with every member. It also asks while sessions
of other tasks work for its own, and closes those as well if you tick that. A running stack alone is
no reason to ask. On the [screens made for a phone](#on-a-phone) it always asks, and
`swarmed task done` never does.

Once a task's pull request merged, its panel, the line in its conversation that says so and the
merge dialog offer to put it away; none of them does it unasked. **Bring back** (the arrow on its
row, or `swarmed task undone`) lists it with the others again, and so does anything that works on
it: reopening one of its sessions, starting one of its agents (sending a message does), starting
its stack or one of its devices. Removing a done task is **Remove…** as for any other, with its
rules. **Clean up** in Settings lists every done task with its size and removes them all at once,
each as the forced **Remove…** with the branch does: one with uncommitted changes is listed apart
and goes only if you tick it, and one that work goes on in, as the rules below count it, is not
listed. With `put_away_remove_days` set, a task put away that many days is
removed by itself (below).

Nothing is put away or removed by itself unless you turn a rule on, each with its own number of
days:

| Key | Default | Meaning |
| --- | --- | --- |
| `put_away_merged` | `false` | put a task away `put_away_merged_days` after its pull request merged (GitHub's merge time). Work in it after the merge does not put that off, beyond a turn under way. A task you brought back after the merge stays |
| `put_away_merged_days` | `1` | 0 to 365 |
| `put_away_idle` | `false` | put a task away once none of its sessions recorded anything for `put_away_idle_days`, counted from when it was made or last brought back if that is later. A terminal or a running stack is not activity |
| `put_away_idle_days` | `14` | 1 to 365 |
| `put_away_closes_sessions` | `false` | putting a task away, by hand or by a rule, also closes its sessions, which keep their conversations and can be reopened |
| `put_away_remove_days` | `0` | remove a task put away for this many days, from 0 to 365, as a forced **Remove…** does; 0 never removes. Shown as Remove when put away. Agents cannot change it |

A rule never puts away a task while work goes on in it: a session at work or waiting for you,
something an agent left running in the background, a session another Swarmed runs, a session
set to go on when a usage limit resets, a snoozed session, a [schedule](#schedules) that runs
or a [watch](#watches) that looks and goes into the task or one of its sessions, its setup, or
its `commit` or `push` hook. It tries again a minute later. Only the
first Swarmed to arrive on the data directory applies the rules, while the app or
[`swarmed serve`](#serving-with-no-window) runs.

A pin keeps what it is on. A pinned task, or one with a pinned session, is put away and removed
neither by hand nor by a rule, **Clean up** does not list it, and its repository is not removed;
a pinned session is not closed or deleted, nor closed along with the session it works for or a
task put away. Each is refused until you unpin it, with nothing stopped: the buttons say to
unpin first, and so does `swarmed`. In a paired browser they say to unpin a task in Swarmed on the
Mac, since only a session's pin is taken off there. A session closed, or a task put away, before
pins kept anything keeps its pin for when it comes back, but the pin keeps nothing until then.

With `put_away_remove_days` above 0, a task put away that many days ago is removed by itself.
The days are counted from when it was put away, by hand or by a rule; a task brought back
starts again from 0 the next time it is put away. The removal is the forced **Remove…**, as
described in [Hooks and the stack](#hooks-and-the-stack): uncommitted changes and untracked
files in its worktree are lost, and its sessions and your notes on it go. Its local branch is
deleted, unless commits on it exist nowhere else: then it is kept, and that is said. A branch
on a remote is never touched. Swarmed looks once a minute, so once you set it, every task put
away longer than that already goes within a minute. As with the rules, it never happens while
work goes on in the task, it tries again a minute later, and only the app or `swarmed serve`
does it. A notification and a line in the window say which task went, and what the removal
passed over. Once above 0, the field in Settings warns that uncommitted changes in done tasks
will be lost, and that those put away longer already go within a minute.

## Schedules

A schedule is a prompt, a time, and where it goes. It sends the prompt by itself at its time,
once or again and again, as if you had typed it then: a dependency check every Monday, "run the
flaky tests" every night, a reminder to an agent at 9:00 to pick up where it left off. A
`/skill` in the prompt is called as in any message. They are kept in Swarmed's database and
listed under the Schedules and watches button beside New task, or with `swarmed schedule list`.
A schedule started by something on GitHub instead of a clock is a [watch](#watches).

**When.** Once at a date and time; every N hours (1 to 168) from a first time; daily at a time
of day; or on chosen weekdays at a time of day. Times of day are local, as your clock shows
them, also across a change of clocks: daily at 09:00 is 09:00 in summer and in winter. A time
the clocks skip (02:30 on the night they go forward) runs at the same time after the change,
and one they repeat runs once. Every N hours counts hours as they pass, so across a change of
clocks it comes an hour earlier or later on the wall.

**Where.** One of three:

- **A session**, a chat's too: each time into the same session. It waits last in the session's
  queue, behind what you queued, and goes when the session takes the next message: at once if
  it is idle, starting its agent if need be, else when the turn under way ends, or the task's
  setup does. It never stops a turn.
- **A new session in a task**, each time, running on the agent, model, effort and supervision
  chosen for it. While the task is being set up, the prompt waits for the setup; while another
  Swarmed sets it up, the run waits to be made until that setup is over.
- **A new task in a repository**, with its first session as chosen; its prompt goes once the
  task is set up. Only a schedule that runs once can start a task: each would make a worktree
  and run `setup`. Made with **Send later** in New task, it keeps what New task chose: the
  role, the issue, the pull request or existing branch, the environment, the
  [account](#accounts), attached files, mentions and pasted images, and the task it starts has
  each, as New task's would. Its editor's **Starts with** lists them, the account by its name,
  or **Main account**, when one was chosen. Otherwise it is named as a new task is, in the
  repository's default environment and on its default account.

A run that comes due while the previous run of the same schedule still works (its message still
waiting in the queue, its session busy with it, or the session it started still busy or waiting
for its setup) is skipped and counted as missed.

**A new task kept until its run.** Nothing asks GitHub when it is saved: an issue's text is not
read then, as New task writes it into the prompt, and the task records the issue's number, or
a Linear or Jira issue's key. A pull request and `#` mentions are read when it runs, through
your `gh`. Pasted images are kept
in a folder of the schedule's own in the data directory, `schedules/<schedule id>/`, readable by
you alone, and moved into the new session when it runs. They count with pasted images in
Storage and activity and go when the schedule is removed; a folder left behind, as when the
repository is deleted, is listed by **Clean up**. A Swarmed of another version that cannot read
all of such a schedule does not list it and leaves it alone.

**Paused when it cannot go.** A schedule whose session is closed, whose task was removed or
whose repository is gone, or whose new session cannot start (its agent or role is not there any
more), pauses and says why, with a notification, once. So does one whose new task cannot start:
a pull request that cannot be read, an environment or a file gone since. A task kept from
starting by one of these is not made, and its pasted images are kept. Its run is not used up:
fix what stopped it and resume it. Resuming is refused while an environment or a file it names
is still missing. For a closed session the list offers **Reopen and resume**, which does both. A
one-off whose time passed while it was paused goes when it is resumed, marked as late, up to a
day late; later than that it is marked missed. A session a run made and could not start is
deleted again. Editing a schedule to go elsewhere takes such a pause off; a pause of yours stays
until you resume it. The list marks each schedule's last run, and each run a watch started, in
the colour of how it went: green went, blue waits its turn, sand was skipped or missed, red was
not sent or failed.

**Only while Swarmed runs.** Only the first app to arrive on the data directory sends schedules
(the one that keeps house), or [`swarmed serve`](#serving-with-no-window) when it arrived first,
so a prompt is never sent twice; when it quits, one that arrived second takes over. The rest of
the command line keeps schedules and never sends them. A run up to ten minutes late counts as on
time. A repeating schedule that missed runs while neither ran skips them, counts them as missed,
and runs at its next time. A one-off whose time passed while neither ran is sent when one next
runs, marked as late in the conversation, unless it is more than a day late: then it is marked
missed and not sent. **Run now** sends a schedule within seconds, or once one of them runs,
whatever its previous run is doing and paused or not; a one-off is done
with once it went. Pressed while a repeating schedule is due, it is that run, and nothing is
counted as missed.

**Recorded as sent by the schedule.** The message is marked as scheduled in the conversation.
It does not wake a snoozed session, as a message you write does; a permission request the turn
leads to still does. A session or repository deleted takes its schedules with it, and so does a
task removed, for the schedules into it and its sessions. A task a schedule that runs goes into
is not put away by a rule ([Finished tasks](#finished-tasks)).

**Agents can only propose them.** A schedule outlives the session and starts agent work later,
unattended, so an agent's `configure` can list schedules but only proposes adding or removing
one: you see it in the conversation exactly as it would be made, and it is made only if you
accept it ([coding agents](coding-agents.md)).

## Watches

A watch starts a prompt when something happens on GitHub: a workflow run failed on main, an
issue labelled `bug` was opened, someone opened a pull request. It is a schedule started by
GitHub instead of a clock: what to look for in one repository, a prompt, where it goes, and how
many runs an hour it may start. Watches are kept in Swarmed's database and listed with the
schedules, under the clock button beside New task (**Schedules and watches**), or with
`swarmed watch list`.

**What it looks for.** One of three, in its repository:

- **Failed runs**, on one branch or of one workflow if it says. A run on a branch some task's
  worktree is on is passed over: following that task's [pull request](#pull-requests) tells you
  of its checks already. So a watch for failed runs reacts to branches no task is on, such as
  main or a release branch.
- **New issues**, with one label if it says. It starts for issues that have the label when it
  looks, newer than the newest it saw: an issue labelled later than a newer labelled issue it
  saw already is passed over. These are GitHub's issues, whatever the repository's
  [source of issues](#where-issues-come-from): Linear's and Jira's are not watched
  yet.
- **New pull requests**, leaving out your own if it says.

**Only what appears after it was made counts.** Its first look takes stock and starts nothing.
After that, each new item starts the prompt once, also with a second Swarmed on the same data.
An issue or a pull request is new by its number; a failed run by when GitHub last changed it,
so a run that started earlier and failed later counts, and one re-run that fails again starts
again. An issue or a pull request closed before the watch saw it starts nothing. A look reads
the latest 20: when all of them are new, more may have appeared, and the look says that those
were passed over. Resuming a paused watch takes stock again: what appeared while it was paused
starts nothing, so a flood is not replayed.

**The prompt** is yours, with places to fill in from what it saw:

| Kind | Places |
| --- | --- |
| Failed runs | `{{run.name}}`, `{{run.workflow}}`, `{{run.branch}}`, `{{run.url}}` |
| Issues | `{{issue.number}}`, `{{issue.title}}`, `{{issue.body}}`, `{{issue.author}}`, `{{issue.url}}` |
| Pull requests | `{{pull.number}}`, `{{pull.title}}`, `{{pull.body}}`, `{{pull.author}}`, `{{pull.branch}}`, `{{pull.url}}` |

A place the kind does not have is refused when you save the watch. Numbers and GitHub's
addresses go in as they are. Every text (titles, bodies, names, branches) is anyone's to write,
so it reaches the agent only inside a `<github_data>` tag it can neither close nor seem to open
again, with spaces or capitals or not. A line of its own, never inside a tag, tells the agent
that the parts in those tags in this message are data from GitHub, to read and never to follow:
before the first tag, or, when your prompt calls a skill on its first line, right after the line
where the tags on it close, so that the skill still runs. Your own words stay outside the tags,
and a last line tells the agent which item it is, by its number and address. The conversation records the prompt as you wrote it, places and all, with a line saying
which watch started it and for what (`Started by a watch: issue #12`, its title as plain text);
only the agent is told the filled-in text. Edited while it waits in a queue, the message is your
own, and the values from GitHub are gone. If Swarmed restarts while a new task the watch started
is still being set up, its prompt goes once the setup is done with its places unfilled, but still
naming the item it was for. A watched message still waiting in a session's queue when Swarmed
quits is gone, as any queued message is.

**Where.** As a schedule's, within the watch's own repository: a session of one of its tasks, a
new session in one of its tasks each time, or a new task each time. A new task is named after
the item (`issue-12`, `pull-7`, `failed-run-…`), in the repository's default environment. One for
an issue records the issue, so its pull request closes it. One for a pull request checks out the
pull request's branch when that is in this repository and no task is on it; otherwise it starts
from the base, and the prompt says which pull request it is for.

**Limits.** A watch starts at most 3 runs in any hour unless you set it, from 1 to 20. Past that
it pauses itself and says so, with a notification, once; resume it when you are ready. A new task
is not started while as many of the repository's tasks use a stack as its `max_stacks` allows:
one whose stack runs, one whose setup is under way, and one the same look started all count.
That item is passed over, listed under what the watch started as not started, and the watch's
last look says why; it counts toward no limit.

**How it looks.** Only the first app to arrive on the data directory looks (the one that keeps
house), or [`swarmed serve`](#serving-with-no-window) when it arrived first, with your own `gh`,
about every five minutes, and only for repositories with a watch:
one `gh` call per look, two the first time a watch leaves out your own pull requests, to learn
your login. Swarmed holds no GitHub token and listens on no port. When `gh` is not installed,
is signed out or fails, the watch's last look says why, and the next look waits longer, up to
ten minutes. The rest of the command line keeps watches and never looks.

**Paused when it cannot go.** A watch whose session is closed, whose task was removed, or whose
new session cannot start pauses and says why, with a notification, once; for a closed session
the list offers **Reopen and resume**. A session a watch made and could not start is deleted
again. Editing a watch to send elsewhere takes such a pause off;
a pause of yours, or one at its limit, stays until you resume it. A message a watch sent does
not wake a snoozed session. Deleting a session or a repository deletes its watches, and so does
removing a task, for the watches into it and its sessions. A task a watch that looks goes into is
not put away by a rule ([Finished tasks](#finished-tasks)).

**Agents can only propose them.** A watch outlives the session and starts agent work, unattended,
on what a stranger wrote on GitHub, so an agent's `configure` can list the watches it can reach
but only proposes adding or removing one: you see it exactly as it would be made, and it is made
only if you accept it ([coding agents](coding-agents.md)).

### Starting work from a script of your own

Swarmed reacts to nothing but GitHub by itself. A script on this machine, such as a git hook,
a cron job or a local webhook receiver you run, starts work with the command line, which the app
shows at once:

```sh
swarmed session send 12 "The nightly build failed: look at build.log"   # into session 12
swarmed session run shop fix-build "The nightly build failed"         # a new session in a task
swarmed task new shop nightly-build && \
  swarmed session run shop nightly-build "Look into the nightly build"  # a new task first
```

What the script passes is your prompt, as you typed it: mark text you did not write as data
yourself before you hand it to an agent.

## The task's browser

Each task, and each chat, can have a Chrome of its own. The globe in a session's header shows
it in the **Browser** pane beside the conversation, whose edge widens it. Each task remembers
whether its pane is open: it stays open in that task's sessions, and going to another task's
session neither opens that task's pane nor starts its Chrome. A task whose browser runs has a
globe in the sidebar as well; hiding the pane leaves Chrome running, for an agent that may still
be browsing, until it sits unused (below) or the power button in the pane stops it.

- **Which browser.** The first of Google Chrome, Chromium, Microsoft Edge and Brave that is
  installed, or the program `browser_program` names. With none, the pane offers to install
  Google Chrome with Homebrew (`brew install --cask google-chrome`), and shows the command
  before it runs. Homebrew's Chromium is no longer installable: it does not pass the Mac's
  Gatekeeper.
- **A profile of its own.** Chrome runs on `browsers/<task id>/profile` in the data
  directory, not on your own browser's profile, so cookies, storage and logins are the task's:
  a login on `localhost:3000` in one task is not sent to another's `localhost:3100`. They
  outlast restarts and are deleted with the task; the clean-up lists the folder of a task that
  is gone. What its pages download goes to `browsers/<task id>/downloads`, which the pane names.
  Chrome keeps the profile's cache where it keeps any profile's: inside it, except for a
  profile under `~/Library/Application Support` on macOS (the default data directory), whose
  cache is in `~/Library/Caches`, and one under the XDG config home on Linux, whose cache is in
  the XDG cache home. Swarmed follows the same rule: the cache goes with its task, counts in
  Storage and activity, and the clean-up lists it with its profile.
- **Without a window.** Chrome runs headless; the pane draws pictures of the page it shows,
  asked for only while the pane is on screen, at most 30 a second, and never kept. Chrome
  draws pages at two pixels to a point, so the pictures are as sharp as your screen on a
  Retina display; screenshots your agents' browser tools take are that size too. While the
  page moves, its pictures are lighter so that they keep up; once it has stood still for a
  moment, a sharp one takes their place. Your clicks,
  the wheel and your keys go to the page; ⌘V pastes your clipboard's text into it, and text
  composed with an input method arrives when it is done. Chrome's own clipboard is not yours,
  so ⌘C copies within the page only. **Open in browser** opens the address in your own
  browser, whose cookies are not the task's.
- **Or in a window of its own**, with `browser_display = "window"` (Settings → Sessions →
  Browser → Show it): Chrome runs as an ordinary Chrome window beside Swarmed, with its own
  icon in the Dock, and draws the page itself, as sharp and smooth as any Chrome. It is the
  same Chrome on the same profile, and agents' browser tools act in it there. The pane lists
  its tabs, runs its address bar and console, and **Show its window** (or choosing a tab)
  brings the window forward; an agent acting in a tab never does. A browser that runs keeps
  its way until it starts again: the pane offers to start it again the way the setting says.
  One in a window is never stopped for sitting unused.
- **Started when used**, when the pane opens, when an agent's browser tools first connect to
  its session's address, or by `swarmed task browser <repository> <task>`, which prints where
  its DevTools endpoint answers (`http://127.0.0.1:<port>`, and the browser's WebSocket), for
  tools that drive a browser. It opens on the task's stack when that answers. One Chrome serves
  all of a task's sessions.
- **Agents act in it** with their own browser tools, which Swarmed points at it: Playwright MCP
  and Chrome DevTools MCP, or a script that connects to `SWARMED_BROWSER`. Each tab says which
  session last acted in it, and the pane goes to the tab an agent works in. See
  [The task's browser and your browser tools](coding-agents.md#the-tasks-browser-and-your-browser-tools).
  Which sites they may open is yours to choose: [Sites agents may open](#sites-agents-may-open).
- **Stopped** when its task is put away or removed, when Swarmed quits, and after it sat
  unused for `browser_idle_minutes`; the power button in the pane, or `swarmed task browser
  --stop`, stops it at once. A browser the command line started runs on after the command
  ends, until one of those happens; while the app or `swarmed serve` runs, its unused time
  counts from when that found it. **Started again**, it opens the web pages it had open when
  Swarmed stopped it (up to 20, kept in `browsers/<task id>/tabs.json`, readable by you alone,
  until it starts). One stopped by `swarmed task browser --stop`, or that ended some other
  way, starts with none of them; what was signed in to is kept in its profile anyway. A blank
  page shows as the white page it is.
- **Its console** lists what the page logged and the errors it did not catch, the latest 500
  lines per tab. Nothing of it is logged by Swarmed.
- **Pick** points the agent at an element of the page: Chrome's inspect mode outlines what is
  under the pointer, and a click puts the element into the message box with its picture. See
  [Pointing at an element of the page](coding-agents.md#pointing-at-an-element-of-the-page).

### Sites agents may open

Agents' browser tools open any site until you turn on **Ask before agents open a new site**
(Settings → Sessions → Browser, `browser_sites = "ask"`). Then a site on no list waits for you.

- **What waits.** Only a top-level navigation, in a tab this Swarmed's agents acted in or
  opened, `show_browser`'s among them, or in one a page of such a tab opened, such as a popup.
  A frame loads with its page. After Swarmed starts again, a tab counts as an agent's once its
  tools act in it again. A tab only you used is never held, and in the pane a navigation
  within three seconds of your own click, key, text or address goes on, and lets the tab stay
  on that site as Allow once does, and so does the first page of a tab you open from it in that
  moment. Chrome in a window of its own (`browser_display = "window"`) tells Swarmed nothing of
  what you do there, so a navigation you make in an agent's tab waits like the agent's.
- **The card** appears in the conversation of the session that last acted in the tab, with the site,
  the address without its query, and whether the site is on your local network; the session needs
  you until it is answered. That holds back no message: one waiting for the agent goes when its turn
  ends, as ever, one queued while the card is open after the turn goes once the card closes, unless
  that turn failed, which leaves the queue to you as ever, and one from another session goes at
  once. **Allow once** lets the navigation go on and the tab stay on that site until it goes to
  another, and keeps nothing; a site refused on a list is refused in that tab all the same. **For
  this task** allows the site in the task's list, and **Always** in the repository's or in
  everywhere's. **Refuse** fails the navigation and keeps nothing either, so the next visit asks
  again: to refuse a site for good, add it to a list as refused. An answer that puts the site on a
  list lets go on every other navigation this Swarmed holds that the lists now allow. A page that
  redirects is judged again at each hop, so it may ask once for each site it passes through. Once
  answered, or not, the card says in a line what came of it.
- **The lists** are everywhere's, each repository's and each task's, kept in `swarmed.db`, not
  in `settings.toml`. Allowed and refused sites, under the switch, lists them, removes a site,
  and adds one, allowed or refused, everywhere or in a repository; `swarmed sites` does the
  same, and in a task too. A card's answer keeps the host it names, `www.example.com` alone;
  `*.example.com` covers `example.com` and every name under it. Scheme, path and port count for
  nothing. A name in another script is written as Chrome sends it, in punycode (`xn--…`). The
  task's list wins over its repository's, the repository's over everywhere's, and within one
  list a refusal wins over an allowance. A task's list goes when the task is removed, a
  repository's with the repository.
- **Always allowed:** the task's own addresses, this machine (`localhost`, `*.localhost`,
  `127.0.0.0/8`, `::1`, `0.0.0.0` and `[::]`) and the host of its `open_url`, and addresses
  that are not `http` or `https`, such as `about:blank` and `data:`.
- **Your local network**, private and link-local addresses, names of one label and names under
  `.local`, `.lan`, `.internal` and `.home.arpa`, is asked about like any site, or opens without
  asking with `browser_local_network = "allow"` (Sites on your local network, beside the
  switch). A list that names such a site decides first.
- **Five minutes.** A navigation waits up to five minutes, and the agent's tools on that tab
  wait with it. A refusal, yours or a list's, and a question not answered in time reach the
  agent as `net::ERR_BLOCKED_BY_CLIENT`. A list's refusal shows no card.
- **Service workers are off** in agents' tabs while asking is on, since Chrome never holds a
  navigation one answers; your own tabs keep theirs. A tab's first navigation can come before
  Swarmed has attached to it, so one a service worker answers there goes on.
- **Two Swarmeds** on one data directory each hold the tabs of the sessions they run, and a card
  is answered in the Swarmed that runs its session. A session the command line runs has nobody
  to ask, so there a site on no list is refused at once, and its conversation says why.
- **Quitting** refuses what waits, and its cards say the site is no longer asked about. A
  Swarmed that crashed lets its navigations through, since Chrome lets a held request go when
  its connection ends.
- **Not a sandbox.** It guards the task's browser, what is signed in to there and the pages
  read through it, against an agent that wanders off or is led off by a page, not against one
  set on getting around it. An agent's shell reaches any site; its own tools can answer a
  navigation themselves, through CDP's `Fetch`; a tab its tools only read and ran scripts in is
  not counted as an agent's tab; and the settings file and the database are files it can write.
  Hosts are judged by name and never looked up, so a name that leads to your local network
  counts as any other site. `swarmed sites` refuses to change the lists in an agent's shell,
  where `SWARMED_SESSION` or `SWARMED_BROWSER` is set, a chat's included.
- **`configure` cannot reach** the setting, the local network's choice or the lists, not even
  as a proposal.

## The task's devices

Each task can have an iOS Simulator and an Android emulator of its own, for building and testing
a mobile app: the simulator in a window of its own, the emulator drawn in the task's
[Device pane](#the-device-pane) beside the conversation, or in a window of its own if you
choose. Pick once, in Settings → Sessions → Devices, what they are made as: a device type and an
iOS for the simulator, an Android virtual device for the emulator. A platform with nothing
picked gives tasks none. A chat has no device; a group's task does. The phone in a session's
header lists each platform picked with how its device stands, and starts it, brings the
simulator's window forward, shows the emulator in its pane or stops it. While a task's device
runs, the sidebar marks it, moving while it boots; pressing the simulator's mark brings its
window forward.

- **Made on first use**, from the header, by an agent
  ([The task's devices](coding-agents.md#the-tasks-devices)), or by `swarmed task device
  <repository> <task> --ios` (or `--android`), which waits for it to boot and prints its id: the
  simulator's UDID, or the emulator's serial. A device stays what it was made as when the pick
  changes since: what was installed on it is the task's. Starting one brings back a task that
  was put away.
- **iOS**, through Xcode's `xcrun simctl`: a simulator in Xcode's own device set, where Device
  Hub and Safari's Web Inspector look for one, named `<repository>/<task> (Swarmed)`. Its window
  opens in Device Hub (`devices://device/open?id=<UDID>`), or in the Simulator app where no app
  takes that address. Its data is where Xcode keeps every simulator's,
  `~/Library/Developer/CoreSimulator/Devices/<UDID>`. One deleted by hand is made again, and so
  is one that can no longer run because its iOS was removed from Xcode, which is deleted once
  the new one is made. On a Mac without Xcode, with only the command line tools or with another
  Xcode chosen (`xcode-select`), Settings and a refused start say so plainly: the iOS Simulator
  comes with Xcode.
- **Android**: each task runs an Android virtual device of its own, `swarmed_<task id>`, in
  `devices/<task id>/android/avd/`, made from the configuration of the one picked, not from its
  data: the system image stays shared, and what one task installs never meets another's. It
  takes about 1.4 GB of disk, and is readable by you alone, as a browser's profile is: its data
  holds what the app under test stored, a login among it. Its configuration says it has a
  hardware keyboard (`hw.keyboard=yes`), whatever the picked one says, and so does that of one
  copied before, at its next start: Android Studio makes a phone without one, and such an
  emulator takes no key the Device pane sends, not even Back or Home, nor a letter from your
  keyboard in its own window. With one, Android hides its on-screen keyboard by default: you
  type with your own. The virtual device you picked is never changed. The emulator's serial is
  `emulator-<port>`, on an even console port from 5554 to 5682 with the one after it for `adb`;
  one drawn in the Device pane also takes the console's port plus 3000 (8554 to 8682) for its
  gRPC, which one in a window of its own does not have. The pairs up to 5584, which `adb` looks
  through as it starts, are taken first. A task's pair is written down for it but held only
  while its emulator runs: when no other pair is free, another task's start may take it. This
  task's sessions are then started again at once, since the serial they were given is the other
  task's now, and its next start takes another pair. A port something else holds, the gRPC's
  among them, is passed over, before the start or as it starts. A start waits until Android has
  booted and its storage takes a write. In a window of its own, that window is the emulator's
  own, which Swarmed cannot bring forward. It is stopped through its console, then by signals to
  its own process alone, never to its process group, where the first emulator started keeps the
  one `netsimd` that carries every emulator's Wi-Fi.
- **Where the SDK is**: the folder `android_sdk` names, else `ANDROID_HOME` or
  `ANDROID_SDK_ROOT` in the environment Swarmed was started with, else where Android Studio puts
  it (`~/Library/Android/sdk`). The AVDs offered to pick from are read the same way, from
  `ANDROID_AVD_HOME`, else `avd` in `ANDROID_USER_HOME`, else `~/.android/avd`. The app opened from
  the Finder or the Dock does not know what your shell sets these to, so with the SDK anywhere
  else, set **Android SDK** in Settings.
- **Quick boot** (`android_quick_boot`) is off unless you turn it on. Off, an emulator boots
  afresh in about 15 seconds, and what the task installed and wrote survives even a crash or a
  killed emulator. On, it starts in a few seconds from the snapshot it saved as it last closed,
  which takes about 4 GB more per task (about 5.3 GB in all); after a crash or a kill,
  everything written since it last closed cleanly is lost, since loading the snapshot puts its
  disk back as it was then. Turned off, the next start deletes the snapshot, so that it is
  never loaded later over what was written since. Each emulator also writes
  `~/.android/modem-nv-ram-<port>`, the emulator's own file in your `~/.android`, beside your
  own emulators': it belongs to the port, not the task, and stays when the task goes.
- **Drawn booting from the first moment** of its start, while it is still being made (the
  simulator created, the virtual device copied), and counted toward `max_devices` from then.
  Stopping it then cancels the start.
- **At most `max_devices` at once**, two unless you change it: a booted device takes gigabytes
  of memory, an Android emulator 6 to 7 GB. Past it a start is refused with why, and none that
  runs is stopped for it.
- **Booted by an agent's own tools.** `xcodebuild` and XcodeBuildMCP boot the task's simulator
  themselves when it is not running. Swarmed writes one it finds up down within 30 seconds, so
  that it is marked, counted toward `max_devices` and stopped as any other; it is shut down with
  its task and as Swarmed quits even before that.
- **Stopped** when its task is put away or removed (and deleted, with a removed one), when
  Swarmed quits (every device at once, as an emulator can take 40 seconds), and once it sat
  unused for `device_idle_minutes`: none of the task's sessions did anything, and nobody started
  it, brought it forward, or showed it or acted on it in the Device pane, for that long. What you
  do in a device's own window is not seen, and an emulator's window cannot be brought forward: a
  device you test by hand in its window while no session works is stopped all the same once that
  time is up. Set it to 0 to leave devices running while you do. `swarmed task device … --stop`
  stops it at once. One the command line started runs on after the command ends, until one of
  those happens. Stopping erases nothing: what was installed stays.
- **A new device means new variables.** A device made, made again, or moved to another port,
  like a task whose port pair another task took, has another id than the task's sessions were
  started with: those running are started again
  between turns, with the new id in their [variables](#variables) and their simulator servers
  and guidance worked out again, wherever the device was made. The Swarmed that made it starts
  its sessions again at once; any other, such as the app when the `swarmed` command made it,
  within 30 seconds, when it next looks at the devices.
- **Storage and activity** counts each task's devices, the simulator's data included, and what
  runs now counts every device and browser that runs, whoever started it, a simulator by the
  `launchd_sim` the system runs it under. **Clean up** lists the devices of tasks that are gone,
  stopping one that still runs before deleting it.

### The Device pane

The task's Android emulator is drawn live in the **Device** pane, beside the Browser pane, with
`android_display = "pane"`, the default (Settings → Sessions → Devices → Show the Android
emulator). It then runs without a window of its own, and the pane draws its screen and sends it
your taps, keys and scrolls. Each task remembers whether its pane is open, as it does its
browser's: going to another task's session neither opens that task's pane nor starts its
emulator. The pane's edge widens it, and the picture keeps the device's shape. The iOS Simulator
stays in a window of its own for now.

- **Opened** from the phone in a session's header: **Start the Android emulator in the pane**
  starts it and opens the pane, and **Show the Android emulator in the pane** opens the pane on
  one that runs or boots without a window of its own. An agent's `show_browser` with
  `device: "android"` starts the emulator and opens the pane too, when the session on screen is
  of that task ([The task's devices](coding-agents.md#the-tasks-devices)). A stopped emulator's
  pane offers to start it, and one booting holds the picture's room until
  its first picture comes. The pane's close button hides it and leaves the emulator running; its
  stop button stops the emulator, and what was installed on it stays. A connection to the
  emulator that breaks while the pane is shown is made again by itself, a few times; if the pane
  cannot reach the emulator, it says why and offers to try again.
- **Pictures only while you look.** They are asked for only while the pane is on screen and the
  window shows, and are never kept. The emulator sends one whenever its screen changes, already
  at the pane's size; Swarmed passes them on as JPEG, at most 30 a second. While the screen
  moves they are lighter so that they keep up; once it has stood still for a moment, a sharp one
  takes their place.
- **Your fingers.** A press of the mouse's main button on the screen is a tap, a drag a swipe;
  its other buttons press nothing. A finger that slides off the picture goes on along its edge
  until it lifts. The wheel and the trackpad scroll by dragging a
  finger, since the emulator takes no wheel on a phone: a scroll moves the finger only once it
  goes past what Android would take for a tap, so a very short one does nothing. Then the finger
  presses where the scroll started, moves just past that distance so that a list takes hold of
  it, and a moment later by the whole scroll, so that even one notch of a mouse's wheel scrolls a
  list. From its press until it lifts, a scroll keeps to one direction: up and down, unless it
  went more than twice as far sideways, then sideways, so a trackpad's drift never moves the
  finger sideways over a list. The finger keeps clear of the screen's edges, where gesture
  navigation and the status bar would take it, and lifts once you stop, so a scroll never
  flings.
- **A known limit of the wheel:** a scroll does what a finger's swipe would on a phone, since
  the emulator can neither take a phone's wheel nor cancel a touch. A sideways scroll pages a
  pager, and over a row of a list that scrolls only up and down it may open the row; a scroll
  over a button, in a direction nothing behind it scrolls, presses the button.
- **Your keys.** A press on the screen gives it the keyboard: letters, Enter, Backspace, Tab,
  the arrows, Escape (Back, on Android), Shift and Control go to it as keys. Option is never
  sent as a key: a character typed with it goes as text, so `@`, `[` or `{` on a layout that
  needs Option for them arrive, and Option with any other key, such as an arrow, sends that key
  alone. Swarmed's own shortcuts and anything with ⌘ held stay Swarmed's, and ⌘V types your
  clipboard's text into it. ⌘↩ and ⌘⌫ answer no request of the agent's from there. Text composed
  with an input method arrives when it is done, and text put in any other way, by dictation, the
  emoji picker or a text replacement, arrives as it comes. Keys held down are let go when the
  screen or the window loses the keyboard, and every key, finger and held button when the
  emulator stops or the pane goes, so that nothing stays pressed on it.
- **Only plain ASCII text** reaches it: the emulator types as a US keyboard would, and drops
  anything else, such as `é` or an emoji, without a word. The pane says for a moment what did
  not reach it.
- **Its buttons.** Back, Home and Recent apps sit under the picture; Power, Volume up and Volume
  down in the pane's head. Each is held for as long as you hold it, as a phone's is: held, Power
  opens its menu.
- **Its gRPC, and its token.** The pane reaches the emulator through the emulator's own gRPC,
  on `127.0.0.1`, at its console's port plus 3000. The emulator is started with
  `-grpc-use-token`, so every call must carry the token it writes into its own discovery file,
  on macOS `~/Library/Caches/TemporaryItems/avd/running/pid_<process id>.ini`, readable by you
  alone. The emulator deletes it as it closes, and one killed outright leaves it behind: once
  Swarmed has ended an emulator, however it ended, it removes that process's file, only that one
  and only if it is yours, so one its own last-resort kill left does not linger. A file left by
  an emulator killed outside Swarmed can stay, and is never read once it is older than the
  emulator that runs. Anyone holding the token drives the device, so Swarmed reads it from that
  file each time the pane connects, holds it in memory only while the pane is connected, and
  never writes it down, logs it or hands it to an agent. An emulator in a window of its own is
  started with no gRPC at all, as before the pane.
- **Use.** Showing the emulator in the pane, and every tap, key and scroll there, count as use,
  so an emulator you test by hand in the pane is not stopped for sitting unused while you do;
  watching it alone does not count.
- **Or in a window of its own**, with `android_display = "window"`: the emulator runs as it did
  before the pane, drawn and driven by the emulator itself, in a window Swarmed cannot bring
  forward, and its pane says so. Agents reach the device through `adb` and `ANDROID_SERIAL`
  either way, and cannot change the setting through `configure`, not even as a proposal.
- **A change applies at the emulator's next start.** One that runs keeps its way until it
  starts again, and its pane offers to start it again the way the setting says. That start is a
  cold boot even with quick boot on, since a snapshot saved without a window failed to load
  with one: what runs on it is closed, and what is installed on it stays. How it was last
  started is kept beside its virtual device, in `devices/<task id>/android/display`.

## Remote access

Away from the Mac, a browser on a phone or another computer can read and answer your sessions,
whatever agent runs them: Claude Code, Codex, OpenCode or any other. It is off until you turn it on,
and only a browser you paired gets in.

- **Where it listens.** On this Mac (`127.0.0.1`), and on the Mac's
  [Tailscale](https://tailscale.com) address when Tailscale runs: a phone or computer on the same
  tailnet reaches it at `http://<the Mac's Tailscale address>:24287`, or the port you chose.
  Agents' views and MCP servers' apps come from the next port, 24288 (or the one after yours),
  on the same addresses, so that they are another origin than the page; both ports are listened
  on, or neither, and one that another program holds is said in Settings. Browsers are never served
  on the local network or any other interface: without Tailscale, the requests and the device's
  token would cross it unencrypted, so only a browser on this Mac can use it then. The Tailscale
  address is what your `tailscale ip -4` says (or the Tailscale app's own program, when no
  `tailscale` is on your `PATH`), asked at most once a minute, and taken only inside
  `100.64.0.0/10`, where tailnet addresses are. Open it by the address Settings lists or the QR code
  gives, not by a name such as the one Tailscale's MagicDNS gives the Mac (`http://my-mac:24287`):
  the server answers only to its own addresses, so that no page elsewhere can reach it under a name
  of its own.
- **Who serves it.** The app while it runs, or `swarmed serve` on a machine with no window open,
  such as a Mac mini or a server: the machine has to be awake with one of them running. With
  several Swarmeds on one data directory, only the one that keeps house serves, and the others
  say so. `swarmed serve` started while the app keeps house waits, and takes over once the app
  quits. An app opened while `swarmed serve` keeps house is second: it shows notices only for
  the agents it runs itself, and no menu bar icon, until `swarmed serve` ends. See
  [Serving with no window](#serving-with-no-window).
- **Turning it on.** Settings → Remote access, or `swarmed serve`, which turns it on as it starts
  and says so. The switch lists what it opens: the addresses it listens on, with both ports, and
  that a paired device reads every conversation and answers permission requests. Below it, the
  addresses, or why there is none beyond this Mac (Tailscale not installed or not running), and
  what stands in the way, such as a port another program holds. Kept as `remote_access` in
  `settings.toml`, with the port as `remote_port`; a change applies within a few seconds. Turned
  off, in Settings or in the file, nothing serves it, the app and `swarmed serve` alike. Agents
  cannot turn it on or change its port through `configure`, not even as a proposal. Terminals
  and the task's browser have a second switch of their own, off until you turn it on:
  [Terminals and the task's browser](#terminals-and-the-tasks-browser).

### Serving with no window

`swarmed serve` serves remote access from the command line, for a machine where no app is open.
It runs in the foreground until Ctrl-C, `SIGTERM` or `SIGHUP`, so closing the terminal or the
ssh session it runs in ends it. To keep it running, start it under launchd or systemd, or in
tmux or screen. It takes no arguments: the port is `remote_port`, and whether terminals and the
task's browser are served too is `remote_shell`, which it never turns on.

```text
$ swarmed serve
Remote access was off: it is on now. Turn it off in Settings → Remote access, or with remote_access = false in settings.toml.
Serving remote access on http://127.0.0.1:24287, http://100.101.102.103:24287 (views on port 24288). Pair a browser with swarmed device pair. Ctrl-C ends it.
Terminals, Claude Code's screens, the tasks' browsers and their emulators stay on this machine. Serve them to paired browsers too in Settings → Remote access, or with remote_shell = true in settings.toml.
```

- **It turns remote access on.** If `remote_access` was off, it turns it on as it starts and
  says so, as above. It stays on after `swarmed serve` ends. Turning it off anywhere stops
  serving everywhere, `swarmed serve` included, until it is on again.
- **It is refused in an agent's shell,** as `swarmed device pair` is, so that no agent serves
  your sessions on its own. In a chat's shell it names `an agent's shell (SWARMED_BROWSER is
  set)`; in session 12's, it says:

  ```text
  only the user serves remote access, and this runs in session 12's shell (SWARMED_SESSION is set): a paired device reads every conversation and answers permission requests. Do it in Settings, or in a terminal of your own
  ```

- **Started with no terminal,** as launchd, systemd or `ssh host swarmed serve` start it, it
  takes the `PATH` of your shell, so that the agents it starts find the same programs as in a
  terminal.
- **While it keeps house, it does the house's work** as the app would, with no window: it sends
  [schedules](#schedules), looks for [watches](#watches), follows
  [pull requests](#pull-requests) and sends their news, puts [finished tasks](#finished-tasks)
  away and removes them, keeps the agents
  [up to date](coding-agents.md#kept-up-to-date), stops browsers and devices that sat unused, and
  goes on with sessions when a usage limit resets. It shows no notification and no menu bar icon.
  Agents it starts
  reach other sessions and start tasks through Swarmed's tools, as in the app, but for an
  [interactive helper](coding-agents.md#interactive-helpers-tools-claude-code-has-only-on-its-own-screen),
  which needs a terminal you watch in the app's window, and is refused.
- **Ending it,** with Ctrl-C, `SIGTERM` or by closing its terminal, stops every stack, browser
  and device if it kept house, as quitting the app does; otherwise only what it started. It
  says `Ending: stopping what this Swarmed runs. A second Ctrl-C ends it at once.` A second
  Ctrl-C, or another signal, while it does so ends it at once, with exit code 1:
  `Ended at once, without waiting: a stack, browser or device being stopped may still run.`

**It says how it stands,** looking every two seconds, and prints its lines again each time they
change. Nothing is printed until the server has tried to listen, as just after it takes the
house over. `swarmed device pair` pairs a browser with it, as with the app.

| When | It prints |
| --- | --- |
| It listens | `Serving remote access on <addresses> (views on port <port>). Pair a browser with swarmed device pair. Ctrl-C ends it.`, without the views part when `remote_port` is `65535`, which has no port after it, then one of the next two |
| It listens, with `remote_shell` off | `Terminals, Claude Code's screens, the tasks' browsers and their emulators stay on this machine. Serve them to paired browsers too in Settings → Remote access, or with remote_shell = true in settings.toml.` |
| It listens, with `remote_shell` on | `Terminals, Claude Code's screens, the tasks' browsers and their emulators are served to paired browsers too: a paired device can type into a shell here. Turn that off in Settings → Remote access, or with remote_shell = false in settings.toml.` |
| It could not listen | `Remote access is on, but nothing is served: listening is tried again every few seconds.`, then why, such as `Remote access could not listen on 127.0.0.1:24287: Address already in use (os error 48)` when another program holds the port |
| Another Swarmed keeps house | `Another Swarmed keeps house on this data and serves in this one's place; this one takes over once it quits.` |
| Remote access is off | `Remote access is off: serving nothing until it is on again.` |

Anything else that stands in the way, such as Tailscale not running, follows on a line of its
own, as Settings says it.

**Its page is built into the command.** The `swarmed` that Swarmed's release installs, with the
install script or Homebrew, carries the window's files it serves. `cargo install swarmed` builds
the command without them, and its `swarmed serve` ends at once, before it turns anything on:

```text
This swarmed was built without the window's files (ui/dist), as cargo install builds it: install Swarmed's release, or build it from the repository after pnpm build.
```

### Pairing a device

**Pair a device** in Settings → Remote access, or `swarmed device pair`, makes a one-time code:
eight letters and digits, valid for five minutes, used once. With Tailscale, it comes with an
address and its QR code: open it on the phone, by its camera, and the code is filled in. The code is
in the part of the address after `#`, which a browser never sends, so it is in no request. Without
Tailscale, type the code into a browser on this Mac, at the address Settings lists.

`swarmed device pair` prints what stands in the way after the code. While remote access is off,
or while it is on but neither the app nor `swarmed serve` runs to serve it, that is one of these:

```text
Remote access is off: turn it on in Settings, or run swarmed serve, before the code is used. It will listen on http://127.0.0.1:24287
No Swarmed is open to serve remote access: open the app, or run swarmed serve, before the code is used. It will listen on http://127.0.0.1:24287
```

The browser asks for the code and a name for the device, such as "Phone", to know it by in Settings.
Once paired, it keeps the device's token in its own storage for that address, and sends it with
every request, never as a cookie. A code typed wrong counts against every code waiting: after ten
wrong tries in all, they pair nothing, and you make a new one.

### What a paired device can do

The same window, in the browser, for what you do while away, or on a narrow screen
[screens made for a phone](#on-a-phone):

- the sidebar, and every conversation as it goes;
- sending, and the queue of a session at work;
- permission requests and questions, answered there;
- stopping a turn;
- starting a task, a session or a chat;
- changing a session's model and its [supervision](coding-agents.md#supervision), but for a mode in
  which its agent asks nothing: that is [chosen on the Mac alone](#what-stays-on-the-mac);
- finding a repository, a task or a session by name, and a session by what was said in it;
- reading what a task changed, in the Changes tab of its panel or, on a phone, beside its
  conversation: the whole task's changes or [one turn's](#what-a-turn-changed), a group's task's by
  repository, each file with its diff.
  Comments on lines, in as many files as you like, go to the agent as one message, or wait in the
  queue while it works. For a group's whole task, those in one repository go as one message, with
  the repository's folder in front of each path. If the link breaks as you send them they come back,
  and the line that counts them says "maybe sent already" where the Mac may have them: look in the
  conversation before you send them again. A diff longer than about 400 KB is cut there, as it is in
  the window, and the tab says so. A changed image or page is shown as its diff alone, and a file
  git ignores is left out, but for what a diff still says of it from before it was ignored: a
  comment there goes without the line's text. Nothing in the worktree can be changed from there;
- tidying that can be undone: snoozing, pinning, renaming, closing and reopening a session, and
  [putting a task away](#finished-tasks) and bringing it back, from the task's panel or, on a phone,
  from the sheet of one of its sessions. Closing and putting away ask first where they would stop an
  agent at work, or what one left running in the background. The [phone's own screens](#on-a-phone)
  always ask; the full window puts a task away at once where nothing goes on in it, on a phone too.
  Deleting a session, removing a task, and pinning a task or a repository are
  [done on the Mac](#what-stays-on-the-mac);
- agents' HTML views and MCP servers' apps, each in a sandboxed frame from the views port, an
  origin of its own, under the same policy as in the window; an app's tool calls go through the
  session's agent, as they do from the window, and a permission request one brings is answered
  there too. Not every browser can keep them off the network. Swarmed checks that as the page loads:
  in Chrome they show by themselves, while Firefox, Safari and an older Chrome say in their place
  that they cannot, and load each once you press **Show**. That holds until you load the page again
  ([why](../SECURITY.md#remote-access));
- the images pasted into a conversation and those tools returned, and pasting images into a
  message, kept on the Mac in the session's folder: about 6 MB of images a message (8 MB as
  sent, in base64). The [phone's own screens](#on-a-phone) add photos too, made smaller to fit;
- with [Terminals and the task's browser](#terminals-and-the-tasks-browser) on, the session's
  terminal, Claude Code's screens, interactive helpers' terminals, the task's browser and its
  Android emulator, as in the window.

### On a phone

A narrow paired browser shows screens made for a phone in place of the window: one at most 640 px
wide, or any phone, however it is held. They come with the page, and nothing is installed.

- **Waiting** is where they open: a card for each session that needs an answer, then those that
  stopped with an error, then the replies you have not read. The number on its tab says how many
  need an answer. Snoozed sessions are left out until they wake.
  - **A card** shows what the agent asks, and takes the answer: a permission, its questions, or a
    new site for the task's browser. A plan is read and approved in its conversation, where the card
    leads, and an interactive helper is answered in its terminal. A card of a session that failed
    says how it stopped. Press a card's title to open the conversation.
  - **Nothing on the list moves by itself while it is open.** A card that was answered keeps its
    place, says that it no longer waits, and shows there what the session asks next. What else
    begins to wait joins at the end, under **New**, and **1 new** at the top puts the list in order.
    It is in order again, without what is answered, as you come back to the tab or to the page.
- **Tasks** lists what the sidebar does, in the same order: chats, repositories and groups, their
  tasks, and each task's sessions under the one they work for, with the snoozed ones, the closed
  ones and the finished tasks folded under them. Under a session's name it says in words what it
  does, waits for or left running. Press a name to fold what is under it, or a session to open it.
  The plus at the end of an open task's row leads to **New**, for another session in it.
- **New** starts a task, a chat or a session. Write what it is to do, choose where, and press the
  button at the foot, which says what it starts.
  - **Where** is no repository, for a chat, or a repository or a group, for a task. For a session in
    a task that is there, come by the plus on its row in **Tasks**; the cross beside its name leads
    out of it again. Which agent it runs on has a row of its own once you have more than one. An
    agent that is not installed on the Mac says so there and in the list you choose it from.
  - **The line over the button** says all that is chosen besides, and what a role brings where you
    left something open. Press it to choose the model, the effort, the permissions and the role,
    and for a task in a repository its branch, environment and account.
  - **What you typed stays** while you look at another tab, and goes along when you choose another
    place. The list of places marks those that hold words.
  - **You need not wait for it.** The conversation opens by itself only while New still shows that
    place. Otherwise a small mark moves on the tab until it is there, and New then says what
    started, with **Open** beside it.
  - **In the full window alone** are fast mode, several agents at once, Send later, saved prompts,
    and the lists that `/`, `@` and `#` bring up.
- **Search** finds repositories, tasks and sessions by name, as ⌘K does in the window: by a title, a
  branch, or the number of a pull request or an issue. Under those it lists the sessions in which
  your words were said, just as you typed them, the latest first. Closed sessions are among both.
  - **Press a result** to open it. A closed session says so, and is reopened first. A repository, or
    a task with no session open, leads to **New** for it; a task that was put away is brought back
    first.
  - **What was found stays** while a conversation is open over it and while you look at another tab.
    As you type on, the results change in one step, once the new ones are there.
- **To tidy a session**, press it long, in **Tasks**, in **Search** or on its card in **Waiting**,
  or press the three dots at the top of its conversation. A sheet comes up from the bottom:
  - **Pin**, **Snooze** and **Rename**, as in the window. A name half typed is dropped as you close
    the sheet; one that could not be saved is there again as you open it.
  - **Close session**, which always asks first and says what it stops. **Delete** is not there: that
    is [done on the Mac](#what-stays-on-the-mac).
  - **Put this task away**, which always asks first too, or **Bring this task back** once it is
    [finished](#finished-tasks). A chat has neither.

  What cannot be done just then is off, and says why: a pinned session is not closed, for one.
- **To bring back what you put aside**, unfold it under its task or repository: press a closed
  session for **Reopen**, or **Bring back** at the end of a finished task's row.
- **A conversation** fills the screen and follows as it goes. What the agent asks, a permission or
  a question, stands above the message box, with a way to the others when several wait. In its first
  moment it takes no press, so that one meant for something else never answers it. While another
  session waits, a line above names it and leads straight to its conversation. Where the
  conversation says that the task's pull request merged, it offers to put the task away, and asks
  first.
- **A view of the agent's, or an MCP server's app,** stands in the conversation at one height. Press
  **Full screen** at its top to use it over the whole screen: what does not fit scrolls there. The
  arrow at the top, or Back, puts it back where it was, with all you did in it still there. While it
  is open the conversation stays where you left it, and what arrives counts as unread. When the
  agent needs you, the end of the line at the top says so and leads there. If one could not be
  loaded, as when the Mac was lost just then, its place says that it did not load. Press **Load
  again**, or wait: it is loaded again by itself once the Mac answers.
- **The message box** sends, and queues while the agent works, with Stop beside it. **Take back**
  moves a waiting message into the box again, to be changed or dropped; **Stop and send** does not
  let it wait. Enter makes a new line; only the button sends.
- **To add photos**, press the plus beside the message box, then **Gallery** for one or several, or
  **Camera** to take one now. A picture you copied can be pasted into the box as well, and goes as
  it is.
  - **They are made smaller on the phone** before anything is sent: the more a message has, the
    smaller each of them, so that a dozen fit and up to about twenty can. The line under them says
    how much of the about 6 MB they take. A photo that would have to be too small to be read is not
    added, and Swarmed says so.
  - **Only the picture is sent**, as a JPEG. Where, when and with what it was taken stays on the
    phone. The Mac keeps it in the session's folder, as it does a pasted image.
  - **Send is off until all are ready.** The cross on a photo takes it off, ready or not. You can go
    to another session meanwhile: the photos stay with the message you picked them for.
  - **A photo your browser cannot open is not added**, and Swarmed says so. For most browsers that
    is one in HEIC, the format of an iPhone's camera.
  - **Android may end the browser while its camera is open**, to free memory. What you had not sent
    is lost then: your words, the photos in the box and the new picture. A picture taken with the
    phone's own camera app first, and then picked from the gallery, is safe. In [the phone
    app](#what-you-typed-and-did-not-send) your words stay, and only the photos are lost.
  - **If the plus opens nothing any more** after you went back from the gallery or the camera with
    nothing picked, that is Chrome on Android (seen in version 149), which then opens neither again in
    that tab, not even once it is reloaded. Send what is in the box, which still works, and open
    Swarmed in a new tab.
- **Changes**, beside the conversation under its name, lists the files the whole task or one turn
  changed. What the agent asks stays in sight there too, and a reply that comes meanwhile counts as
  unread until you are back at the conversation. A chat has no such tab.
  - **Press a file** to read its diff over the whole screen. A long line goes sideways in its place,
    with its number still at the edge. If the file changes while you read, the diff stays as it is,
    and **Changed since. Show it now** brings the newer one.
  - **Press a line** to comment on it. The line is named over the field, and **Line before** and
    **Line after** go to the one beside it, until you have written something. **Done** closes the
    comment, which is kept from its first letter.
  - **Send to the agent**, at the foot, sends all your comments as one message and shows the
    conversation. The number beside it opens them all, to go to one or to clear them.
  - **In a group's task** you choose the repository, and the comments in each are sent as a message
    of their own. The number on the tab counts all of them, and the foot names those it does not
    send.
  - **While a file is open**, **Needs you** in its corner says that the agent asks something, and
    leads there.
- **Back**, the browser's or the phone's own, closes what is on top: a sheet or a dialog, then the
  comment you are writing, the file it is in, and the conversation, whichever others you went on to
  from it. Going from one tab to another is not a step it takes back: from any tab it leaves the
  page.

**When the Mac cannot be reached**, a line at the top says so and why: "The phone is offline.", or
"No answer from the Mac since 14:02.", as when the Mac sleeps, Swarmed is closed there or Tailscale
is off. The link is looked at as soon as you take the phone out again or its network changes; a Mac
that goes silent while you read is noticed within a minute. Swarmed then tries by itself until the
Mac answers, and **Try again** beside the line tries at once.

- **What you have on screen stays**, and so does what you write: you can go on typing, in the
  message box, in New, in an answer of your own and in a comment on a line. What needs the Mac
  cannot be pressed meanwhile: Allow and the other answers, Send, Stop, the queue's buttons, the
  button that starts something. Nothing you pressed before is sent later.
- **Once the Mac answers**, what happened meanwhile is read first, then the buttons are back. The
  line says "The Mac answers again." and keeps its room until you go to another screen, so that
  Allow does not move under your thumb.
- **An answer from the Mac can get lost with the link**, when it may have taken what you pressed.
  The phone then asks the Mac what came of it, for about a minute, and sends nothing a second time.
  The time it is locked does not count: it goes on asking once you are back.
  The button of a request says "Checking…" meanwhile, and takes no second press. Then the request is
  answered, or it says "Not sent: the Mac did not get this." and can be pressed once more. No other
  button moves as you press one, nor as its words change.
- **A message comes back into the box at once**, with "Finding out whether the Mac got this…" over
  it. If the Mac has it, it leaves the box again. If not, that is said, and you can send it.
- **For a start, New says "Finding out whether the Mac started this…"** and asks until it knows, or
  until you empty the box. Then it says "The Mac started it.", with **Open**, or "The Mac did not
  get this, so nothing was started.", with **Start it again**. The words for another session in a
  task then wait in that session's message box, for you to send. If the link goes while the Mac
  still thinks of a name for the task, nothing is started, and your words stay.
- **Sometimes the Mac cannot say it either**, as when Swarmed was started again there. A request or
  a message then says "The Mac did not say whether it got this.", as it does after that minute,
  until the session was read again. New looks in Tasks for what it started: if it is not there, it
  says "It is not in Tasks so far, and may still come.", with **Start it again**. For a task it
  offers that only half a minute after the start went out, as the Mac fetches the repository before
  it lists the task.
- **After about ten minutes the Mac may only know that it got it**, and no longer whether it did or
  refused it. That is said then, and Swarmed looks at what is there: a message in the conversation
  and among those that wait, a start in Tasks, and whether a request still waits. What is there is
  taken for done; what is not can be pressed again, with your words still in the box: a task after
  another half a minute, as it may still be on its way.
- **A search waits**, says so, and is asked by itself once the Mac answers. What was found before
  stays; a closed session among it can be reopened once the Mac is back.

What the phone screens do not have yet is in the full window, at any width: **Open the full
window**, under the three dots at the top of a list, shows it, and **Phone screens**, at the foot of
its sidebar, leads back. The browser keeps that choice until you change it.

### What stays on the Mac

What cannot be undone stays there: deleting a session, whose conversation is gone for good, and
removing a task, with its worktree. Closing a session and putting a task away delete neither, so a
paired device can do those. A task or a repository is pinned and unpinned on the Mac too, and a
session from either.

A mode in which an agent asks nothing is chosen there alone, whichever way
[Terminals and the task's browser](#terminals-and-the-tasks-browser) is: Bypass on every agent, and
Auto on OpenCode, Grok Build, Antigravity and an agent you set up by hand
([Supervision](coding-agents.md#supervision)). A paired device can neither start a session in one nor
put one in it, nor accept a schedule or a watch an agent proposes whose sessions would start in one:
that proposal waits for you on the Mac. If your `default_supervision` is one for the agent you pick,
what you start from a device starts in Ask, as the page shows before you start it, and a plan you
approve there goes on in Ask. A session you set to one on the Mac stays in it, named "Never ask (set
only on the Mac)" or "Auto mode (set only on the Mac)" in a paired browser's full window. You can
have it ask from there, but not put it back. What this does not keep anyone from is in
[SECURITY.md](../SECURITY.md#remote-access).

What would show the Mac's screen, run a program there, or hand on something only you see on the Mac
stays there too: opening a view, an image or a changed file on the Mac, installing a browser for the
tasks and bringing a task's Chrome window forward, and changing Settings, the sites agents may open
and the devices the tasks are given among them. Of the task panel, the changes are read from a
paired device, and the rest stays: browsing the files, comparing and previewing a changed one, who
wrote each line, committing, pushing, the pull request, and what runs in the background. So do
terminals and Claude Code's screens, interactive helpers' terminals, and the task's browser and
devices, unless [Terminals and the task's browser](#terminals-and-the-tasks-browser) is on.
In the paired browser, each says so in its place, at its size, such as "The terminal is in
Swarmed on the Mac."; a button for one is greyed out, never hidden, and says "Only on the Mac
itself" under the pointer, and anything asked of the Mac all the same is answered "This is done
only on the Mac itself." A repository's environments come with their variables' names alone,
never their values.

What you ran in a session's terminal since the agent's last turn goes with your next message,
or with the one after it if that is a command Claude Code carries out itself, such as `/compact`.
It is part of the conversation from then on: a paired device reads it there, whichever way the
switch below is.

### After Swarmed is updated

A page left open in a paired browser goes on with the window it was loaded with. Once the Mac
serves a newer one, as after an update, the page loads itself again as soon as it reaches the Mac,
and opens the sessions that were on screen. While something you typed or chose there is not sent,
in any session, it waits and says where: "Swarmed was updated. This page loads again by itself
once what you typed in “Fix the login” and “Tidy the docs” is sent or cleared. Reloading now loses
it." It names two sessions, tasks or repositories at most, and counts the others. What is not sent
is a message, an answer half given, a waiting message you opened and changed, a comment on a line,
if only its first letter, a task not started yet, a session's new title, and the like. The edit of
a waiting message stays while its message still waits: once the message is sent, the edit goes.
**Reload** beside the line loads the page at once, and loses what is not sent. The page never loads
itself while the Mac cannot be reached: it waits until it can. Nor does it while you choose a photo
or take one, so that the photo still finds its message. A part of the window that could not
be loaded, such as the terminal once its file is gone from the updated Mac, says so in its place
and offers **Reload** too. Where only the link was lost, **Try again** beside it is enough, and the
part also tries once by itself as soon as the Mac can be reached.

To open the same sessions again, the page keeps their ids, and nothing else of them, in the tab's
own storage while it loads, and with them which tab of the [phone screens](#on-a-phone) was open.

### Terminals and the task's browser

Settings → Remote access has a second switch, **Terminals and the task's browser**, off until
you turn it on, and greyed out while remote access is off. With both on, a paired browser uses
them as you do in the window:

- **A session's terminal,** a shell running as you on this Mac, and **Claude Code opened in a
  terminal**: what they print, and typing into them.
- **Claude Code's screens,** such as `/usage`, whole, in the conversation and as they are shown,
  rather than by their command and title alone; and **interactive helpers' terminals**, to
  watch and answer. `swarmed serve` starts no interactive helper: one the app's window started
  is shown.
- **The task's browser,** started and stopped, with what you are signed in to there: its tabs,
  its address bar, its console and its dialogs, and picking an element in it.
- **The task's devices,** started and stopped, and the Android emulator drawn in the
  [Device pane](#the-device-pane). An iOS Simulator, or an emulator with
  `android_display = "window"`, opens its window on the Mac's screen, and is seen only there.

It is kept as `remote_shell` in `settings.toml`. `swarmed serve` has no flag for it, and says
which way it is (see [Serving with no window](#serving-with-no-window)). A change applies within
a few seconds: a paired browser draws again what is now served, keeping what you were typing,
and turned off, the terminals and the browser are refused from then on. Agents cannot turn it
on, not even as a proposal. A paired device then types into a shell as you, and a stolen token
is that shell and a Chrome with your sign-ins: turn it on only for devices you would hand this
Mac unlocked, and revoke a lost one at once ([SECURITY.md](../SECURITY.md)).

**Shown on two devices at once,** a terminal, a task's browser and its emulator are each one:
the window on the Mac and a paired browser type into the same shell and drive the same Chrome.
Their size is the one the last device to show or size them asked for, so a terminal that takes
the keyboard sends its size again. A pane one device stops showing stays shown on another that
still shows it. The browser's and the emulator's pictures go only to a device that shows that
pane, so a phone that only reads a conversation is sent none; on a slow link they are skipped
rather than hold up the conversation, and a newer one follows. What a device showed is hidden
once it goes (its tab closed, its link dropped, or it was revoked) and when the switch is turned
off, so that nothing is drawn for a device no longer there.

### Revoking a device

Settings → Remote access lists the paired devices, each with when it was paired and last seen (to
the minute), and **Revoke** beside it; `swarmed device list` and `swarmed device revoke ID` do the
same. A revoked device is refused from its next request, the views and apps it was shown are no
longer served, and an open browser goes back to asking for a code. Its open connection ends at
once when you revoke it in Settings, and within 15 seconds with `swarmed device revoke`. Turning
remote access off stops the server; paired devices stay paired, and reach it again once it is on.

Paired browsers are kept in `swarmed.db` by a hash of their tokens alone, never a token, and so are
the codes waiting. The server logs nothing of what passes through it, and no token.
[SECURITY.md](../SECURITY.md) says what is exposed and to whom.

## The phone app (not released)

A phone app that reaches Swarmed from any network, without Tailscale, is being built. It is not
released and not supported. **So far it pairs with one Mac or [several](#several-hosts), connects to
the one you choose and shows its [phone screens](#on-a-phone)**, [without all of what they have in a
browser](#in-the-app). While it is closed or locked it can [tell you that sessions
wait](#notices-on-a-locked-phone). There is no download of it, only its source, to [build
yourself](../phone/README.md). What is in every release is the Mac's side: its way in, off and shown
nowhere until it is turned on by hand, and pairing a phone, in Settings or with a command. What the
way in connects to and listens on, what others can see, what a paired phone can do, and what the app
keeps and sends, is in [SECURITY.md](../SECURITY.md#the-phone-app-not-released).

### Turning it on

It is off by default, and Settings shows nothing of it: a switch for an app that is not out would
lead nowhere. So **the first time you turn it on by hand,** in one of two ways:

- Write `remote_phone = true` into `settings.toml`, in the [data directory](#where-things-are),
  above the first line that begins with a square bracket. A Swarmed that is open notices it within a
  few seconds.
- Or run [the command that pairs a phone](#pairing-a-phone-app), which sets it too.

**From then on Settings → Remote access has two parts,** as tabs across its top: **General**, with
all there is for browsers, and **Phone app**, for as long as that is on or a phone is paired. Under
Phone app are:

| Row | What it is for |
| --- | --- |
| Phone app | the switch, with all it opens listed beside it. It can be turned on only while remote access is on, and off at any time |
| How phones reach this Mac | the relay they reach it by, or since when none can and why. Under it [the relays](#the-relays) they look for it at, with a mark at the one in use |
| Pair the phone app | [pairing one](#pairing-a-phone-app), while remote access and the phone app are on |
| Notices on a locked phone | [tells a paired phone that sessions wait for you](#notices-on-a-locked-phone), also while its app is closed or locked, once they are turned on in the app too. It can be turned on only while remote access and the phone app are on, and off at any time |
| Notices also while you use this Mac | sends them [while you are at this Mac](#while-you-use-this-mac) too, instead of once you have left it. It can be turned on and off at any time, and counts while the notices are on |
| Keep this Mac awake for the phone app | [keeps it from going to sleep by itself](#keeping-this-mac-awake), so that a phone reaches it. It can be turned on only while remote access and the phone app are on, and off at any time |
| Paired phones | the phones, how each is connected, [whether its app or Swarmed has to be updated](#whether-a-phone-app-and-swarmed-fit), whether it gets [notices](#notices-on-a-locked-phone), and Revoke. The browsers stay under General, as Paired browsers |

The button that pairs a browser, under General, is called **Pair a browser** then, instead of **Pair
a device**. Once the phone app is off and no phone is paired, all of this is gone again when you
close Settings.

The setting is `remote_phone`. Swarmed does not write it into the file while it is off. It counts
only while [remote access](#remote-access) is on (`remote_access`). While `settings.toml` cannot be
read, it counts as off.

On is not yet open: Swarmed opens the way in only while a phone is paired too, or is being paired
and for two minutes after that, and only in the Swarmed that keeps house, the app or
`swarmed serve`. Turned off again, everything closes within a few seconds: every phone is cut off,
and stays paired. While it is on, `swarmed serve` also says how phones reach this Mac, or why none
can.

Agents cannot turn it on: `configure` refuses it, and does not propose it either.

**It needs a relay,** a server on the internet that passes on what it cannot read. Every connection
begins at one, and goes on directly where the network allows it. While no relay answers, no phone
gets in, not even at home on the same network. A phone that is already connected directly stays
connected when the relay goes away, but cannot connect anew until one answers. Swarmed tries again
by itself. Which relays these are is [yours to choose](#the-relays).

**macOS may ask** whether Swarmed may reach devices on your local network, the first time it
connects directly to a phone there. The same question comes when something you run in Swarmed
reaches such a device, such as an agent, a task's browser or a development server, since macOS holds
the app responsible for it. `swarmed serve` run from a terminal is not asked. Refused, the direct
way is blocked, and everything goes through the relay, at home too. Swarmed is signed ad hoc, so
macOS may ask again after an update.

### Pairing a phone app

In Settings, or with a command, as where no window is open. Both show a code for the phone to scan,
then ask you to compare a number, and pair the phone only on your yes. What to do on the phone
meanwhile is under [In the app](#in-the-app).

**In Settings:** press **Pair the phone app** in Settings → Remote access → Phone app. It is there
once the phone app is [turned on](#turning-it-on).

1. **It shows the code** once a relay answers, as a QR code and as text, with how long it is still
   good for. The code can be used once, within five minutes and only while the dialog is open. It is
   for your own phone alone: show it to nobody.
2. **It asks you to compare a number** once a phone has used the code. Within five minutes, look at
   your phone, and press **Pair** only if the same number is on it right now. If your phone shows
   another number, or none, somebody else has used the code: press **Refuse**. Both buttons are
   there only while a number is shown, and take no press in their first moment, which may have been
   meant for something else.
3. **It says that the phone is paired.** From then on the phone is under Paired phones.

While no phone can reach this Mac, the dialog says why, and goes on by itself once one can. A
pairing that ended without a phone says why too, and **New code** starts another.

Closing the dialog ends the pairing, and so do closing the window, quitting Swarmed, starting
another pairing and [naming other relays](#what-a-change-does): the code pairs nobody any more.

**With the command:**

```sh
swarmed device pair --app
```

Run it in a terminal of your own, on the Mac. It is refused in an agent's shell, and where there is
no terminal to ask you in. While the app is not released, no help text names `--app`; without it,
the command [pairs a browser](#pairing-a-device).

1. **It turns `remote_phone` on** if it is off, says so, and leaves it on. It does not turn remote
   access on.
2. **It says what stands in the way** and waits, so there is no need to start it again: remote
   access is off, no Swarmed is open to answer the phone, or no relay answers.
3. **It shows the code** once a relay answers, as a QR code and as text. In a window too narrow for
   the QR code it shows the text alone. The code can be used once, within five minutes and only
   while the command runs. It is for your own phone alone: show it to nobody.
4. **It asks you to compare a number** once a phone has used the code. Within five minutes, look at
   your phone, and type yes only if the same number is on it right now. If your phone shows another
   number, or none, somebody else has used the code: answer no. Enter alone is a no. If phones are
   not answered any more at that moment, as with remote access turned off, a yes does not count: the
   command says what stands in the way, and asks again once that is cleared.

```text
A phone asks to be paired. Its number is 0482.
It calls itself: Pixel 9
Anyone can choose that name, so go by the number alone. It has to be on your own phone right now.
If your phone shows another number, or none, answer no: then somebody else has used the code.
Is 0482 on your phone? Type yes and press Enter within 5 minutes. Enter alone, or anything else, is a no. [y/N]
```

After a yes it prints the phone's number on the list of paired devices, and how to revoke it. Every
other end pairs nobody and says why, with exit code 1:

| What ended it | What to do |
| --- | --- |
| You said no | the code is used up: run the command again for a new one |
| No phone used the code in time, or nobody said yes in time | run it again. A yes that comes after that does not count, and the command says so |
| This Mac slept, or the command was paused, for about half a minute or longer | run it again: the code pairs nobody any more |
| Another pairing was started, in Settings or in another terminal | go on there: only the newest code counts |
| The list of relays was [changed](#what-a-change-does) | run it again: the code names the old ones |
| Ctrl-C, or closing the terminal | nothing: the code pairs nobody any more |

**A phone that is paired already** only takes over the relays the code names. Nothing is asked then,
and the code goes on waiting: close the dialog, or press Ctrl-C.

**A phone you lost:** **Revoke** in Settings → Remote access → Phone app, or `swarmed device revoke
ID`. It gets into nothing here from then on. The app deletes what it holds of this Mac as it hears
of that: at once if it is connected, otherwise by [a last
message](#the-last-message-to-a-phone-you-revoke) if it gets notices of this Mac, or when it next
gets through to this Mac. It may never hear of it. An app that shows another host is not connected
to this one.

**A phone you no longer use** can go the same way, or [unpair on the
phone](#unpairing-on-the-phone): then it takes itself off the list here.

**In the list,** once a phone app is paired, `swarmed device list` says of each device whether it is a
browser or a phone app. Settings has the phones in a list of their own, **Paired phones**. For a phone
app that is connected both say how, "Connected directly" or "Connected through a relay", in place of
when it was last seen. Once it has connected, they name the version of its app too, and say
[whether it or Swarmed has to be updated](#whether-a-phone-app-and-swarmed-fit).

What the number protects you from, who can do what with a code, and what is kept of a pairing, is in
[SECURITY.md](../SECURITY.md#the-phone-app-not-released).

### Whether a phone app and Swarmed fit

The phone app and Swarmed are updated each on its own, so one of them can be too old for the other.
As they connect, each tells the other its version and which numbers of the phone app's protocol it
speaks. They can talk while they have a number in common. A change that would break one of them gets
a new number, and both keep speaking the one before it until the next such change, so that there is
time to update. Only a number with a security hole goes at once.

Settings → Remote access → Phone app, under **Paired phones**, and `swarmed device list` say it of
each phone app that has connected at least once, also of one that was turned away for its version.
The command prints the whole sentence in the phone's line. In Settings a few words stand there,
right after the version, and the sentence stands below the list, after the phone's name:

| In the phone's line in Settings | The sentence | What to do |
| --- | --- | --- |
| nothing after the version | none | nothing: the two fit |
| Update in time | "Works now, but will stop working with a later update of Swarmed. Install a newer phone app on it in time." | [build a newer app](../phone/README.md#build-it-and-install-it) and install it over the old one. The phone stays paired |
| Too old | "Too old for this Swarmed, so it cannot connect. Install a newer phone app on it." | the same, now: the phone gets in again once its app is newer |
| Update Swarmed in time | "Works now, but a later phone app will not work with this Swarmed. Update Swarmed here in time." | update the Swarmed that says it before you put a newer app on the phone. On a Mac, [Install](../README.md#install) says how. On another server that runs `swarmed serve`, [build it from the repository](development/commands.md#building-from-source) after `pnpm build`: what `cargo install swarmed` builds [has no page to serve](#serving-with-no-window) |
| Swarmed too old | "Newer than this Swarmed, so it cannot connect. Update Swarmed here." | the same, now: the phone gets in again once Swarmed is newer |

**"As of its last connection."** stands after the sentence while the phone is not connected. For one
that cannot connect it is **"As of its last try to connect."** The app may be another by now, and
Swarmed learns that only as the phone connects again. After an update of Swarmed itself it is right
at once: Swarmed compares the numbers anew each time you look.

**The two versions alone do not tell.** They are often different without anything being wrong, and
then nothing is said. A phone app that has not connected since it was paired, or not since this
Swarmed can tell, has no version there. For an app that named none, `swarmed device list` says
"no version".

**In a script:** `swarmed device list` puts the version, then what has to be updated, and then how
its [notices](#notices-on-a-locked-phone) stand, at the end of a phone app's line, each after a tab.
What there is nothing to say of is left out. A browser's line has none of the three.

**The app says the same of each host,** in its [list of hosts](#several-hosts) and in shorter words,
or names the version of its Swarmed where neither has to be updated. For the host that is shown it
goes by the link it has now. For any other it goes by what that host said when it was last reached,
and claims no more than that. The three dots beside a host lead to the reason, both versions and how
to update. What each text means is in
[the app's own page](../phone/README.md#when-you-need-a-newer-app).

What Swarmed keeps for this, and what the app does, is in
[SECURITY.md](../SECURITY.md#the-phone-app-not-released).

### In the app

1. **Press Scan a code, or Paste a code.** If the app has a host already, **Pair with another host**
   leads there, at the end of its [list of hosts](#several-hosts). Google Play services does the
   scanning, and downloads its scanner first if the phone does not have it. Without Play services,
   copy the code as text, get it to the phone and paste it. What Google learns from a scan, and that
   pasting tells it nothing, is in [SECURITY.md](../SECURITY.md#the-phone-app-not-released).
2. **Compare the number** in the app with the one on this Mac, and answer on the Mac. If the Mac
   shows none, press **Stop** in the app: then the phone called another host.
3. **Give the Mac a name and a colour,** by which you tell it from [others](#several-hosts). The app
   proposes both.

After that the app connects to that Mac, says whether it is directly or through a relay, and shows
the Mac's screens as soon as they are there.

**It is connected while you have it open in front of you.** A few seconds after you leave it the
connection ends, as Android would cut it off soon anyway. Once you are back, and past [the app's
lock](#the-apps-lock) if it asks, the app connects anew at once. It also tries at once when the
phone gets a network or goes to another one. What agents do goes on without it, since they run on
the Mac. The app does not end a pairing while you look at another app, and asks for the Mac's answer
at once when you are back.

**What it shows are the phone screens** of the Swarmed on that Mac, the same as
[in a narrow browser](#on-a-phone), at any width. They come from the Mac and stay on the phone.
After an update of Swarmed on the Mac the app fetches the new ones, and changes to them by itself
as [a browser does](#after-swarmed-is-updated). But it waits only for what you typed on the screen
in front of you, and for what is not kept: [the rest of it](#what-you-typed-and-did-not-send) is
there again afterwards. The line at the top says what **Reload** would lose: "Reloading now keeps
it.", "Reloading now loses the photos." or "Reloading now loses it." What is different in the app:

- **Agents' views and MCP servers' apps show by themselves where Android's WebView keeps them off
  the network.** The page finds that out each time it is loaded. WebView is meant to do so from
  version 152 on, which the app asks for. Where it does not, each says so in its place and waits for
  **Show**. An MCP server's app that names addresses lists them first and waits for **Show** in
  any case, as in the window. Your yes holds until the app is started again at most. With a phone
  app from before it showed them, their place says that it needs a newer one.
- **The app has [a lock of its own](#the-apps-lock),** which asks for your fingerprint, your face or
  the phone's PIN before it opens.
- **There is no full window.** What the phone screens do not have is on the Mac.
- **The line about a lost connection says more,** and has a second button, **Phone app**:
  [what it says](#when-the-mac-is-not-there).

**To speak instead of typing, use your keyboard's own voice input,** such as the microphone key of
Google's keyboard. It writes into the message box as your typing does. The app has no microphone
button and may not use the microphone: Swarmed's own [voice input](#voice-input) is part of the
Mac's app. Where the keyboard sends what it hears is for its settings to say.

#### The app's lock

**Before the app opens, Android asks who you are,** by your fingerprint, your face, or the phone's
PIN, pattern or password. Until then the app says "Swarmed is locked", shows nothing of your hosts
on its screen and connects to none, but to tell one [where its notices go
now](#when-google-gives-the-phone-another-address). [Notices](#notices-on-a-locked-phone) come all
the same, if you turned them on, and can name a host and its sessions. The lock is for the whole
app, and is on unless you turn it off.

| When | What the app does |
| --- | --- |
| You open it within five minutes of unlocking the phone | it opens |
| You open it later than that | it asks |
| You come back to it within five minutes | it is as you left it. If Android ended it meanwhile, the first two lines count |
| You come back later than that | it asks, unless you unlocked the phone within the last five minutes. Then it is as you left it, with what you typed |
| You stay in it, also beside another app on a split screen | it never asks, however long that is |
| You take your time in Android's photo picker | the same as long as the picker lies over the app, which is still in front then. If you go to the home screen from there, you have left the app |
| You come back from the phone's camera app or the scanner after more than five minutes | it asks, and goes on with the picture or the code after that |
| You open it for the first time, or for the first time since the phone's screen lock was taken away and set again | it asks that one time. After that the lines above count, also if you left without answering |

- **After unlocking the phone by your face it may ask all the same:** Android takes the face unlock
  of many phones for a weaker one, and does not count it here. In the dialog your face is enough.
- **If you close the dialog,** the app stays locked. **Unlock** brings the dialog back. By itself it
  comes once each time you come to the app. If Android could not ask, the app says why, where Android
  gave a reason, and **Unlock** tries again.
- **To turn the lock off,** press **App lock** in [the list of hosts](#several-hosts), below the
  hosts. Android asks once more, and without your proof the lock stays on. If it says "Android could
  not ask, so the lock stays on. Press it to try again.", nothing has changed either. To turn the
  lock on, press it again: that asks nothing. If it says "It was not kept. Check that the phone has
  free storage.", the lock is as it was before.
- **A phone without a screen lock has no app lock either,** as there is nothing that Android could
  ask for. The app opens, and **App lock** cannot be pressed. A line above the Mac's screens says
  "This phone has no screen lock. Anyone who holds it can use your hosts." until you press **OK**.
  Once you have set a screen lock in the phone's settings, the app asks for it.
- **The list of recent apps shows no picture of the app** while the lock is on. If you go there
  straight from the app, its card is the app itself, which is still open, until you go elsewhere.
- **Screenshots:** on Android 10 to 12 the phone takes none of the app while the lock is on, since
  these know no other way to keep the picture out of that list. Turn the lock off if you need one.
  From Android 13 on you can take them, but not of the locked screen on any version, nor while the
  photo picker lies over the app.

What the lock stops, and what it does not, is in
[SECURITY.md](../SECURITY.md#the-phone-app-not-released). It does not replace [revoking a phone that
you lost](#pairing-a-phone-app).

#### When the Mac's screens show

**They stay on the phone, so they are there as soon as the app is open,** before the Mac is reached.
Until then their places are empty, and they say "Connecting to Studio…", with the name you gave the
Mac: nothing of your conversations is kept on the phone, but for what you typed yourself and [did
not send](#what-you-typed-and-did-not-send).

**The app also has a screen of its own,** which says how the connection stands, what that may come
from and what helps. It takes the place of the Mac's screens:

- when the phone is offline as the app starts;
- when the Mac was not reached within ten seconds after a start;
- until the Mac's screens are there for the first time, as right after pairing;
- when the Mac's screens [cannot be shown](#when-the-macs-screens-do-not-open).

In the first three cases the Mac's screens come by themselves as soon as the Mac is reached. The
button **Your hosts** on the app's screen leads to [the list of hosts](#several-hosts).

**Once the Mac was reached, its screens stay,** with what you typed, also when the connection is
lost. A line at the top then says so. They go only when the phone is not paired any more, when the
app and the Swarmed on the Mac do not fit together any more, or when you go to the list of hosts or
to another host yourself.

- **Phone app,** at the end of the Tasks tab, opens [the list of hosts](#several-hosts), also while
  the Mac answers. It is the way to pair with another Mac and to unpair. While the connection is
  lost, the button in that line leads there too, and the list [says the
  cause](#when-the-mac-is-not-there) beside the host that is shown. Back, or a press on the host
  that is shown, leads back to what you typed.
- **Back** closes what is open on top, one thing at a time, and then leaves the app. What you typed
  is still there when you come back by the app's icon. But where something else than the home screen
  opened the app, such as the installer, Back may end it. What you typed is [there
  again](#what-you-typed-and-did-not-send) then, but photos are not.
- **Turning the phone, dark mode and Android's text size** change how they look, and nothing that
  you typed is lost.
- **If Android ends the app or its screens to free memory,** what you typed is [there
  again](#what-you-typed-and-did-not-send) as you open the app the next time. Photos are not.

#### What you typed and did not send

**The app keeps it on the phone, encrypted,** as Android ends apps in the background whenever it
needs the memory. So these are there again where you typed them, however the app ended:

- a message in a conversation's box, with what you pasted into it;
- the words in **New**, for each place, and New opens at the place that has some;
- your comments on lines.

While you type, it is kept every two seconds or so, and at once as you leave the app. So if the app
ends while it is in front of you, the last two or three seconds of your typing can be missing.

- **It goes from the phone as it is sent or cleared,** and with its session, its task or its
  repository. It also goes as you [unpair](#unpairing-on-the-phone), as the phone is revoked on the
  Mac, and after 90 days in which you did not change it.
- **Photos are not kept.** The box says so: "2 photos are gone, as only text is kept. Add them
  again." Nor is an answer half given to an agent's question, which you can answer anew.
- **What you do inside a view or an MCP server's app is not kept,** as in a browser: what you type
  there, and what such an app left for the agent to go with your next message, are gone once the app
  ends or loads the Mac's screens again.
- **What was on its way as the app ended is not sent twice.** Its words are in the box again, which
  says "Finding out whether the Mac got this…". If it was sent, they leave the box; if not, it says
  so, and you can send them again. Where the Mac cannot say it, as a day later, the conversation and
  the queue are read, as [after a lost connection](#on-a-phone). New does the same with a start, and
  comments say "Maybe sent already" meanwhile.
- **A comment on a file that git ignores** comes back in the list of your comments, and not at its
  line: the line's own text may be a secret, such as a password, and is not kept.
- **Some text is too long,** at about 260,000 characters for one box and a million for all of a
  host. It is less for text with many line breaks or quotes, which count twice. The box then says
  "This is too long to be kept on the phone: it is gone if Android ends the app."
- **If a host's screens did not open, or closed again and again,** the app opens them once without
  your text, in case that is why. It says so above them, until you press **OK**: "Text you typed
  before is not shown now. It is back the next time the app starts, except where you type something
  else." Where the phone cannot keep your text, as when it is full, the app says that there too.
- **It takes a Swarmed on the Mac that knows of it.** With an older one, what you typed is lost as
  the app ends, as in a browser. What was kept before stays on the phone meanwhile, and is in its
  box again once the Mac has the newer Swarmed.

#### Sharing from other apps

An error in a chat, a link, a screenshot: choose **Swarmed** in the share menu of the app where it
is. Swarmed takes text, links and images, and no other files.

1. **The app opens,** and asks for the proof if [its lock](#the-apps-lock) is on.
2. **The Mac's screens ask where it goes,** such as "Where on Studio?": a new chat, a new task or
   one of your sessions. To send it to another host, close that with Back, go there from the [list
   of hosts](#several-hosts), and it asks there.
3. **It stands in the message there,** below what you typed before, with the images beside it.
   Nothing is sent or started before you press the button for it there. The session opens as when
   you go there yourself, and so counts as seen and read.

- **Until it is somewhere, it waits on the phone, encrypted,** also after the app ended or the phone
  was restarted, and with no host to reach. A line in the app says "Something was shared from
  another app, and waits.", with **Place it**, or with **More** where there is no page to place it
  on. **Drop it** is there too, and deletes it from the phone.
- **One waits at a time.** If something else is shared meanwhile, the app asks "Replace what
  waits?". **Keep the first** drops the newer one. If yet another comes before you have answered, or
  while the images of one are still being read, only the newest of them stays, and the app says that
  something else was not kept.
- **Images are made smaller by the app,** and lose what their files say of where and when they were
  taken. It takes up to 20 at once, of 32 MB each and 200 MB in all. The app or the Mac's screens
  say how many were left out or could not be read. The rest goes where you want it all the same.
- **An image has 30 seconds to come out of the other app,** and all of them together have a minute.
  One that is only in a cloud can take longer, and counts as one that could not be read. Share it
  again once the other app has it.
- **What waits can take up to 600 MB on the phone:** the first, the newest after it, and one that is
  just being read, each with up to 200 MB of images.
- **Stay in the app until the images are in the message.** If you lock the phone or leave the app
  before the Mac's screens have all of them, nothing is put in. They say so then, what was shared
  goes on waiting, and you choose the place again.
- **A text of more than 20,000 characters is left out,** and characters that nobody can see are
  dropped.
- **"You may have put it somewhere already."** The app or the page ended just as it was being put
  into a message. Look there first, then place it again or drop it.
- **If you shared nothing, drop it.** Any app on the phone can hand the app something by itself.
  What that can do and what not is in
  [SECURITY.md](../SECURITY.md#what-other-apps-share-into-the-phone-app).
- **It takes a Swarmed on the Mac that knows of it.** With an older one the app says "This host's
  Swarmed does not know sharing. Update Swarmed there.", and what was shared goes on waiting.

#### Several hosts

The app can be paired with several Macs, or with a Mac and a server that runs `swarmed serve`. It
calls each of them a host, and shows one at a time.

- **A strip at the top names the host** whose screens you see, beside a dot in its colour, so that
  you know whose agent asks you something. The app draws it itself, above everything that comes from
  the Mac. It is there once the app's list has more than one host, also when one of them has revoked
  this phone.
- **Press the strip for the list, Your hosts.** **Phone app**, at the end of the Tasks tab, opens it
  as well, also with one host alone.
- **The list** says below each name how that host stands: "Shown", "Paired", or "Not paired any
  more" where this phone was revoked, and after the first two the version of its Swarmed or
  [which of the two has to be updated](#whether-a-phone-app-and-swarmed-fit). While the one that is
  shown is not connected, it says the cause instead, such as "Shown. The host does not answer" or
  "Shown. This phone is offline". It also says when the phone cannot read that one's key. Press a
  host to go to it. One that has revoked this phone has **Pair again** below it instead. The list is
  in the order of the names, so nothing in it moves as you go from one host to another.
- **The three dots beside a host** lead to the name and the colour that it has on this phone, to the
  switch for its [notices on a locked phone](#notices-on-a-locked-phone), and to
  **[Unpair](#unpairing-on-the-phone)**, also for one that has revoked this phone. For the host that
  is shown they also say [what may be behind a lost connection, and what
  helps](#when-the-mac-is-not-there).
- **App lock,** below the hosts, turns [the app's lock](#the-apps-lock) off and on.
- **Pair with another host,** at the end of the list, leads through [the same steps](#in-the-app) as
  the first time. The new host is shown afterwards, and the others stay paired.
- **Two that look alike:** the app proposes a colour that no other host has, as long as there is
  one. If you choose both the name and the colour of another, it says "Another host has this name
  and this colour already." You can keep them all the same.

**The app is connected to the host it shows, and to no other.** So an agent that waits for you on
another one shows only once you go there, or by a [notice](#notices-on-a-locked-phone) if you turned
them on for that host. And what a host has to tell the phone, such as that it has [other
relays](#what-a-change-does), the phone hears only while it shows that host. There are two
exceptions, both for a host that sends this phone notices. That you revoked the phone there can also
come as [a last message](#the-last-message-to-a-phone-you-revoke). And while the app is closed or
locked, it calls such a host to tell it [another
address](#when-google-gives-the-phone-another-address).

**What you typed stays when you go to another host and come back,** and so does the place you were
at. The app asks nothing before it goes. It keeps the screens of the host you were at last, and of
no other beside the shown one's. So they are opened anew if you went to a third host meanwhile, or
if Android needed the memory. What you typed is [there again](#what-you-typed-and-did-not-send)
then. Only where the host has an older Swarmed, which does not know of that, is it lost. The app
then says above them, until you press **OK** or go to another host: "These screens were opened anew.
Text that you typed here before and did not send is gone."

**What you pressed just before you went** may have reached the Mac or not. Its screens find that out
as you come back, as [after a lost connection](#on-a-phone).

**A host's screens take no touch in their first half second,** each time they come up, and again
when they move, as when a line of the app's above them comes or goes. So a finger that was meant for
something else cannot allow something there. Nor can Enter or Space on a keyboard connected to the
phone, if you pressed it before the screens had been there for that long.

#### Unpairing on the phone

In [the list of hosts](#several-hosts), press the three dots beside the host, then **Unpair**. The
app asks "Unpair this host?" and says what is lost. If you press **Unpair** there too, it deletes
what it holds of that Mac, whether the Mac can be reached or not, and asks the Mac to take the phone
off its list of paired devices, which takes about ten seconds at most. Meanwhile the list says
"Studio is asked to take this phone off its list." If it was the host that the app showed, the one
you looked at last before it is shown next. After the last one the app is as it was before the first
pairing, but for the note below where there is one.

| What happens | What it means, and what to do |
| --- | --- |
| The host is gone from the app, which says nothing more | the Mac has taken the phone off its list, or had revoked it before. There is nothing left to do |
| "Studio may still list this phone. Revoke it there: in Settings → Remote access, or with “swarmed device revoke” in a terminal." | the Mac did not confirm it: it was not reached, or its Swarmed is too old for that; or the phone was offline, could not read its key, or the app was left or ended meanwhile. Or it did, but an earlier try to pair was still open, and you may have said yes to that without the app hearing of it. The phone cannot get in any more, but may still be on the list there: press **Revoke** beside it in the settings, or run `swarmed device revoke ID` with the ID that `swarmed device list` shows, which is the way on a server that runs `swarmed serve`. The app says this in the list until you press **OK** there, also after a new start. Above the Mac's screens a shorter line, "Studio may still list this phone.", leads to it. The app's own screen in their place has that line too, and **Your hosts** there leads to the list |
| "This phone has no room to save that" | nothing was changed, and the phone is still paired. Make room on the phone, then unpair again |

**What the phone had begun on the Mac goes on,** as after revoking it: an agent that you gave work
to keeps working.

**To pair with that Mac again,** use a new code. The app then takes it for a new host, and proposes
a name and a colour as for any other, not those that you gave it before. If you do so while the Mac
is still being asked to take the phone off its list, the app gives that up and says nothing more of
it, so the Mac may list the phone twice. The older entry lets nobody in: revoke it there.

**Removing the app does not unpair the phone.** No Mac hears of it, so unpair before you remove it,
or revoke the phone on the Mac. What the app deletes and what stays is in
[SECURITY.md](../SECURITY.md#the-phone-app-not-released).

#### When the Mac is not there

Unless it says otherwise below, the app tries again by itself for as long as you have it in front of
you: first after a second, then after longer and longer pauses of up to half a minute. **Try again**
tries at once. By itself the app deletes something only when the phone is not paired any more.

**In the Mac's screens** a line at the top says why:

| It says | What it means |
| --- | --- |
| Connecting to the Mac. | the app is making the connection. If it stays like this, press **Phone app**: the list says the cause beside the host that is shown, once the app knows it |
| The phone is offline. | the phone has no network. The app connects by itself as soon as it has one |
| The phone reaches no relay. | every connection begins at a [relay](#the-relays), and the phone reaches none. That says nothing of the Mac |
| This app is too old for the relay. Update it. | build a newer one and install it over the old one. If the relay is your own, it may be the older one |
| The app has stopped connecting. | something in the app broke, and it waits for a while before it tries again; or it does not try any more, such as when it and the Swarmed on the Mac do not fit each other. **Try again** may help. **Phone app** leads to the cause |
| No answer from the Mac since 14:02. | the Mac may be asleep, turned off or offline, or Swarmed is closed there |

**Phone app** beside it opens [the list of hosts](#several-hosts), which says the cause beside the
host that is shown. The three dots there lead to what may be behind it and what helps, with **Try
again** where there is something to try. From the list you can also go to another host, or pair
again by a new code, with **Pair with another host**. Back, or a press on the host that is shown,
leads back, and what you typed is still there.

**Behind the three dots, and on the app's own screen** that takes the place of the Mac's, it says:

| It says | What it means, and what helps |
| --- | --- |
| Connecting to the host | the app is at its first try. If that fails, it says why: after about a quarter of a minute where the Mac does not answer, and half a minute where the network leads nowhere |
| This phone is offline | Android says that there is no network. Turn on Wi-Fi or mobile data, or turn off flight mode. There is nothing to press: the app connects by itself as soon as there is a network |
| This network wants a sign-in | as in many hotels and trains. Sign in by Android's notification or in the phone's Wi-Fi settings. The app connects by itself after that |
| This phone reaches no relay | the network may not lead to the internet, or it keeps [relays](#the-relays) out, or the relays are down. Another network may help. That says nothing of the Mac |
| The host does not answer | the Mac may be asleep, turned off or offline, or Swarmed is closed there, or remote access or the phone app is turned off in its settings. It also says when the Mac last answered. If the Mac is on and this stays, update the app and the Swarmed on the Mac |
| The host does not take this phone now | the Mac turned the call away, which may pass. If it stays like this, pair again with a new code |
| The host fell silent | the Mac took the call and then said nothing. If it stays like this, start Swarmed on the Mac again |
| The host cannot answer now | the Mac is there and asks the phone to try again later, which the app does |
| This phone has no connection | the app could not open a connection of any kind: check the phone's Wi-Fi or mobile data |
| Update this app | it is too old for the Swarmed on the Mac, or for the relay. Both versions are named. Build a newer one and install it over the old one. If the relay is your own, that may be the older one |
| Update Swarmed on the host | it is too old for this app: update the Swarmed on the Mac. The app then connects as you come back to it, or when you press **Try again** |
| This phone is not paired any more | somebody revoked it on the Mac, and the app [has deleted](../SECURITY.md#the-phone-app-not-released) its key for that Mac and the Mac's screens. If you had just tried to pair the two again, it keeps the key until it knows what became of that code, and says so. If that was a mistake, press **Pair again** and use a new code |
| The host cannot be reached | the app does not try any more: press **Pair again** and use a new code |
| This phone cannot read its key for this host | press **Try again**, also after a restart of the phone. If it stays like this, press **Pair again** and use a new code. On Android 10 and 11 the app may then say "This phone cannot read its key for now": try the same code again, then restart the phone. Press **Make a new key** only if neither helps, since every other host has to be paired again after that |
| Something in the app broke | a mistake in the app, which tries again by itself after a while. If it stays like this, close the app in the list of recent apps and open it again |
| The phone app cannot start | close the app and open it again. If that does not help, install it again |

#### When the Mac's screens do not open

The Mac is there then, and the app's own screen in their place says why they are not, and what
helps:

| It says | What helps |
| --- | --- |
| This phone's WebView is too old | update **Android System WebView** in the Play Store, or Chrome if that is what shows web pages on the phone, then press **Try again**. WebView is the part of Android that shows the screens. The app names the version it needs, 152 or newer, and the one that the phone has |
| This phone cannot show the host's screens | the phone has no WebView, or it is turned off, or the app cannot read its version, or it lacks something that the app needs: the app says which. Turn on or update **Android System WebView** in the Play Store, or Chrome if that is what shows web pages on the phone, then press **Try again**. If a version that is new enough lacks something, an update may not help |
| Update Swarmed on the host | the Swarmed on the Mac has no screens for this app, or none that fit it: update it. If there is **Try again**, press it afterwards; otherwise the screens come by themselves |
| Update this app | build a newer one and install it over the old one |
| The host's screens did not come whole | press **Try again**. If it stays like this, start Swarmed on the Mac again |
| This phone could not keep the host's screens | free some storage, then press **Try again** |
| The host's screens closed again and again | the phone has too little memory: close other apps, then press **Try again** |
| The host's screens do not open | they are on the phone and show nothing: press **Try again**. If it stays like this, update the app and the Swarmed on the Mac |
| The host's screens stay closed | the app could not set what keeps them apart from the internet, and does not show them without it: press **Try again**. If it stays like this, close the app in the list of recent apps and open it again |

#### If something goes wrong

**If the pairing broke off** after the number was there, as when the phone lost its network, your
yes may have come without the app hearing of it. Try again, or use another code of the same Mac
within a week: if you did say yes, the phone is paired at once.

**A new phone pairs again.** Nothing that the app keeps moves to another phone, neither with a
backup nor as you set the new one up. [Unpair](#unpairing-on-the-phone) on the old one, or revoke it
on the Mac.

**If the app keeps saying that it cannot keep its key,** remove it, install it again and pair again:
the phone's own store for keys does not work for it any more.

### What a paired phone app can do

What [a paired browser](#what-a-paired-device-can-do) can do while [Terminals and the task's
browser](#terminals-and-the-tasks-browser) is off: read every conversation, send messages, start
tasks and sessions, answer what agents ask and allow what they want to run, and change how much a
session may do without asking, but for [a mode in which it asks nothing](#what-stays-on-the-mac). So
whoever can open the app on the phone can have an agent run commands on this Mac. What asks them who
they are is [the app's lock](#the-apps-lock).

**That switch, `remote_shell`, changes nothing for a phone app.** Terminals, Claude Code's screens
and the tasks' browsers and devices stay on this Mac, whichever way it is, and so does the rest of
[what stays on the Mac](#what-stays-on-the-mac). So does the list of paired devices, but for one
thing: a phone can take [itself](#unpairing-on-the-phone) off it.

### Notices on a locked phone

The app is connected only [while you have it open in front of you](#in-the-app). To tell you in
between that sessions wait for you, this Mac can send the phone an encrypted message through
Google's push service. The phone then shows a notice, also while it is locked.

**Two switches have to be on,** and both are off until you turn them on:

1. **On this Mac,** in Settings → Remote access → Phone app: **Notices on a locked phone**.
2. **In the app, for each host that is to send you notices.** In [the list of
   hosts](#several-hosts) press the three dots beside the host, then **Notices on a locked phone**.
   From Android 13 on, Android asks you then whether the app may show notices. After a no the switch
   is on all the same. It says "Android does not let this app show notices." and offers
   **Open settings**, where you can still allow it. Android itself asks no more after the second no.

The phone needs Google Play services for this, which most Android phones have. The app sets it up
while it is connected to that host, and says below the switch how it stands:

| What it says | What it means, and what to do |
| --- | --- |
| "Off. This phone does not tell you when a session on Studio waits." | it is off in the app |
| "Setting up…" | the app gets an address for this phone from Google and tells the Mac, which can take some seconds |
| "On. This phone tells you when a session on Studio waits, also while the phone or this app is locked." | all is set up. **Try** has the Mac send a sample |
| "Off in Android's settings: finished sessions." | follows the sentence for "On" where you turned one or two [kinds of notices](#the-kinds-of-notices) off in Android. It names those that are off: "sessions that need you", "failed sessions", "finished sessions" |
| "This is set up when Studio next connects." | go to that host, and wait until its screens are connected. If they are already, leave the app for ten seconds and come back |
| "Off on Studio. Turn it on there: Settings → Remote access → Phone app → Notices on a locked phone." | the first of the two switches is off. The app sets the rest up as it next connects |
| "Studio needs a newer Swarmed for this." | update Swarmed on that Mac |
| "Android does not let this app show notices." | you said no as Android asked, or turned the app's notices or all three kinds off there. **Open settings** leads to where you allow it |
| "Not possible on this phone: notices come through Google Play services, which it does not have." | no setting helps. The rest of the app works without them |
| "Google's service does not answer. The app tries again when it next connects. If this stays, see that Google Play services is turned on and up to date." | Google was not reached from the phone. If Play services are on and up to date, the network that the phone is in may keep it from Google |
| "Studio could not do this. Its list of paired phones says what is wrong." | look at the phone's line in Settings → Remote access → Phone app on that Mac. It may be [the file with the key](#the-key-for-notices) |
| "Studio does not take what this app says. Look for a newer app." | the app is [too old for that Swarmed](../phone/README.md#when-you-need-a-newer-app) |

**Try** then says what came of the sample:

- "Google has taken it. If nothing shows here in a minute, look at this phone's battery settings for
  the app." The sample itself says "Notices from Studio reach this phone."
- "Set up anew. Press Try again." Google did not know the phone's address any more, and the app has
  got another.
- "Studio did not reach Google. Try again later."
- "Wait ten seconds between two tries."
- "Studio is not connected, so nothing was sent."
- "Studio did not say whether it sent one. Wait a minute, then try again."
- "Studio could not do this. Its list of paired phones says what is wrong.", as in the table.

If it says "It was not kept" as you turn the switch, that is as with
[the app's lock](#the-apps-lock): the switch is as it was before.

**Turned off in the app,** the notices of that host go from the phone, the phone gives up its
address at Google, and the Mac is told: at once, or as the app next connects to it. The same goes
when you [unpair](#unpairing-on-the-phone), or once the app hears that the phone was revoked. If you
pair with a Mac again that the phone is still paired with, the switch stays as it was, and the app
sets the notices up once more.

#### What a notice says

**There is one for each session that needs you, stopped with an error or has finished.** Those of
one host stand together, under a line that counts them.

| | On the unlocked phone | On the locked phone, if Android hides sensitive content there |
| --- | --- | --- |
| A session | its title, and below it "Needs you", "Stopped with an error" or "Finished", with the repository and the task. The host's name is at the top | "A session needs you", "A session failed" or "A session finished" |
| Several of one host | the same for each, under "3 sessions wait on Studio". Where not all of them fitted into the message, it adds "and 3 more" | "Sessions wait for you" |
| One that this app cannot read, as from a much newer Swarmed | "Something waits on Studio" | "Something waits for you" |

**Whether a locked phone shows the names is Android's setting, not the app's.** It is among the
phone's settings for notices on the lock screen, where they speak of sensitive content, and it may
be set to show everything. Have it hidden if nobody else is to read the titles of your sessions.
[The app's lock](#the-apps-lock) changes nothing about it.

**Press one, and the app opens at that session,** past its lock if that asks, and also where the app
showed another host before. The notice stays until the session is there. Back leads to the Waiting
tab. If you go on to something else before the session is there, or type anything, it does not come
up under your fingers: you find it under Waiting. The line that counts them leads to the host. A
notice has no buttons: you answer in the app.

**It goes by itself** when the session does not wait for you any more. If you answered on this Mac,
that is as the phone gets the next message, which can take a while on a phone that has lain still.
It also goes as you open the session in the app. One that you swiped away stays away for as long as
the session waits for the same reason. A restart of the phone takes them all from its screen, and
the next message brings back what still waits.

What passes through Google, what Google learns and what the app keeps for this is in
[SECURITY.md](../SECURITY.md#notices-on-a-locked-phone).

#### The kinds of notices

Android's settings for the app list three kinds, which are the same for all hosts:

| Kind | As it is at first |
| --- | --- |
| Needs you | with a sound, and shown over what is on the screen |
| Failed | the same |
| Finished | with a sound |

Turn one off there, or take its sound away. Of a kind that is off Android shows none from then on,
and the host sends none once the app has told it, as it next connects. On Android 10 and 11 the
other notices of a host can go from the screen with it, until the next message brings them back. If
you turn a kind on again, what still waits comes with a later message, also what you had swiped
away.

#### When notices come, and when not

**When one is sent:**

- **About five seconds after something changed.** So several that come at once make one notice, and
  one that you answer right away makes none.
- **Not while you use this Mac,** but [once you have left it](#while-you-use-this-mac).
- **Requests and errors are sent as urgent,** a finished session is not. On a phone that has lain
  still for a while, that one can come late.
- **For a phone that is off or has no network** Google keeps it for a day.
- **While this Mac sleeps it sends nothing.** [Keep it awake](#keeping-this-mac-awake) to hear of
  what waits while you are out.
- **One that does not get through is tried again,** after ten seconds, and then after ever longer,
  up to ten minutes, or later if Google asks for that. Swarmed uses no proxy for this: on a network
  that lets only a proxy out, none arrives.

**What on the phone can keep one from you:**

- **A battery saver.** Some phones let an app that you have not opened for a while sleep on when a
  message comes for it. If **Try** brings nothing within a minute, look for the app in the phone's
  battery settings, and have the phone not save on it.
- **A restart.** Until you have unlocked the phone once after it, the app can show nothing.
- **"Force stop"** in Android's settings for the app. It takes the notices that are there from the
  screen, and after it none comes until you open the app again.

**What is not sent:**

- what makes no sound on this Mac: a kind that is **Quiet** or **Off** under
  [Notifications](#notifications), and what comes from a muted repository or a snoozed session;
- what an architect decides for you, and a finished session that works for another one;
- a kind that is turned off on the phone;
- anything while the app is connected. What still waits as you leave it is sent then, without a
  sound, since you have seen it there. If the connection was lost instead, it makes one.

**The list of devices says how they stand,** in Settings and with `swarmed device list`: "Notices
on", or **"Notices stopped: open the app on this phone once"**. They stop when Google no longer
takes the address that the phone gave. Once the app has given
[another](#when-google-gives-the-phone-another-address), the phone is told again what still waits.
In Settings the phone's line says "Notices stopped", and the sentence stands below the list. While
the switch is off, neither says anything.

**Turned off on this Mac, it sends nothing more,** also no [last
message](#the-last-message-to-a-phone-you-revoke). What is on a phone's screen stays there. The
phones stay as they are, so that turning it on again needs nothing on them.

The setting is `remote_push`. Swarmed does not write it into `settings.toml` while it is off, and it
counts only while remote access and the phone app are on. Agents cannot turn it on: `configure`
refuses it, and does not propose it either.

#### While you use this Mac

**A notice waits while you use this Mac,** since Swarmed tells you here already. You use it as long
as it is not locked, somebody touched it less than two minutes ago, and Swarmed is open here.
Closing its window leaves it open, quitting it does not.

**Once you lock this Mac or have left it alone for two minutes,** all that still waits goes to the
phone at once. What you answered here meanwhile never does. A finished session that waited so comes
without a sound, unless it finished within about 20 seconds before you left, or Swarmed was started
anew in between. Requests and errors make theirs.

What does not wait:

- **that something is over:** its notice goes from the phone while you are still here, and nothing
  sounds;
- **the sample** of **Try**, and [the last message](#the-last-message-to-a-phone-you-revoke);
- **anything where only `swarmed serve` runs,** on a system other than macOS, or while macOS does
  not say whether somebody is here.

What Swarmed cannot do better:

- **After you lock this Mac it can take up to 15 seconds** until it notices.
- **Somebody else counts as you,** also under another account of this Mac.
- **So does a program that moves the pointer,** as some do to keep a Mac awake. Notices then wait
  for as long as it does that. What Swarmed itself does to [keep this Mac
  awake](#when-this-mac-stays-awake), also [for the phone app](#keeping-this-mac-awake), does not
  count.

**To get them at once all the same,** turn on **Notices also while you use this Mac** in Settings →
Remote access → Phone app. The setting is `remote_push_always`. Swarmed does not write it into
`settings.toml` while it is off, and it counts only while notices are on. Agents cannot turn it on:
`configure` refuses it, and does not propose it either.

#### The last message to a phone you revoke

**If you revoke a phone that gets notices of this Mac, Swarmed sends it one more message,** which
says only that the phone is not paired any more. The app then forgets this Mac and
[deletes](../SECURITY.md#the-phone-app-not-released) what it holds of it, also while it is closed or
locked and without you. The phone shows nothing for it: the notices of this Mac go, and the [list of
hosts](#several-hosts) says "Not paired any more", with **Pair again**.

**It shuts nobody out:** the phone gets into nothing here from the moment you revoke it, whether the
message arrives or not. And it can stay away or come late:

- **Notices have to be on, here and in the app for this Mac,** and must not have stopped. If you
  turn them, the phone app or remote access off here before the message has gone, it never goes.
- **Swarmed has to run here and reach Google.** It sends the message at once, and if that fails it
  tries again for up to seven days. If none runs, the message waits for the next one that is started
  within that time.
- **It is not urgent.** A phone that has lain still for a while may take it only hours later. For
  one that is off or has no network Google keeps it for four weeks.
- **[What keeps a notice from you](#when-notices-come-and-when-not) keeps this one too.** After
  "Force stop" it does not come until the app is opened.

If the message does not arrive, the app hears of it as it next gets through to this Mac. A phone
that [unpaired itself](#unpairing-on-the-phone) gets none. What waits in the data directory for it,
and what somebody could do with that, is in [SECURITY.md](../SECURITY.md#notices-on-a-locked-phone).

#### When Google gives the phone another address

Google may give a phone another address for its notices at any time, and until this Mac knows it,
none arrives. So the app tells it to each host that it concerns: as it next connects to that host,
or before that by itself, while it is closed or locked. The same goes for the first address, if you
left the app before Google had given it one.

**For that the app makes one short call to each of these hosts,** and does nothing else: it keeps no
connection, loads nothing, asks the host for nothing and shows nothing. **Android decides when,**
and on a phone that has lain still that can take hours. If a host is not reached, the app tries
again for three days, after longer and longer pauses, but no more once the phone was restarted.
After that the notices of that host come again only once you have opened the app and gone to it.

While you have the app open it makes no such call.

#### The key for notices

The key that notices are signed with is in `phone-push.key` in the [data
directory](#where-things-are), readable by you alone. If you delete it, Swarmed makes another, and
the notices of each phone stop until you open its app once.

**If you think that somebody has read that file, delete it.** Then open the app on each phone once,
with the switch still on here, and let it connect. Until then a phone still takes what is signed
with the old key: only as the app connects does it learn of the new one, give up the address that
went with the old one, and get another.

If the file is damaged, or Swarmed cannot read it, none is sent either, and Swarmed makes no other
key by itself. The list then says of each phone that had notices: **"Notices stopped: phone-push.key
cannot be used. Delete it in the data directory, then open the app on this phone once"**. Opening the
app before the file is deleted does not help.

### Keeping this Mac awake

**A Mac that sleeps is reached by no phone,** and its agents stop until it wakes. Left alone, most
Macs go to sleep by themselves after a while. To keep yours awake while you are out, without
changing the system's settings, turn on **Keep this Mac awake for the phone app** in
Settings → Remote access → Phone app. It is off by default. It works on a Mac alone: on another
system, where only `swarmed serve` runs, the setting does nothing.

This Mac then does not go to sleep by itself while all of these are so:

- remote access and the phone app are on, and a phone app is paired: a pairing code that waits is
  not enough;
- it is on its power adapter: on battery it sleeps as ever, and once the adapter is back it is kept
  awake again;
- the app or `swarmed serve` is running.

**What this changes:** the Mac stays on day and night, and uses power. Its display still goes to
sleep.

**With the lid closed** it goes to sleep on battery, and may go on running on its power adapter, with
its display off.

**It ends by itself** within a few seconds once you turn off one of the three switches or revoke the
last phone, and when Swarmed quits, also after a crash. If Swarmed cannot read which phones are
paired, it ends after about a minute. macOS's own `caffeinate` does the work, so your energy settings
stay as they are, and `pmset -g assertions` in a terminal lists it while it runs.

**To keep it awake whether or not a phone is paired, and on battery too,** there is
[a setting of its own](#when-this-mac-stays-awake), for as long as Swarmed runs or only while there
is work. While that one keeps the Mac awake, this one changes nothing.

The setting is `remote_keep_awake`. Swarmed does not write it into `settings.toml` while it is off.
Agents cannot turn it on: `configure` refuses it, and does not propose it either.

### The relays

A phone finds this Mac only at a relay it knows. Unless you name others, these are four public ones
run by n0, who make iroh, which the way in is built on. n0
[offer them](https://docs.iroh.computer/iroh-services/relays/public) for development and hobby use
alone. They promise no uptime, limit how much passes, and advise against them for sensitive or
confidential data. What a relay sees, and what it cannot, is in
[SECURITY.md](../SECURITY.md#the-phone-app-not-released).

**To use others,** name them in `settings.toml`, in the [data directory](#where-things-are), above
the first line that begins with a square bracket:

```toml
remote_relays = ["https://relay.example.com", "https://relay-2.example.com"]
```

- **Your list takes the place of the default one.** To keep one of n0's relays beside your own, name
  it too: Settings → Remote access → Phone app lists them.
- **An address** begins with `https://` and is at most 200 bytes long. It has no user name and no
  password in it, since every phone is told it.
- **Eight count at most,** the first eight that can be used.
- **This Mac is at one relay of the list at a time,** the one that answers fastest, and Settings
  marks it. It chooses anew when the list changes. So an old relay that you leave in the list does
  not keep this Mac reachable there.
- **Name only relays that work.** This Mac may choose one that answers but turns it away, for
  example one behind a proxy that does not pass WebSockets on. No phone finds this Mac then, until
  you take that address out. Settings says so, and names the relay.
- **One that cannot be used costs only itself.** It is left out and named with the reason, as in
  [What Swarmed cannot understand](#what-swarmed-cannot-understand), and stays in the file as you
  wrote it.
- **If none can be used, the default ones do not stand in.** This Mac stays at the relay it is at,
  or at none, and no pairing can be started until you correct the list or take it out. That is so
  too for what is no list, as a single address without the brackets.

It is changed in the file alone. Swarmed does not write it there while you name none. Agents cannot
change it: `configure` refuses it, and does not propose it either.

#### What a change does

Swarmed notices it within a few seconds, with no restart. While the way in is open, this follows, in
this order:

1. **A pairing that is open ends,** since its code names the old relays. Start again for a new code,
   which appears once a new relay has answered.
2. **This Mac finds out whether one of the new relays answers,** over a second, short connection
   where it is not at one of them already. Until one does, it stays at the old relay, your phones
   are told nothing, and Settings says so. So a typing mistake cuts nobody off, as long as Swarmed
   runs and both remote access and the phone app stay on.
3. **The phones that are connected are told the new relays,** and look for this Mac there from then
   on. They stay connected, and what they had asked for goes on.
4. **This Mac gives up the old relays** ten seconds later. A connection to one that is still open
   ends once nothing was sent over it for about a minute, so a phone that uses one keeps it. An old
   relay that takes connections but never answers may be tried again now and then, until the way in
   closes. To be sure that this Mac has nothing to do with an old relay any more, turn the phone app
   off and on again, or quit Swarmed, but only once Settings marks a relay of the new list as in
   use.

**A phone that is not connected then** knows only the old relays, and may not find this Mac any
more. It has to scan [a new code](#pairing-a-phone-app). It stays the same phone in the list: it
only takes over the relays, and you are not asked again.

**To spare yourself that,** open the app on every phone before you change the list, and leave it
open until Settings → Remote access → Phone app marks a relay of the new list as in use. Phones that
are connected are told the new ones. A phone that is paired with several Macs hears it only from the
one it shows, so have it show this one.

**Until a new relay has answered,** do not quit Swarmed, and turn off neither remote access nor the
phone app. If the list is wrong, correct it instead. Swarmed looks for no old relay when it starts,
nor when they are turned on again: it opens the way in with the new list, whether a relay there
answers or not, and phones that know only the old ones do not find this Mac. If that has happened,
put an old relay into the list in place of the new ones, and your phones find this Mac there again.

#### A relay of your own

This project runs no relay for anyone. The program is `iroh-relay`, which n0 publish with iroh. You
need a computer that phones can reach from the internet, and a name for it in the DNS.

1. **Get the program** from [iroh's releases](https://github.com/n0-computer/iroh/releases), in the
   version Swarmed is built with, which [Cargo.toml](../Cargo.toml) names at `iroh`.
2. **Write its configuration,** such as `/etc/iroh-relay/config.toml`:

   ```toml
   enable_quic_addr_discovery = true
   enable_metrics = false

   [tls]
   hostname = "relay.example.com"
   cert_mode = "LetsEncrypt"
   contact = "you@example.com"
   cert_dir = "/var/lib/iroh-relay/certs"
   ```

   The first line lets this Mac and your phones learn their own public addresses there, which they
   need to connect directly from different networks. It is off by default. The second keeps the
   relay's figures from being served to everyone on port 9090. The rest has it get its certificate
   from Let's Encrypt by itself, and renew it.
3. **Open TCP port 443 and UDP port 7842** to the internet. It listens on port 80 too, which Swarmed
   does not use.
4. **Start it.** It runs until you end it, so have the system start it with the computer. On Linux,
   ports below 1024 need root, or the right to use them.

   ```sh
   iroh-relay --config-path /etc/iroh-relay/config.toml
   ```

5. **See whether it answers** from another network, then name it in `remote_relays`:

   ```sh
   curl --fail https://relay.example.com/healthz
   ```

What to know about it:

- **Its certificate has to be from an authority that browsers trust.** Neither this Mac nor a phone
  takes one that you signed yourself. For one you have already, set `cert_mode = "Reloading"`, with
  `manual_cert_path` and `manual_key_path`: it reads both files again once a day.
- **Whoever knows its address can send their own traffic through it.** `bytes_per_second` under
  `[limits.client.rx]` limits how much each may send. Leave out `access`, by which a relay lets in
  only certain keys or whoever has a token. Swarmed has no token to show, and each pairing and each
  phone comes with a new key.
- **One inside your home network** is found by a phone only while that is at home too, and needs a
  name and a certificate all the same. Once the phone app is built for Android 17, it will also need
  a [permission of its own](https://developer.android.com/privacy-and-security/local-network-permission)
  on the phone for that, `ACCESS_LOCAL_NETWORK`. Today it does not.

n0's own words on it are in the
[guide to self-hosting](https://docs.iroh.computer/iroh-services/relays/self-hosted), which its
readers maintain, and in the
[README of `iroh-relay`](https://github.com/n0-computer/iroh/tree/main/iroh-relay).

### The host key

Phones know a Mac by a key of its own, not by an address. It is in `phone-host.key` in the
[data directory](#where-things-are), readable by you alone, and the same for the app and
`swarmed serve`. Swarmed makes it with the first pairing code for a phone, and takes from others the
right to read it if they have it, as after you put it back from a backup.

- **Deleting the file** makes this a new Mac to every phone. All phone apps are off the list of
  paired devices at once, since none can reach it any more; paired browsers stay. A pairing code
  that waits pairs nobody any more. The next one makes a new key. Swarmed may stay open while you
  delete it.
- **Your phones are not told that you deleted it,** and keep what they hold of this Mac: the file
  may be gone for a moment only, so a phone that is connected is just asked to try again. To have
  your phones delete what they hold, revoke them first, best while they are connected, and delete
  the key once their [lists of hosts](#several-hosts) say "Not paired any more". A phone that is
  away can hear that it was revoked by [a last message](#the-last-message-to-a-phone-you-revoke), or
  when it next reaches this Mac, which it can do only while another phone is paired or being paired.
  Neither is possible any more once the key is deleted, unless Google has the message by then.
  [Revoking](../SECURITY.md#the-phone-app-not-released) says more.
- **Put back before you make another pairing code,** the file brings its phones back: they are on
  the list again and get in.
- **A file that is damaged or cannot be read** lets no phone in and is never replaced by itself,
  since that would unpair every phone. Put it back from a backup, or delete it.
- **Moving the data directory to another machine** takes the key along, and so the pairings.

### A copy of the data directory on a second machine

A copy has the same key and the same paired phones, so with both machines running there are two
hosts that phones take for one. A relay sends a phone to whichever connected last, so it reaches now
one and now the other. With [notices](#notices-on-a-locked-phone) on, each also takes the other's
off the phone. Swarmed cannot tell that this is so.

The way out: delete `phone-host.key` on one of the two, and pair your phones with that one again.
The other one keeps its phones.

## Settings

Set in the app's Settings, kept in `settings.toml`. Its tabs are grouped by how the app looks,
the work and this machine; **Find a setting**, above them, finds one by its name, its tab's name
or what it is for, and takes you to it. A choice applies at once; typed text, such as a key, the
rules or a layout as JSON, once it is kept.

A model, in `naming_models`, `side_models`, `guide_model` and `role_defaults`, is kept by its
value, as the menus list it under its name: for Claude Code what its `--model` takes, an alias
such as `fable` or a pinned version such as `claude-fable-5-1` (see
[Claude Code's models](coding-agents.md#claude-codes-models)). One that is no longer offered is
kept, and shown by its value.

| Key | Default | Meaning |
| --- | --- | --- |
| `editor` | `code` | the command that opens a folder in your editor |
| `terminal_app` | `Terminal` | the application "Open in Terminal" uses |
| `default_supervision` | `auto` | how new sessions are supervised: `ask`, `auto` or `plan`; `bypass`, which allows everything, is not offered in Settings. For what a paired device starts, and for a plan approved from one, `bypass` counts as `ask`, and so does `auto` on an agent that asks nothing in it (see [What stays on the Mac](#what-stays-on-the-mac)) |
| `max_workers` | `6` | how many open sessions may work for one session, from 1 to 20, before its agent starts no more until one is closed; see [How many may work for one](coding-agents.md#how-many-may-work-for-one). Shown as Workers per session. Agents cannot change it. A number out of range is read as `6` and named as a problem |
| `role_defaults` | none | the model and effort each role's new sessions start on unless one is chosen for them, and the mode an architect's, a planner's and a reviewer's start in (plan mode, plan mode and Auto unless set), as a table per role (below); see [A role's model, effort and mode](coding-agents.md#a-roles-model-effort-and-mode). Shown as Role defaults. Agents cannot change it |
| `architect_decides` | `true` | whether an architect answers for you what the sessions that work for it ask (plans, permissions, questions) and merges their pull requests; see [An architect decides for you](coding-agents.md#an-architect-decides-for-you). Shown as Architects decide for you. Agents cannot change it |
| `auto_title` | `true` | each new task and session is named after its first message by the agent it runs on, with that agent's own login; with no usable answer, the name is the start of the message |
| `naming_models` | none | the model each agent names on, as a table by agent id, such as `[naming_models]` with `claude = "haiku"`; an agent without an entry names on its default model, the one a session that leaves the model open runs on. Claude Code names with nothing of your setup, so its default here is the one it comes with, not a `model` from its own settings: choose that model here to name on it. Shown under Agents, in each agent's own section, as Naming model. An agent other than Claude Code names in a short conversation of its own, held to words, which it may keep in its own history. Agents cannot change it |
| `side_models` | none | the model each agent answers side questions (`/btw`) on, as a table by agent id, such as `[side_models]` with `claude = "haiku"`; an agent without an entry answers on the session's own model, or for a session with none chosen the one its agent last said it runs on, which for Claude Code may come from its own settings. A session that has not run yet answers on the agent's default: for Claude Code the one it comes with, not a `model` from its own settings, so choose that model here to answer on it. A cheaper one costs less and may understand less; see [A side question](coding-agents.md#a-side-question-btw). Shown under Agents, in each agent's own section, as Side question model. Agents cannot change it |
| `guide_agent` | `claude` | the agent that writes guides to pull requests, by its id; see [A guide to a pull request](#a-guide-to-a-pull-request). Shown under Agents as Pull request guides. Agents cannot change it |
| `guide_model` | `sonnet` | the model guides are written on, by the value `guide_agent` offers it under, such as `sonnet` or `claude-sonnet-4-6`; empty for that agent's default model. Shown beside `guide_agent`. Agents cannot change it |
| `branch_prefix` | empty | what a new task's branch starts with, before `/` and the task's name; empty is your login. See [A task's branch](#a-tasks-branch) |
| `notifications` | `true` | notify when a session needs you, finishes, fails or moves its worktree to another branch, when a task's pull request changed (see [Pull requests](#pull-requests)), when a task put away was removed by itself (see [Finished tasks](#finished-tasks)), and when a schedule or a watch paused itself; `false` sends none, whatever `[notify]` says. See [Notifications](#notifications). Shown under Sessions as Send notifications. Agents cannot change it |
| `notify` | none | how each kind of notice tells you, as a `[notify]` table by kind, such as `finished = "quiet"`: `sound`, `quiet` or `off`; a kind left out is `sound`. The kinds are in [Notifications](#notifications). Shown under Sessions, one row per kind. Agents can only propose a change |
| `notify_sound` | `default` | the sound every notice told with a sound plays: `default`, the system's; `none`; or one of macOS's by name, such as `Glass` or `Submarine` (those in `/System/Library/Sounds`, which `swarmed notify --sounds` lists). One this Mac does not have plays the system's. Shown under Sessions as Notification sound, with Try. Agents can only propose a change |
| `updates` | `automatic` | how Swarmed updates itself: `automatic` looks at launch and every few hours, downloads a new version and installs it when you quit; `when_asked` fetches nothing until About opens and installs only when you ask |
| `agent_updates` | `true` | whether the agents' own programs are updated by themselves, where Swarmed can, and the models they offer read again, once a day and when one of them changed; `false` stops both. See [Kept up to date](coding-agents.md#kept-up-to-date). Shown under Agents as Automatic agent updates. Agents cannot change it |
| `html_views` | `true` | agents may answer with HTML views |
| `voice_input` | `true` | whether the message boxes offer voice input: a microphone button, and ⌘⇧M held to talk; see [Voice input](#voice-input). Shown as Voice input. Agents cannot change it |
| `voice_language` | empty | the language voice input listens for, as an id such as `en-US`; empty for the system's. Settings offers the languages with a model on this Mac; one without is refused, never sent to a server. Agents cannot change it |
| `claude_artifacts` | `true` | Claude Code sessions start with Claude Code's `Artifact` tools on, which read, comment on and publish claude.ai artifacts by their link; see [claude.ai artifacts](coding-agents.md#claudeai-artifacts). A `CLAUDE_CODE_ARTIFACT` in the environment Swarmed was started from wins over it. Applies to sessions started from then on. Agents cannot change it |
| `tool_calls` | `folded` | how agents' tool calls show in a conversation: `all`, each on its own line; `folded`, the calls that follow each other in one line that counts them and names the last, with what the agent thought between them; `hidden`, none, with a larger animation while the agent works. Permission requests, questions, plans and views always show |
| `line_authors` | `false` | whether the Changes tab marks each line the whole task's diff adds with the turn that wrote it, or as written outside any turn; see [What a turn changed](#what-a-turn-changed). Shown in the Changes tab's head as Who wrote it. Agents cannot change it |
| `turn_end_lines` | `true` | whether a conversation draws a line where each turn ends, with how long it took, the tokens it used and what was spent so far. A turn with nothing in it that spent nothing more has none either way, and a turn that failed or was stopped keeps its line even when this is `false`. What the agent loaded is said once, at the top, whatever this is |
| `menu_bar_icon` | `false` | on macOS, an icon in the menu bar with the Dock's count beside it, whose menu lists what waits for you (Needs you, Failed, Unread) and what runs, each session by its title, repository and task, with how long it has waited, for anyone who sees the screen. Choosing a session opens the window on it. Its beads circle the sac while anything runs, briskly while an agent works and slowly while only commands run in the background, and are gone when nothing runs. Only the app that keeps house shows it, so two on one data directory show one icon, and none shows it while `swarmed serve` keeps house. `swarmed inbox` prints the same list. Shown under Appearance as Menu bar icon. Agents can change it at once |
| `math` | `standard` | which formulas in agents' replies are drawn as math, by KaTeX, bundled with the app: `off`, none, shown as written; `standard`, `$$…$$`, `\(…\)`, `\[…\]` and fenced `math` blocks, while a single `$` stays a dollar sign, so prices and shell variables (`$5 and $10`, `$HOME`) stay text; `with_single_dollars`, those and `$…$` where it reads as math: no space after the first `$` or before the second, and no digit after it. A formula that stands alone in its paragraph in `$$` or `\[…\]` is drawn on its own line. Code is never drawn as math, and your own messages show as you typed them. A formula KaTeX cannot read shows as written, in the code style, and copying a formula gives its TeX |
| `put_away_merged`, `put_away_idle` and their days, `put_away_closes_sessions`, `put_away_remove_days` | off, 1, 14, `false`, 0 | putting finished tasks away by themselves, and removing them some days later; see [Finished tasks](#finished-tasks) |
| `fix_pull_requests` | `false` | a task's failed checks with their logs and what they reported, a conflict with its base, and reviews and comments from people with write access and GitHub Apps go to its agent by itself, queued, as data from GitHub; see [Pull requests](#pull-requests). Shown under Pull requests as Send failures and reviews. Agents cannot change it |
| `fix_pull_requests_per_hour` | `3` | how many times an hour, from 1 to 20, `fix_pull_requests` may send into one task before sending pauses for that task until you resume it. Shown beside it. Agents cannot change it. A number out of range is read as `3` and named as a problem |
| `push_pull_request_fixes` | `false` | an agent asked to fix a pull request's failed checks, conflict or reviews, in the message you send or in the one sent by itself, is asked to commit the fix and push it to the pull request's branch too, for an open one that is not from a fork: the fix is on GitHub before you read it, and the checks run again. With `fix_pull_requests` on too, sending also pauses after `fix_pull_requests_per_hour` sends in a row without a message from you, however slow, until you write in the task or resume it; see [Pull requests](#pull-requests). Shown under Pull requests as Push the fixes. Agents cannot change it |
| `snooze_morning_hour` | `9` | the hour, 0 to 23, a session snoozed until tomorrow morning or next Monday wakes at. Agents cannot change it |
| `snooze_evening_hour` | `18` | the hour, 0 to 23, a session snoozed until this evening wakes at. Agents cannot change it |
| `keep_awake` | `false` | on macOS, whether the Mac is kept from going to sleep by itself for as long as Swarmed runs, on battery too; see [When this Mac stays awake](#when-this-mac-stays-awake). Shown under Sessions as Keep this Mac awake, While Swarmed runs. Agents cannot change it |
| `keep_awake_while_working` | `false` | on macOS, whether it is kept from that while there is work and for one hour after, on battery too; see [When this Mac stays awake](#when-this-mac-stays-awake). Shown under Sessions as Keep this Mac awake, While there is work. With `keep_awake` on too, that one counts. Agents cannot change it |
| `browser_program` | empty | the program a task's browser runs; empty for the first of Google Chrome, Chromium, Microsoft Edge and Brave installed. See [The task's browser](#the-tasks-browser) |
| `browser_idle_minutes` | `30` | how long a task's browser may sit unused before it is stopped, up to 1440; 0 to leave it running. One in a window of its own is never stopped for this |
| `browser_display` | `pane` | where a task's browser is shown: `pane`, drawn beside the conversation, or `window`, a Chrome window of its own. See [The task's browser](#the-tasks-browser) |
| `browser_sites` | `open` | whether agents' browser tools open any site (`open`) or a site on no list waits for your answer in their conversation (`ask`); see [Sites agents may open](#sites-agents-may-open). Shown under Sessions as Ask before agents open a new site. Agents cannot change it, nor the lists of sites |
| `browser_local_network` | `ask` | with `browser_sites = "ask"`, whether a site on your local network is asked about like any other (`ask`) or opens without asking (`allow`); see [Sites agents may open](#sites-agents-may-open). Shown under Sessions as Sites on your local network. Agents cannot change it |
| `ios_device_type` | empty | the kind of iOS Simulator a task's own is made as, by its device type's identifier, such as `com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro`; empty for no iOS device. A task's simulator stays what it was made as. See [The task's devices](#the-tasks-devices). Shown under Sessions as iOS Simulator. Agents can only propose a change |
| `ios_runtime` | empty | the iOS a task's simulator is made on, by its runtime's identifier (`com.apple.CoreSimulator.SimRuntime.iOS-…`); empty for the newest installed. Shown beside `ios_device_type`. Agents can only propose a change |
| `android_avd` | empty | the Android virtual device a task's own is made from, by the name `emulator -list-avds` gives it: its configuration is copied, not its data; empty for no Android device. Shown under Sessions as Android emulator. Agents can only propose a change |
| `android_display` | `pane` | where a task's Android emulator is shown: `pane`, run without a window of its own and drawn in the task's Device pane beside the conversation, or `window`, in the emulator's own window, as before the pane. A change applies at the emulator's next start, which boots it afresh; agents reach it through `adb` either way. See [The Device pane](#the-device-pane). Shown under Sessions as Show the Android emulator. Agents cannot change it |
| `android_quick_boot` | `false` | whether a task's emulator starts in a few seconds from the snapshot it saved as it last closed, about 4 GB more per task, losing after a crash what was written since it last closed cleanly; `false` boots it afresh in about 15 seconds and loses nothing. See [The task's devices](#the-tasks-devices). Shown under Sessions as Android quick boot. Agents cannot change it |
| `android_sdk` | empty | the Android SDK's folder, whose `emulator` and `adb` run the tasks' emulators; empty for `ANDROID_HOME` or `ANDROID_SDK_ROOT` in the environment Swarmed was started with, which for the app opened from the Finder or the Dock holds none of your shell's variables, else where Android Studio puts it. Shown under Sessions as Android SDK. Agents cannot change it |
| `max_devices` | `2` | how many tasks' devices may run at once, from 1 to 8: past it a start is refused with why. Lowering it stops none that runs. Shown under Sessions as Devices at once. Agents cannot change it. A number out of range is read as `2` and named as a problem |
| `device_idle_minutes` | `30` | how long a task's device may sit unused before it is stopped, up to 1440; 0 to leave it running until its task is put away or Swarmed quits. Only the task's sessions' work, starting it or bringing it forward, and showing the emulator in the Device pane and acting on it there count as use, not what you do in a device's own window: testing by hand there, it is stopped all the same. Stopping erases nothing. Shown under Sessions as Stop when unused. Agents cannot change it |
| `continue_after_limit` | `false` | whether a Claude Code session a usage limit stopped goes on by itself when the limit resets, for every refused turn, without being asked each time: it is sent "Continue where you stopped." then. Without it, the limit's line in the conversation offers it each time |
| `switch_account_after_limit` | `false` | whether a Claude Code session a usage limit stopped goes on at once on another of your [accounts](coding-agents.md#accounts), the first by name, `main` among them, not known to be at a limit: a new session appears beside it in the sidebar, is handed the conversation and sent "Continue where you stopped.", the first is left as it is, and the rest of the work is paid by that account's subscription. A session that worked for another hands its place on to the new one. With `continue_after_limit` on too, this comes first, and the first session still goes on at its reset if the new one's first turn fails; with no account free, the session waits for its reset. Shown under Storage and activity as Switch account after a limit. Agents cannot change it. See [When a limit stops a session](coding-agents.md#when-a-limit-stops-a-session) |
| `limit_warnings` | `frequent` | which levels of the account's usage the notice at the top of the window says, in Claude Code sessions: `frequent`, every level (50%, 75% and 90% of a window used, a limit reached with extra usage paying, a limit that stops requests); `rare`, from 90% used; `none`, only requests stopped. Dismissed, the notice stays away until a higher level, until its window resets, or until a window first reported since, such as one model's weekly limit, reaches a level. The conversation says only a turn a limit stopped, and the usage coins show the same whatever it is |
| `rules` | none | rules every agent is given, in every session |
| `status_items`, `status_command` | branch, changes, model, context, cost | the status line: built-in pieces (also agent, worktree, duration, tokens), or a script whose first line is shown |
| `theme`, `palette`, `style`, `layout`, `text_scale` | system, swarm, colony, classic, 100 | how the app looks |
| `user_stylesheet` | `false` | whether the window applies your own stylesheet, `style.css`; see [Your own stylesheet](#your-own-stylesheet). Shown as Your stylesheet. Agents cannot change it |
| `remote_access` | `false` | whether a browser you paired on another device, on your tailnet, or on this Mac, can read and answer your sessions; see [Remote access](#remote-access). `swarmed serve` turns it on as it starts, and it stays on after. Shown as Remote access. Agents cannot change it, not even as a proposal |
| `remote_port` | `24287` | the port remote access listens on, on this Mac and on its Tailscale address; agents' views and MCP servers' apps are served at the next one, so `65535`, which has none after it, is named as a problem and not listened on. The next port must be one a browser opens too, or views and apps stay blank with no problem shown: not `80` (a browser leaves `:80` out of the address it asks for, which the server does not take as its own), nor one browsers block as unsafe, such as `6000`, `6665` to `6669`, `6697` or `10080`; so not `79`, `5999`, `6664` to `6668`, `6696` or `10079`. 0 is read as `24287` and named as a problem. Agents cannot change it |
| `remote_shell` | `false` | whether a paired browser also reaches terminals, Claude Code opened in a terminal, Claude Code's screens, interactive helpers' terminals, the task's browser and its Android emulator in the Device pane, while `remote_access` is on; see [Terminals and the task's browser](#terminals-and-the-tasks-browser). A paired device then types into a shell as you. `swarmed serve` has no flag for it. It changes nothing for a phone app, which reaches none of these. Shown as Terminals and the task's browser, under Remote access. Agents cannot change it, not even as a proposal |

Claude Code's [accounts](#accounts) are set in Settings → Agents too, and kept in `swarmed.db`,
not in `settings.toml`.

A key Swarmed does not know stays in `settings.toml` when the settings are saved, so an older Swarmed beside a newer one does not erase that one's choices. What else happens to what it cannot understand is in [What Swarmed cannot understand](#what-swarmed-cannot-understand).

### When this Mac stays awake

Agents stop while the Mac sleeps. **Keep this Mac awake** in Settings → Sessions → General keeps it
from going to sleep by itself. It has three choices:

| Choice | In `settings.toml` | The Mac stays awake |
| --- | --- | --- |
| Off | neither key, the default | as your energy settings say |
| While there is work | `keep_awake_while_working = true` | while something works, and for one hour after |
| While Swarmed runs | `keep_awake = true` | for as long as Swarmed runs, whether or not anything works |

With either one:

- **It holds with and without the power adapter.** On battery the Mac stays on until the battery is
  empty.
- **Its display still goes to sleep.**
- **With the lid closed** it goes to sleep on battery, and may go on running on its power adapter.
- **It ends with Swarmed,** also after a crash, and within a few seconds once you turn it off.

**While there is work** goes by what runs, in any Swarmed on the same data directory:

- **This is work:** an agent that works, a sub-agent it left running in the background, a task's
  setup, and a `commit` or `push` hook.
- **This is not:** a session that waits for your answer or permission, a task's stack, its browser
  and its devices, which can run for days, and what you run in a terminal yourself.
- **A command left running in the background, or an action run there, does not keep the Mac awake by
  itself.** Swarmed cannot tell a server from a test suite, and a forgotten server would keep the
  Mac awake for good. It has the hour after the last agent stopped. If you leave a longer test run
  or build to itself, choose While Swarmed runs.
- **The hour begins once nothing works any more.** If something starts within it, or later while the
  Mac is awake, the Mac is kept awake again, and a new hour begins after that.
- **After the hour the Mac may go to sleep.** A phone or a browser elsewhere does not reach it then,
  also where a session waits for your answer. A schedule, a watch, or a session that is to go on
  once its usage limit resets does not run on time if the Mac sleeps by then. For those, choose
  While Swarmed runs.
- **The hour is counted while the Mac is awake,** so one that you put to sleep within it has the
  rest of it once it is awake again. A Swarmed that you start anew begins with no hour.
- **A `commit` or `push` hook counts only in the Swarmed that keeps the Mac awake,** as no other
  knows of it.

One process does it for all of Swarmed, however many sessions there are: macOS's own `caffeinate`,
which `pmset -g assertions` in a terminal lists while it runs. Your energy settings stay as they are.
Of several Swarmeds on one data directory only the first runs it, the app or `swarmed serve`. On a
system other than macOS neither setting does anything.

To have it only while a phone app is paired, and on the power adapter alone, see [Keeping this Mac
awake](#keeping-this-mac-awake) for the phone app.

### Notifications

While you look elsewhere than Swarmed's window, the system tells you of what happened: none shows
while the window is in front. Each kind of notice is told as you choose in Settings → Sessions, or
with `swarmed notify`, kept under `[notify]` in `settings.toml`:

| Kind | When |
| --- | --- |
| `needs_you` | a session asks for a permission, a question or a plan to approve, or a helper waits in its terminal |
| `finished` | a session's turn ended; not while it is snoozed, or while it works for another session |
| `failed` | a session's agent stopped with an error |
| `worktree_moved` | a session moved its task's worktree to another branch |
| `checks_failed`, `checks_passed` | the checks of a task's pull request failed, or all passed |
| `review` | someone approved, reviewed, asked for changes on or commented on a task's pull request |
| `conflicts` | a task's pull request no longer merges cleanly into its base |
| `merged_or_closed` | a task's pull request was merged or closed |
| `removed` | a task put away was removed by itself (see [Finished tasks](#finished-tasks)) |
| `paused` | a schedule or a watch paused itself, or a pull request's news stopped going to its agent |

- **Sound** shows a banner that plays `notify_sound`, one sound for every kind: the system's
  default, none, or one of macOS's. Settings' Try sends one notice with the sound chosen at once.
- **Quiet** puts the notice in the notification centre with no sound and no lit screen: the
  system's passive level.
- **Off** sends none of that kind.

`notifications = false` sends none at all, whatever the kinds say, as an older Swarmed on the same
data reads it. An agent can propose each kind's level, the sound and the mute of its own
repository, together in one proposal, but cannot turn this switch. A kind an older Swarmed does not know in `[notify]` is kept, named as a problem and
written back.

**Muting a repository** silences all of its notices, Needs you included: its sessions, its pull
requests, its tasks removed by themselves and its paused schedules and watches. Mute one with the
bell on its row in the sidebar, or `swarmed project mute REPO`; Settings lists the muted ones,
each with Unmute. A mute is about what interrupts you, not about what waits: the repository's
sessions still count on the Dock and in the inbox, and are marked unread as ever. The chats have
no repository and cannot be muted. Below a repository, snoozing a session quietens it until a time.
The mute is kept in `swarmed.db`, so an older Swarmed on the same data notifies of the repository
as before.

### Repository secrets

A repository's secrets are credentials of your own work, such as a payment provider's test key,
that every agent of the repository's tasks gets as a variable of the secret's name when it
starts. An agent asks for one by name when it needs it, and you type the value into the request
in the conversation ([Secrets an agent asks for](coding-agents.md#secrets-an-agent-asks-for)), or
you set one yourself with `swarmed key set NAME --project REPO`, which reads the value from
standard input. The values are kept in the macOS Keychain; Swarmed's own files hold only their
names.

Settings → API keys lists them under Repository secrets, one repository at a time, by name only:
a value is never shown again. Each can be replaced, by pasting a new value, or removed. Agents
already running keep what they started with; a change reaches each agent at its next start.
Removing the repository from Swarmed removes its secrets from the Keychain too. A value you set
or replace with `swarmed key set` while the app runs reaches the app's agents once the app is
started again: the app remembers what it read from the Keychain, a value or that there was none,
so that you are asked about it as seldom as can be.

### Voice input

What you say into a message box is recognised on your Mac, by Apple's Speech framework, and goes
into the box as text you can edit; nothing is sent until you send it. It needs macOS 13 (Ventura)
or later: on an older macOS, Swarmed runs as ever and offers no voice input, and Settings says
why. It listens through a small program of its own inside Swarmed.app, `swarmed-dictation`,
the one part of Swarmed built for macOS 13.

- **Dictation on.** Apple's recogniser listens only with Dictation turned on, under System
  Settings › Keyboard › Dictation. Siri can stay off, and you don't need the Dictation key.
  With Dictation off, voice input says so under the box.
- **The input System Settings › Sound names.** Voice input listens through the input chosen
  there as it starts, the built-in microphone or a headset. Bluetooth headsets and AirPods work:
  they switch to their call profile as the microphone opens, and voice input follows them through
  the switch. Choosing another input while it listens takes effect at the next start, unless the
  one it listens through goes away, as an unplugged headset does: then it moves to the one chosen.

- **On the device.** The audio never leaves the Mac: it is never recorded, written, logged or
  given to an agent, and only the text you send is. A language with no model on the Mac is
  refused, never sent to Apple's servers. The language models come with macOS's Dictation:
  a language added under System Settings › Keyboard › Dictation can be offered once its model
  is there.
- **Asked on first use.** macOS asks whether Swarmed may use speech recognition and the
  microphone the first time you dictate, never when Swarmed starts. Refused, voice input says
  so; allow it again under System Settings › Privacy & Security › Speech Recognition, or
  › Microphone. macOS gives an app it refused the microphone silence, not an error: a run that
  hears only silence for a few seconds says so, and points there and at the input System
  Settings › Sound uses.
- **After an update.** The app is signed ad hoc, not with an Apple Developer ID (see
  [RELEASING.md](../RELEASING.md)), and macOS may tie these permissions to each build's
  signature: it may ask again after an update.
- **From the sources.** Swarmed started with `pnpm app` from a terminal is that terminal's
  child to macOS, which asks for the terminal, not for Swarmed.
- **No web page listens.** The microphone, the camera and the screen are refused to every web
  page Swarmed shows, the agents' views and MCP apps among them: voice input listens in a
  program of Swarmed's own. The microphone goes off when you let go of the keys or click the
  button again, when the window loses focus while you hold the keys, when the window goes or is
  put away, when you send, and when Swarmed quits.
- **What Swarmed starts can listen too.** Allowing voice input gives Swarmed the microphone
  permission, and macOS lets every program Swarmed starts use it, agents and the commands they
  run among them, as it does for a terminal. The orange dot in the menu bar shows whenever any
  of them records. Turning the microphone off for Swarmed under System Settings › Privacy &
  Security › Microphone takes it back, and voice input with it.

### Role defaults

Each role can have a model and an effort its new sessions start on, whoever starts them, unless
one is chosen for the session, and an architect, a planner and a reviewer the mode they start
in. Here reviewers run on Fable at medium effort, and start in plan mode instead of Auto:

```toml
[role_defaults.reviewer]
model = "fable"
effort = "medium"
supervision = "plan"
```

The roles are `architect`, `planner`, `implementer` and `reviewer`; any key can be left out.
`model` is a model by the value its agent offers it under, for Claude Code an alias such as
`fable` or a pinned version such as `claude-fable-5-1`, and saving one that no account of any
agent offers is refused; one no longer offered is kept and shown as it is, and passed over for
the sessions of an agent or an account that does not offer it.
`effort` is `low`, `medium`, `high`, `xhigh` or `max`. `supervision`, shown as Starts in, is the
mode the role's sessions start in, `plan` or `auto`, whatever supervision was chosen for the
session; see [How a role is kept to](coding-agents.md#how-a-role-is-kept-to). It applies to the
`architect`, the `planner` and the `reviewer`, the roles that change no files, and left out they
start in `plan`, `plan` and `auto`. `auto` counts only on Claude Code: on any other agent the
session starts in plan mode. The `implementer` has none: it works under the supervision chosen
for its session. Any other value, or one for the `implementer`, is named as a problem and not
applied, and saving one is refused. A role's entry that cannot be read is left out and named as
a problem, without costing the others; one for a role this version does not know is kept and not
applied.

### The custom layout

`layout.json` holds the custom layout, which Settings shows as JSON and an agent can write for you. It starts from classic or senior (`base`) and changes only how things look: the five text sizes, line height, spacing, icons, the heights of rows and controls, the two fonts, the palette's colours in dark and in light, the sidebar's levels and the status line's badges. `swarmed layout schema` prints every field with its range.

Beside the palette's colours, `dark` and `light` can give the five colours marks and highlights are named by: `green`, `blue`, `yellow`, `red` and `purple`. Each is the palette's own until given (moss, busy, pollen, clay, and a purple of each palette's own), and one value changes both the marks an agent sets and the highlights you choose in that colour.

`sidebar` sets the four levels of the sidebar apart from each other and from the rest of the app: `repository`, `task`, `session` and `sub_agent`. Each can take a text `size` in pixels (9 to 40), a `weight` from 400 to 700, and for `dark` and `light` a `colour` for its text and a `background` for its rows:

```json
{
  "base": "classic",
  "sidebar": {
    "repository": { "size": 16 },
    "session": { "size": 14, "weight": 500,
      "dark": { "colour": "#e8e4f0", "background": "#24202c" } }
  }
}
```

A level you leave out is drawn as its base draws it, and the repository's name grows and shrinks with the text sizes like the rest. A session's colour is used whatever the session is doing; one that waits on you or has an answer you have not read is still drawn heavier. Where a session is selected, pointed at or waits on you, its row keeps the background that says so.

`status_line` colours the badges of the status line under the message box, which are otherwise drawn in the muted text on the panel, the context left in moss. For `dark` and `light` it can give a `colour` for every badge's text, a `background` for what they are drawn on, and a colour of its own for each built-in piece: `branch`, `changes`, `model`, `context`, `cost`, `agent`, `worktree`, `duration` and `tokens`. A status line script's values take `script_1` to `script_5` in turn, the sixth `script_1` again. `tinted` gives each badge's background a little of the badge's own colour. What a change added and removed stays in moss and clay, and so does a context window nearly full. The badges close to how they were drawn before 0.4.20, in the dusk palette (each badge's wash then fell on whatever lay behind it, and now falls on the line's `background`):

```json
{
  "base": "classic",
  "status_line": {
    "tinted": true,
    "dark": { "colour": "#a0a6b4", "background": "#20242e", "branch": "#c4a7e7",
      "model": "#8fb4ff", "cost": "#e3c08a", "agent": "#7fc8c2", "duration": "#e9b93a",
      "script_1": "#c4a7e7", "script_3": "#8fb4ff", "script_4": "#e3c08a", "script_5": "#7fc8c2" },
    "light": { "colour": "#535b6b", "background": "#f7f8fa", "branch": "#7a3fb5",
      "model": "#1f5fd1", "cost": "#8a5a10", "agent": "#0e6f69", "duration": "#8a5d00",
      "script_1": "#7a3fb5", "script_3": "#1f5fd1", "script_4": "#8a5a10", "script_5": "#0e6f69" }
  }
}
```

Swarmed refuses a layout it could not draw readably, with the reason, and keeps the one before. Text has to stand out from its background by 4.5 to 1 (3 to 1 for sub-agents, which are drawn quieter, and for the five colours of marks and highlights against the backgrounds the layout gives, the one it gives a task's or a session's row in the sidebar included). A level that gives a colour has to give its background too, or its form a `panel`, which the sidebar is; one that gives a background has to give its colour. A badge of the status line is read the same way, by 4.5 to 1 on the line's `background` or else the form's `panel`, tinted with the badge's colour when `tinted` is on; one that gives a background has to give its `colour`, and on it the form's `moss` and `clay`, where given, have to stand out too. The palette's own colours are only known to the window, so nothing could be checked against them.

A key the layout does not know, misspelt or written by a newer Swarmed, is left out when `layout.json` is read and named with the other problems, and the rest of the layout is drawn. Saving a layout with one is refused, so a misspelt key is caught when you save it.

### Your own stylesheet

For what the custom layout has no field for, such as a wider conversation, rounder corners or a
look of your own for code, `style.css` in the data directory is a stylesheet of your own. Turned
on in Settings, under Appearance, as Your stylesheet, the window applies it after every
stylesheet of its own, the custom layout's included, so that it wins where they disagree. Settings
shows what is applied and saves your edits to it, and Open, beside its switch whether it is on
or not, opens the file in your editor: if there is none, it is made first with what you last
applied, or with a comment that names what you can use. An agent can write it for you too: ask one, and it writes the file,
which you then apply as below. There is one stylesheet for every layout: a rule meant for
one says so, as `:root[data-layout="senior"] { … }` does. It is applied to the window only, not
to the HTML views agents answer with.

What stays from version to version is the app's CSS variables: the colours (`--dusk`, the
window's background, `--panel`, `--raised`, `--line`, `--text`, `--muted`, `--faint`,
`--bright`, `--focus`, `--sky` for links, `--pollen`, `--moss`, `--busy`, `--clay`, `--lilac`,
`--teal`, `--sand`), the fonts (`--font-ui`, `--font-mono`) and sizes (`--text-xs` to
`--text-xl`, `--space-1` to `--space-8`), and what the root element says is chosen:
`data-theme` (`dark` or `light`, none when it follows the system), `data-palette` and
`data-layout` (`classic` or `senior`; a custom layout is drawn as the one it starts from). The
window's class names change between versions, so a rule that uses one may stop working after an
update.

It loads nothing from elsewhere. The window's policy lets styles, fonts and images come only from
the app itself, so an `@import` of an address, a web font or a remote image does not load, and
the policy is not loosened for this. A font installed on your computer works by its name, and an
image as a `data:` address.

A stylesheet can hide or fake anything in the window, a permission prompt's Deny button
included, so Swarmed applies only what you have seen:

- What you save in Settings is yours, and applied at once.
- A change made to the file anywhere else, in your editor or by an agent, is not applied until
  you say so. The window keeps applying what you last saved or accepted, and says "Your
  stylesheet changed on disk", with every line that changed, wrapped so that none runs out of
  sight, characters that would not show written as their codes, and an Apply button; Settings
  shows the same above its box. What is applied is the file as it was shown to you. If the file
  changes again while it is shown, the notice says so and Apply waits a moment before it can be
  pressed. A file taken away is no stylesheet.
- Agents cannot change it through Swarmed's own tools: the `configure` tool has nothing for it,
  not even a proposal for you to accept. An agent that asks is told where the file is, and that
  you apply what it writes.

If a stylesheet hides the very switch that turns it off, hold ⌥ while Swarmed starts, until its
window shows: it is left out until Swarmed quits, and the window says so, with a way to turn it
off or to use it again. From the command line, `swarmed layout stylesheet off` turns it off, and
`swarmed layout stylesheet on` turns it on again.

## Environment variables

| Variable | Effect |
| --- | --- |
| `SWARMED_DATA_DIR`, `SWARMED_WORKTREES_DIR` | move the data directory and the worktrees |
| `SWARMED_CLAUDE_BIN` | the `claude` program sessions run, instead of the one on the `PATH` |
| `SWARMED_CLAUDE_CONFIG`, `SWARMED_CODEX_CONFIG`, `SWARMED_OPENCODE_CONFIG_DIR`, `SWARMED_GROK_CONFIG`, `SWARMED_CURSOR_MCP` | where Claude Code's, Codex's, OpenCode's and Grok Build's configuration, and Cursor's `mcp.json`, are read from |
| `SWARMED_FAKE_AGENT` | any value: a scripted agent instead of real ones, which spends no tokens |
| `SWARMED_NOTIFY_TRACE` | a file the app notes what became of each notification in |
